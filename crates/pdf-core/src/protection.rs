//! Password protection: AES-256 encrypted copies and plain copies of documents
//! opened with their password. Both publish a new file after reopening and
//! comparing it with the source; neither modifies the input.
use crate::{Error, PdfDocument, Result, save};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Permissions};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Longest accepted password in UTF-8 bytes. The AES-256 handler uses at most
/// 127 bytes of the SASLprep'd password; longer values would be silently cut.
pub const MAX_PASSWORD_BYTES: usize = 127;

/// What a reader may do after opening a protected copy with the user password.
/// Readers enforce these flags voluntarily; they are not access control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProtectionPermissions {
    pub print: bool,
    pub copy: bool,
    pub modify: bool,
    pub annotate: bool,
}

impl Default for ProtectionPermissions {
    fn default() -> Self {
        Self {
            print: true,
            copy: true,
            modify: true,
            annotate: true,
        }
    }
}

impl ProtectionPermissions {
    fn to_lopdf(self) -> Permissions {
        let mut flags = Permissions::empty();
        if self.print {
            flags |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
        }
        if self.copy {
            flags |= Permissions::COPYABLE;
        }
        // Text extraction for accessibility stays allowed when copying is off,
        // as PDF 2.0 recommends.
        flags |= Permissions::COPYABLE_FOR_ACCESSIBILITY;
        if self.modify {
            flags |= Permissions::MODIFIABLE | Permissions::ASSEMBLABLE;
        }
        if self.annotate {
            flags |= Permissions::ANNOTABLE | Permissions::FILLABLE;
        }
        flags
    }
}

fn check_password(password: &str, which: &'static str) -> Result<()> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(Error::Invalid(match which {
            "user" => "user password exceeds 127 bytes",
            _ => "owner password exceeds 127 bytes",
        }));
    }
    if password.chars().any(char::is_control) {
        return Err(Error::Invalid("passwords cannot contain control characters"));
    }
    Ok(())
}

impl PdfDocument {
    fn refuse_signed(&self) -> Result<()> {
        if self.info()?.signature_fields > 0 {
            return Err(Error::Refused(
                "rewriting could invalidate digital signatures; signed inputs are read-only",
            ));
        }
        Ok(())
    }

    /// The in-memory document without any encryption dictionary, ready to be
    /// written in the clear.
    fn plain_document(&self) -> Document {
        let mut document = self.document.clone();
        let encrypt_id = document
            .encryption_state
            .as_ref()
            .and_then(EncryptionState::encrypt_object_id)
            .or_else(|| document.trailer.get(b"Encrypt").ok()?.as_reference().ok());
        document.trailer.remove(b"Encrypt");
        if let Some(id) = encrypt_id {
            document.objects.remove(&id);
        }
        document.encryption_state = None;
        document
    }

    /// Serialize `document`, reopen it with `password` and require the same
    /// pages, geometry and extracted text as `self`.
    fn verified_copy(&self, document: &Document, password: Option<&str>) -> Result<Vec<u8>> {
        let bytes = save::serialize_bounded(document, crate::MAX_INPUT_BYTES)?;
        let reopened = Self::from_bytes(&bytes, password)?;
        let (expected, actual) = (self.info()?, reopened.info()?);
        if expected.pages != actual.pages {
            return Err(Error::Verification("page structure changed in protected copy"));
        }
        if password.is_some() != actual.encrypted {
            return Err(Error::Verification("copy has the wrong encryption state"));
        }
        let pages = self.all_pages();
        if self.extract_text(&pages)? != reopened.extract_text(&pages)? {
            return Err(Error::Verification("extracted text changed in protected copy"));
        }
        Ok(bytes)
    }

    /// An AES-256 encrypted copy. Readers ask for `user_password` to open it
    /// (an empty user password opens without a prompt but keeps permissions);
    /// `owner_password` lifts the permission flags. Works on plain documents
    /// and on documents opened with their current password (password change).
    pub fn protected_bytes(
        &self,
        user_password: &str,
        owner_password: &str,
        permissions: ProtectionPermissions,
    ) -> Result<Vec<u8>> {
        self.refuse_signed()?;
        check_password(user_password, "user")?;
        check_password(owner_password, "owner")?;
        if owner_password.is_empty() {
            return Err(Error::Invalid("an owner password is required"));
        }
        if owner_password == user_password && permissions != ProtectionPermissions::default() {
            return Err(Error::Invalid(
                "permissions need an owner password different from the user password",
            ));
        }
        let mut document = self.plain_document();
        crate::require_pdf_1_4(&mut document);
        let mut key = [0u8; 32];
        getrandom::fill(&mut key)
            .map_err(|_| Error::Refused("system random generator is unavailable"))?;
        let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let state = EncryptionState::try_from(EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            file_encryption_key: &key,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password,
            user_password,
            permissions: permissions.to_lopdf(),
        })?;
        document.encrypt(&state)?;
        let bytes = self.verified_copy(&document, Some(user_password))?;
        // The owner password must open the copy too.
        Self::from_bytes(&bytes, Some(owner_password))?;
        Ok(bytes)
    }

    /// A plain copy of a document that was opened with its password.
    pub fn unprotected_bytes(&self) -> Result<Vec<u8>> {
        if !self.encrypted_input {
            return Err(Error::Refused("document is not password protected"));
        }
        self.refuse_signed()?;
        self.verified_copy(&self.plain_document(), None)
    }

    /// Publish [`Self::protected_bytes`] as a new file; never overwrites.
    pub fn save_protected(
        &self,
        output: impl AsRef<Path>,
        user_password: &str,
        owner_password: &str,
        permissions: ProtectionPermissions,
    ) -> Result<()> {
        let bytes = self.protected_bytes(user_password, owner_password, permissions)?;
        crate::publish_new(output.as_ref(), &bytes)
    }

    /// Publish [`Self::unprotected_bytes`] as a new file; never overwrites.
    pub fn save_unprotected(&self, output: impl AsRef<Path>) -> Result<()> {
        let bytes = self.unprotected_bytes()?;
        crate::publish_new(output.as_ref(), &bytes)
    }
}
