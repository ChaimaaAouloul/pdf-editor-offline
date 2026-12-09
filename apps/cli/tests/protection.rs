#![allow(clippy::unwrap_used)]
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
#[path = "../../../tests/support/split_fixture.rs"]
mod support;

fn cli(args: &[&std::ffi::OsStr], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pdf-editor-offline"));
    command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = command.spawn().unwrap();
    if let Some(input) = stdin {
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    }
    child.wait_with_output().unwrap()
}

fn os(values: &[&str]) -> Vec<std::ffi::OsString> {
    values.iter().map(Into::into).collect()
}

fn protect(input: &Path, output: &Path, extra: &[&str], stdin: Option<&str>) -> Output {
    let mut args = os(&["protect"]);
    args.push(input.into());
    args.extend(os(&["-o"]));
    args.push(output.into());
    args.extend(os(&["--json"]));
    args.extend(os(extra));
    let refs: Vec<_> = args.iter().map(|a| a.as_os_str()).collect();
    cli(&refs, stdin)
}

fn info(path: &Path, password: Option<&str>) -> Output {
    let mut args = os(&["info"]);
    args.push(path.into());
    args.extend(os(&["--json"]));
    if password.is_some() {
        args.extend(os(&["--password-stdin"]));
    }
    let refs: Vec<_> = args.iter().map(|a| a.as_os_str()).collect();
    cli(&refs, password)
}

#[test]
fn protect_then_unprotect_round_trip_through_the_real_cli() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let locked = temp.path().join("locked.pdf");
    let plain = temp.path().join("plain.pdf");
    let source = support::fixture(2);
    std::fs::write(&input, &source).unwrap();

    let dry = protect(&input, &locked, &["--password-stdin", "--dry-run"], Some("open\nadmin\n"));
    assert!(dry.status.success(), "{}", String::from_utf8_lossy(&dry.stdout));
    assert!(!locked.exists());

    let result = protect(&input, &locked, &["--password-stdin", "--no-print"], Some("open\nadmin\n"));
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["data"]["encryption"], "aes-256");
    assert_eq!(json["data"]["permissions"]["print"], false);
    assert_eq!(std::fs::read(&input).unwrap(), source);

    assert!(!info(&locked, None).status.success(), "password is required");
    assert!(!info(&locked, Some("wrong")).status.success());
    let opened = info(&locked, Some("open"));
    assert!(opened.status.success());
    let json: serde_json::Value = serde_json::from_slice(&opened.stdout).unwrap();
    assert_eq!(json["data"]["encrypted"], true);

    let mut args = os(&["unprotect"]);
    args.push(locked.clone().into());
    args.extend(os(&["-o"]));
    args.push(plain.clone().into());
    args.extend(os(&["--password-stdin", "--json"]));
    let refs: Vec<_> = args.iter().map(|a| a.as_os_str()).collect();
    let result = cli(&refs, Some("admin"));
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
    let json: serde_json::Value = serde_json::from_slice(&info(&plain, None).stdout).unwrap();
    assert_eq!(json["data"]["encrypted"], false);
}

#[test]
fn protect_refuses_without_two_passwords_and_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let locked = temp.path().join("locked.pdf");
    std::fs::write(&input, support::fixture(1)).unwrap();
    for (extra, stdin) in [
        (vec![], None),
        (vec!["--password-stdin"], Some("only-one-line")),
        (vec!["--password-stdin"], Some("user\n")),
    ] {
        let result = protect(&input, &locked, &extra, stdin);
        assert!(!result.status.success(), "{extra:?} {stdin:?}");
        assert!(!locked.exists());
    }
}

#[test]
fn passwords_never_appear_in_output() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input.pdf");
    let locked = temp.path().join("locked.pdf");
    std::fs::write(&input, support::fixture(1)).unwrap();
    let result = protect(&input, &locked, &["--password-stdin"], Some("s3cret-user\ns3cret-owner"));
    assert!(result.status.success());
    let text = String::from_utf8_lossy(&result.stdout).into_owned()
        + &String::from_utf8_lossy(&result.stderr);
    assert!(!text.contains("s3cret"));
    let bytes = std::fs::read(&locked).unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"s3cret"));
}
