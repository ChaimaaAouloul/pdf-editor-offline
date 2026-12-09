#![allow(clippy::unwrap_used)]
use std::path::Path;
use std::process::{Command, Output};
#[path = "../../../tests/support/split_fixture.rs"]
mod support;

fn render(input: &Path, output: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pdf-editor-offline"))
        .arg("render-pages")
        .arg(input)
        .arg("--output-dir")
        .arg(output)
        .arg("--json")
        .args(extra)
        .output()
        .unwrap()
}

fn png_size(path: &Path) -> (u32, u32) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let reader = decoder.read_info().unwrap();
    (reader.info().width, reader.info().height)
}

#[test]
fn renders_every_page_into_a_new_directory() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let output = temp.path().join("pages");
    std::fs::write(&input, support::fixture(3)).unwrap();

    let dry = render(&input, &output, &["--dry-run"]);
    assert!(dry.status.success(), "{}", String::from_utf8_lossy(&dry.stdout));
    assert!(!output.exists());

    let result = render(&input, &output, &[]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let pages = json["data"]["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 3);
    let mut names: Vec<_> = std::fs::read_dir(&output)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["page-0001.png", "page-0002.png", "page-0003.png"]);
    for page in pages {
        let file = output.join(page["file"].as_str().unwrap());
        assert_eq!(
            png_size(&file),
            (page["width"].as_u64().unwrap() as u32, page["height"].as_u64().unwrap() as u32)
        );
    }
    // No staging directory is left behind.
    let leftovers = std::fs::read_dir(temp.path())
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(".render-pages-"))
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn selection_and_scale_are_applied() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let one = temp.path().join("one");
    let two = temp.path().join("two");
    std::fs::write(&input, support::fixture(4)).unwrap();
    assert!(render(&input, &one, &["--pages", "4,2"]).status.success());
    let mut names: Vec<_> = std::fs::read_dir(&one)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["page-0002.png", "page-0004.png"]);
    assert!(render(&input, &two, &["--pages", "2", "--scale", "2"]).status.success());
    let (w1, h1) = png_size(&one.join("page-0002.png"));
    let (w2, h2) = png_size(&two.join("page-0002.png"));
    assert!(w2.abs_diff(w1 * 2) <= 1 && h2.abs_diff(h1 * 2) <= 1);
}

#[test]
fn refuses_existing_directory_bad_pages_and_scale_without_output() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    std::fs::write(&input, support::fixture(2)).unwrap();
    let existing = temp.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    assert!(!render(&input, &existing, &[]).status.success());
    assert_eq!(std::fs::read_dir(&existing).unwrap().count(), 0);
    let output = temp.path().join("out");
    for extra in [vec!["--pages", "3"], vec!["--pages", "1,1"], vec!["--scale", "0"], vec!["--scale", "-1"]] {
        assert!(!render(&input, &output, &extra).status.success(), "{extra:?}");
        assert!(!output.exists());
    }
}
