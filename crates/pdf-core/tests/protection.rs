#![allow(clippy::unwrap_used)]
use lopdf::Document;
use pdf_core::{PdfDocument, ProtectionPermissions};
#[path = "../../../tests/support/split_fixture.rs"]
mod support;

fn plain() -> PdfDocument {
    PdfDocument::from_bytes(&support::fixture(3), None).unwrap()
}

#[test]
fn protected_copy_needs_password_and_round_trips_text_and_geometry() {
    let source = plain();
    let bytes = source
        .protected_bytes("user", "owner", ProtectionPermissions::default())
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("/Encrypt"));
    let error = PdfDocument::from_bytes(&bytes, None).err().unwrap();
    assert!(error.is_invalid_password() || error.to_string().contains("password"), "{error}");
    assert!(PdfDocument::from_bytes(&bytes, Some("wrong")).err().unwrap().is_invalid_password());
    for password in ["user", "owner"] {
        let opened = PdfDocument::from_bytes(&bytes, Some(password)).unwrap();
        assert!(opened.info().unwrap().encrypted);
        assert_eq!(opened.info().unwrap().pages, source.info().unwrap().pages);
        assert_eq!(
            opened.extract_text(&opened.all_pages()).unwrap(),
            source.extract_text(&source.all_pages()).unwrap()
        );
    }
}

#[test]
fn copy_uses_aes_256_revision_6() {
    let bytes = plain()
        .protected_bytes("u", "o", ProtectionPermissions::default())
        .unwrap();
    // Find the Encrypt dictionary without decrypting the document.
    let parsed = Document::load_mem_with_options(
        &bytes,
        lopdf::LoadOptions {
            password: Some("o".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let state = parsed.encryption_state.as_ref().unwrap();
    let id = state.encrypt_object_id();
    let dict = id
        .and_then(|id| parsed.get_object(id).ok())
        .and_then(|o| o.as_dict().ok().cloned());
    if let Some(dict) = dict {
        assert_eq!(dict.get(b"V").unwrap().as_i64().unwrap(), 5);
        assert_eq!(dict.get(b"R").unwrap().as_i64().unwrap(), 6);
    } else {
        // The vendored reader strips the dictionary after decryption; check the bytes.
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/AESV3"));
    }
}

#[test]
fn permissions_are_written_to_the_p_entry() {
    let restricted = ProtectionPermissions {
        print: false,
        copy: false,
        modify: false,
        annotate: false,
    };
    let bytes = plain().protected_bytes("", "owner", restricted).unwrap();
    // An empty user password opens without a prompt.
    let opened = PdfDocument::from_bytes(&bytes, Some("")).unwrap();
    assert!(opened.info().unwrap().encrypted);
    let parsed = Document::load_mem_with_options(
        &bytes,
        lopdf::LoadOptions {
            password: Some("owner".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let permissions = parsed.encryption_state.as_ref().unwrap().permissions();
    assert!(!permissions.contains(lopdf::Permissions::PRINTABLE));
    assert!(!permissions.contains(lopdf::Permissions::COPYABLE));
    assert!(!permissions.contains(lopdf::Permissions::MODIFIABLE));
    assert!(!permissions.contains(lopdf::Permissions::ANNOTABLE));
    assert!(permissions.contains(lopdf::Permissions::COPYABLE_FOR_ACCESSIBILITY));
}

#[test]
fn unprotect_produces_a_plain_equivalent_copy() {
    let source = plain();
    let protected = source
        .protected_bytes("user", "owner", ProtectionPermissions::default())
        .unwrap();
    let opened = PdfDocument::from_bytes(&protected, Some("user")).unwrap();
    let bytes = opened.unprotected_bytes().unwrap();
    let reopened = PdfDocument::from_bytes(&bytes, None).unwrap();
    assert!(!reopened.info().unwrap().encrypted);
    assert!(!String::from_utf8_lossy(&bytes).contains("/Encrypt"));
    assert_eq!(reopened.info().unwrap().pages, source.info().unwrap().pages);
    assert_eq!(
        reopened.extract_text(&reopened.all_pages()).unwrap(),
        source.extract_text(&source.all_pages()).unwrap()
    );
    // The plain copy is editable again.
    reopened.verified_bytes().unwrap();
}

#[test]
fn password_change_reprotects_an_opened_document() {
    let protected = plain()
        .protected_bytes("old", "old-owner", ProtectionPermissions::default())
        .unwrap();
    let opened = PdfDocument::from_bytes(&protected, Some("old")).unwrap();
    let changed = opened
        .protected_bytes("new", "new-owner", ProtectionPermissions::default())
        .unwrap();
    assert!(PdfDocument::from_bytes(&changed, Some("old")).is_err());
    PdfDocument::from_bytes(&changed, Some("new")).unwrap();
}

#[test]
fn invalid_requests_are_refused() {
    let source = plain();
    let all = ProtectionPermissions::default();
    let restricted = ProtectionPermissions { print: false, ..all };
    let long = "x".repeat(128);
    for (user, owner, permissions, needle) in [
        ("u", "", all, "owner password is required"),
        (long.as_str(), "o", all, "127 bytes"),
        ("u", long.as_str(), all, "127 bytes"),
        ("u\u{7}", "o", all, "control"),
        ("same", "same", restricted, "different"),
    ] {
        let error = source.protected_bytes(user, owner, permissions).unwrap_err();
        assert!(error.to_string().contains(needle), "{error}");
    }
    let error = source.unprotected_bytes().unwrap_err();
    assert!(error.to_string().contains("not password protected"), "{error}");
}

#[test]
fn save_protected_never_overwrites() {
    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join("locked.pdf");
    let source = plain();
    source.save_protected(&output, "u", "o", ProtectionPermissions::default()).unwrap();
    let first = std::fs::read(&output).unwrap();
    let error = source
        .save_protected(&output, "u", "o", ProtectionPermissions::default())
        .unwrap_err();
    assert!(matches!(error, pdf_core::Error::OutputExists(_)));
    assert_eq!(std::fs::read(&output).unwrap(), first);
}
