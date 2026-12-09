#![allow(clippy::unwrap_used)]
use lopdf::{Document, Object, Stream, dictionary};
use pdf_core::{PdfDocument, Watermark};
const FONT: &[u8] =
    include_bytes!("../../../apps/desktop/assets/fonts/ibm-plex/IBMPlexSans-Regular.ttf");
#[path = "../../../tests/support/split_fixture.rs"]
mod support;

/// Four pages, one per quarter-turn, with a CropBox inside the MediaBox.
fn rotated_fixture() -> Vec<u8> {
    let mut d = Document::with_version("1.3");
    let tree = d.new_object_id();
    let mut kids = Vec::new();
    for rotation in [0, 90, 180, 270] {
        let stream = d.add_object(Stream::new(
            dictionary! {},
            b"0 0 1 rg 100 180 20 20 re f".to_vec(),
        ));
        kids.push(d.add_object(
            dictionary! {"Type"=>"Page","Parent"=>tree,"Rotate"=>rotation,"Contents"=>stream},
        ));
    }
    d.objects.insert(tree,dictionary!{"Type"=>"Pages","Count"=>4,"Kids"=>kids.into_iter().map(Object::Reference).collect::<Vec<_>>(),"MediaBox"=>vec![10.into(),20.into(),310.into(),420.into()],"CropBox"=>vec![30.into(),40.into(),290.into(),400.into()],"Resources"=>dictionary!{}}.into());
    let root = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>tree});
    d.trailer.set("Root", root);
    let mut bytes = Vec::new();
    d.save_to(&mut bytes).unwrap();
    bytes
}

fn request(pages: Vec<u32>) -> Watermark {
    Watermark {
        pages,
        value: "CONFIDENTIAL".into(),
        size: 28.0,
        color: [0.8, 0.1, 0.1],
        opacity: 0.3,
        diagonal: true,
    }
}

fn ext_g_states(bytes: &[u8]) -> Vec<f32> {
    let parsed = Document::load_mem(bytes).unwrap();
    parsed
        .objects
        .values()
        .filter_map(|v| v.as_dict().ok())
        .filter(|d| d.get(b"Type").and_then(Object::as_name).ok() == Some(b"ExtGState"))
        .map(|d| d.get(b"ca").unwrap().as_float().unwrap())
        .collect()
}

#[test]
fn diagonal_translucent_watermark_on_every_rotation_survives_save_and_reopen() {
    let mut pdf = PdfDocument::from_bytes(&rotated_fixture(), None).unwrap();
    let before = pdf.info().unwrap().pages;
    pdf.add_watermark(&request(vec![1, 2, 3, 4]), FONT).unwrap();
    assert_eq!(pdf.info().unwrap().pages, before);
    for page in 1..=4 {
        assert!(pdf.extract_text(&[page]).unwrap().contains("CONFIDENTIAL"));
    }
    let saved = pdf.verified_bytes().unwrap();
    let alphas = ext_g_states(&saved);
    assert_eq!(alphas.len(), 1, "one shared opacity state for the batch");
    assert!((alphas[0] - 0.3).abs() < 1e-6);
    let reopened = PdfDocument::from_bytes(&saved, None).unwrap();
    assert!(reopened.extract_text(&[3]).unwrap().contains("CONFIDENTIAL"));
}

#[test]
fn opaque_horizontal_watermark_adds_no_transparency_state() {
    let mut pdf = PdfDocument::from_bytes(&rotated_fixture(), None).unwrap();
    let mut watermark = request(vec![2]);
    watermark.opacity = 1.0;
    watermark.diagonal = false;
    pdf.add_watermark(&watermark, FONT).unwrap();
    assert!(ext_g_states(&pdf.verified_bytes().unwrap()).is_empty());
    assert!(pdf.extract_text(&[2]).unwrap().contains("CONFIDENTIAL"));
    assert!(!pdf.extract_text(&[1]).unwrap().contains("CONFIDENTIAL"));
}

#[test]
fn watermark_keeps_original_page_content_streams() {
    let source = rotated_fixture();
    let mut pdf = PdfDocument::from_bytes(&source, None).unwrap();
    pdf.add_watermark(&request(vec![1]), FONT).unwrap();
    let parsed = Document::load_mem(&pdf.verified_bytes().unwrap()).unwrap();
    let page = parsed.get_dictionary(*parsed.get_pages().get(&1).unwrap()).unwrap();
    let contents = page.get(b"Contents").unwrap().as_array().unwrap();
    let original = contents
        .iter()
        .filter_map(|c| c.as_reference().ok())
        .filter_map(|id| parsed.get_object(id).ok()?.as_stream().ok())
        .any(|s| s.decompressed_content().unwrap_or_else(|_| s.content.clone()) == b"0 0 1 rg 100 180 20 20 re f");
    assert!(original, "the source content stream is kept untouched");
}

#[test]
fn invalid_requests_are_refused_and_leave_document_unchanged() {
    let source = rotated_fixture();
    let mut pdf = PdfDocument::from_bytes(&source, None).unwrap();
    let original = pdf.verified_bytes().unwrap();
    let cases: Vec<(Watermark, &str)> = vec![
        (Watermark { pages: vec![], ..request(vec![]) }, "selection"),
        (request(vec![1, 1]), "unique"),
        (request(vec![9]), ""),
        (Watermark { value: "  ".into(), ..request(vec![1]) }, "empty"),
        (Watermark { value: "a\nb".into(), ..request(vec![1]) }, "single line"),
        (Watermark { opacity: 0.0, ..request(vec![1]) }, "opacity"),
        (Watermark { opacity: 1.5, ..request(vec![1]) }, "opacity"),
        (Watermark { opacity: f64::NAN, ..request(vec![1]) }, "opacity"),
        (Watermark { size: 0.5, ..request(vec![1]) }, "size"),
        (Watermark { color: [2.0, 0.0, 0.0], ..request(vec![1]) }, "color"),
        (Watermark { size: 400.0, ..request(vec![1]) }, "fit"),
        (
            Watermark { value: "A much too long watermark for this small page".into(), size: 60.0, ..request(vec![1]) },
            "",
        ),
    ];
    for (watermark, needle) in cases {
        let error = pdf.add_watermark(&watermark, FONT).unwrap_err().to_string();
        assert!(error.contains(needle), "{error:?} should mention {needle:?}");
        assert_eq!(pdf.verified_bytes().unwrap(), original);
    }
}

#[test]
fn hundred_page_batch_embeds_one_font() {
    let mut pdf = PdfDocument::from_bytes(&support::fixture(100), None).unwrap();
    pdf.add_watermark(&request((1..=100).collect()), FONT).unwrap();
    let parsed = Document::load_mem(&pdf.verified_bytes().unwrap()).unwrap();
    let fonts = parsed
        .objects
        .values()
        .filter(|v| {
            v.as_dict()
                .ok()
                .is_some_and(|d| d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Type0"))
        })
        .count();
    assert_eq!(fonts, 1);
    assert!(pdf.extract_text(&[100]).unwrap().contains("CONFIDENTIAL"));
}
