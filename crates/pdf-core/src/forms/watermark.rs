//! Text watermarks are new, centred, optionally translucent text overlays.
//! They never edit, hide-and-remove or redact existing page content.
use super::numbering::ViewedPage;
use super::{TextAlignment, TextOverlay};
use crate::{Error, PdfDocument, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Watermark {
    /// One-based pages; order is irrelevant, duplicates are refused.
    pub pages: Vec<u32>,
    pub value: String,
    pub size: f64,
    pub color: [f64; 3],
    /// Constant fill opacity in (0, 1]; 1 is opaque.
    pub opacity: f64,
    /// Run the text corner to corner (bottom-left to top-right, as viewed)
    /// instead of horizontally.
    pub diagonal: bool,
}

/// Visible-edge margin, as a fraction of the shorter viewed side.
const MARGIN: f64 = 0.05;
const LINE_HEIGHT: f64 = 1.25;

impl PdfDocument {
    /// Stamp the same text in the centre of every selected page as one
    /// undoable batch. The text is laid out in a single line box; a value too
    /// long for the page at `size` is refused rather than shrunk or clipped.
    pub fn add_watermark(&mut self, watermark: &Watermark, font: &[u8]) -> Result<()> {
        if watermark.pages.is_empty() || watermark.pages.len() > crate::MAX_PAGES {
            return Err(Error::Limit("watermark page selection is invalid"));
        }
        self.validate_selection(&watermark.pages)?;
        let mut pages = watermark.pages.clone();
        pages.sort_unstable();
        if pages.windows(2).any(|p| p[0] == p[1]) {
            return Err(Error::Invalid("watermark pages must be unique"));
        }
        if watermark.value.trim().is_empty() {
            return Err(Error::Invalid("watermark text is empty"));
        }
        if watermark.value.contains(['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}']) {
            return Err(Error::Invalid("watermark text must be a single line"));
        }
        if !watermark.size.is_finite() || !(1.0..=1024.0).contains(&watermark.size) {
            return Err(Error::Invalid("watermark size is invalid"));
        }
        if !watermark.opacity.is_finite() || watermark.opacity <= 0.0 || watermark.opacity > 1.0 {
            return Err(Error::Invalid("watermark opacity must be in (0, 1]"));
        }
        let info = self.info()?;
        let height = watermark.size * LINE_HEIGHT;
        let mut overlays = Vec::with_capacity(pages.len());
        for page in pages {
            let view = ViewedPage::new(&info.pages[page as usize - 1], "watermark")?;
            let margin = MARGIN * view.width.min(view.height);
            let (room_w, room_h) = (view.width - 2.0 * margin, view.height - 2.0 * margin);
            let angle = if watermark.diagonal {
                view.height.atan2(view.width)
            } else {
                0.0
            };
            let (sin, cos) = angle.sin_cos();
            // Widest box of this height whose rotated corners stay inside the
            // margin: w·cos + h·sin <= room_w and w·sin + h·cos <= room_h.
            let mut width = f64::INFINITY;
            if cos > 1e-9 {
                width = width.min((room_w - height * sin) / cos);
            }
            if sin > 1e-9 {
                width = width.min((room_h - height * cos) / sin);
            }
            if !width.is_finite() || width <= height {
                return Err(Error::Refused("watermark does not fit the visible page"));
            }
            let (cx, cy) = (view.width / 2.0, view.height / 2.0);
            let rectangle = view.to_user([
                cx - width / 2.0,
                cy - height / 2.0,
                cx + width / 2.0,
                cy + height / 2.0,
            ]);
            overlays.push((
                TextOverlay {
                    page,
                    rectangle,
                    value: watermark.value.clone(),
                    size: watermark.size,
                    color: watermark.color,
                    alignment: TextAlignment::Center,
                },
                view.rotation,
                angle.to_degrees(),
            ));
        }
        let opacity = (watermark.opacity < 1.0).then_some(watermark.opacity);
        self.add_styled_text_overlay_batch(&overlays, font, opacity)
    }
}
