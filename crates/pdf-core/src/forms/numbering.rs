//! Page numbers are new text overlays, not edits to existing artwork.
use super::{TextAlignment, TextOverlay};
use crate::{Error, PdfDocument, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberPosition {
    Header,
    Footer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageNumbering {
    pub pages: Vec<u32>,
    pub start: u64,
    pub position: NumberPosition,
    /// Distance from the visible page edges, in PDF user units.
    pub margin: f64,
    pub height: f64,
    pub size: f64,
    pub color: [f64; 3],
    pub alignment: TextAlignment,
}
impl PdfDocument {
    /// Number unique selected pages in document order, upright as viewed.
    /// Every page is planned before one candidate is published; errors leave
    /// the original untouched. An explicit font must cover every digit.
    pub fn add_page_numbers(&mut self, numbering: &PageNumbering, font: &[u8]) -> Result<()> {
        if numbering.pages.len() > crate::MAX_PAGES {
            return Err(Error::Limit("numbering selection exceeds 20000 pages"));
        }
        self.validate_selection(&numbering.pages)?;
        let mut pages = numbering.pages.clone();
        pages.sort_unstable();
        if pages.windows(2).any(|p| p[0] == p[1]) {
            return Err(Error::Invalid("numbering pages must be unique"));
        }
        numbering
            .start
            .checked_add(pages.len() as u64 - 1)
            .ok_or(Error::Invalid("page number sequence overflows"))?;
        if !numbering.margin.is_finite()
            || numbering.margin < 0.0
            || !numbering.height.is_finite()
            || numbering.height <= 0.0
        {
            return Err(Error::Invalid("numbering margin or height is invalid"));
        }
        let info = self.info()?;
        let mut overlays = Vec::with_capacity(pages.len());
        for (index, page) in pages.into_iter().enumerate() {
            let view = ViewedPage::new(&info.pages[page as usize - 1], "numbering")?;
            let x0 = numbering.margin;
            let x1 = view.width - numbering.margin;
            let y0 = match numbering.position {
                NumberPosition::Footer => numbering.margin,
                NumberPosition::Header => view.height - numbering.margin - numbering.height,
            };
            let y1 = y0 + numbering.height;
            if x0 >= x1 || y0 < 0.0 || y1 > view.height {
                return Err(Error::Refused(
                    "numbering box does not fit the visible page",
                ));
            }
            let rectangle = view.to_user([x0, y0, x1, y1]);
            let rotation = view.rotation;
            overlays.push((
                TextOverlay {
                    page,
                    rectangle,
                    value: (numbering.start + index as u64).to_string(),
                    size: numbering.size,
                    color: numbering.color,
                    alignment: numbering.alignment,
                },
                rotation,
            ));
        }
        self.add_text_overlay_batch(&overlays, font)
    }
}

/// The visible (MediaBox ∩ CropBox) area of a page as the reader sees it,
/// upright after a quarter-turn `/Rotate`.
pub(super) struct ViewedPage {
    left: f64,
    bottom: f64,
    user_width: f64,
    user_height: f64,
    pub rotation: u16,
    /// Width and height as viewed.
    pub width: f64,
    pub height: f64,
}
impl ViewedPage {
    pub fn new(page: &crate::PageInfo, feature: &'static str) -> Result<Self> {
        let [l, b, r, t] = [
            page.media_box[0].max(page.crop_box[0]),
            page.media_box[1].max(page.crop_box[1]),
            page.media_box[2].min(page.crop_box[2]),
            page.media_box[3].min(page.crop_box[3]),
        ]
        .map(f64::from);
        let (w, h) = (r - l, t - b);
        let rotation = page.rotation.rem_euclid(360);
        if !matches!(rotation, 0 | 90 | 180 | 270) {
            return Err(Error::Refused(match feature {
                "watermark" => "watermark requires quarter-turn page rotation",
                _ => "numbering requires quarter-turn page rotation",
            }));
        }
        if ![l, b, w, h].iter().all(|n| n.is_finite()) || w <= 0.0 || h <= 0.0 {
            return Err(Error::Refused(match feature {
                "watermark" => "watermark needs a non-empty visible page",
                _ => "numbering box does not fit the visible page",
            }));
        }
        let (width, height) = if matches!(rotation, 90 | 270) {
            (h, w)
        } else {
            (w, h)
        };
        Ok(Self {
            left: l,
            bottom: b,
            user_width: w,
            user_height: h,
            rotation: rotation as u16,
            width,
            height,
        })
    }
    /// Map a viewer-space rectangle (origin at the visible bottom-left) to
    /// unrotated PDF user space.
    pub fn to_user(&self, [x0, y0, x1, y1]: [f64; 4]) -> [f64; 4] {
        let (l, b, w, h) = (self.left, self.bottom, self.user_width, self.user_height);
        match self.rotation {
            0 => [l + x0, b + y0, l + x1, b + y1],
            90 => [l + w - y1, b + x0, l + w - y0, b + x1],
            180 => [l + w - x1, b + h - y1, l + w - x0, b + h - y0],
            _ => [l + y0, b + h - x1, l + y1, b + h - x0],
        }
    }
}
