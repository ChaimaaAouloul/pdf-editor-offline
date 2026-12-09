#![allow(clippy::unwrap_used)]
use std::{path::Path, process::Command};
#[path = "../../../tests/support/split_fixture.rs"]
mod support;

fn run(input: &Path, font: &Path, output: &Path, extra: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pdf-editor-offline"))
        .arg("watermark")
        .arg(input)
        .args(["--text", "DRAFT", "--font-file"])
        .arg(font)
        .arg("-o")
        .arg(output)
        .arg("--json")
        .args(extra)
        .output()
        .unwrap()
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, Vec<u8>) {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let font = temp.path().join("font.ttf");
    let source = support::fixture(3);
    std::fs::write(&input, &source).unwrap();
    std::fs::write(
        &font,
        include_bytes!("../../desktop/assets/fonts/ibm-plex/IBMPlexSans-Regular.ttf"),
    )
    .unwrap();
    (temp, input, font, source)
}

fn extract(path: &Path, page: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_pdf-editor-offline"))
        .args(["extract-text"])
        .arg(path)
        .args(["--pages", page, "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn watermark_every_page_by_default_with_dry_run_and_no_clobber() {
    let (temp, input, font, source) = setup();
    let output = temp.path().join("stamped.pdf");
    let dry = run(&input, &font, &output, &["--dry-run"]);
    assert!(dry.status.success(), "{}", String::from_utf8_lossy(&dry.stdout));
    assert!(!output.exists());

    let result = run(&input, &font, &output, &[]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["data"]["watermark"]["pages"], serde_json::json!([1, 2, 3]));
    assert_eq!(json["data"]["watermark"]["diagonal"], true);
    assert_eq!(json["data"]["secure_erasure"], false);
    for page in ["1", "2", "3"] {
        assert!(extract(&output, page).contains("DRAFT"));
    }
    assert_eq!(std::fs::read(&input).unwrap(), source, "source is never modified");

    let saved = std::fs::read(&output).unwrap();
    let again = run(&input, &font, &output, &[]);
    assert!(!again.status.success(), "existing output must not be replaced");
    assert_eq!(std::fs::read(&output).unwrap(), saved);
}

#[test]
fn watermark_page_selection_and_horizontal_opaque_style() {
    let (temp, input, font, _) = setup();
    let output = temp.path().join("stamped.pdf");
    let result = run(
        &input,
        &font,
        &output,
        &["--pages", "2", "--horizontal", "--opacity", "1", "--color", "1", "0", "0"],
    );
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
    assert!(extract(&output, "2").contains("DRAFT"));
    assert!(!extract(&output, "1").contains("DRAFT"));
    assert!(!extract(&output, "3").contains("DRAFT"));
}

#[test]
fn watermark_refuses_bad_options_without_output() {
    let (temp, input, font, _) = setup();
    let output = temp.path().join("stamped.pdf");
    for extra in [
        vec!["--opacity", "0"],
        vec!["--opacity", "2"],
        vec!["--pages", "9"],
        vec!["--font-size", "900"],
    ] {
        let result = run(&input, &font, &output, &extra);
        assert!(!result.status.success(), "{extra:?} should be refused");
        assert!(!output.exists());
    }
}

#[test]
fn watermark_is_listed_in_capabilities() {
    let out = Command::new(env!("CARGO_BIN_EXE_pdf-editor-offline"))
        .args(["capabilities", "--json"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let commands = json["data"]["commands"].as_array().unwrap();
    assert!(commands.iter().any(|c| c == "watermark"));
    assert!(commands.iter().any(|c| c == "number-pages"));
    assert!(commands.len() >= 45);
}
