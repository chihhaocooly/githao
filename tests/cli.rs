use std::process::Command;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_githao"))
}

#[test]
fn name_version_and_usage() {
    let version = binary().arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("githao ", env!("CARGO_PKG_VERSION"))
    );
    let help = binary().arg("--help").output().unwrap();
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("githao --demo") && text.contains("--color"));
}

#[test]
fn rejects_ambiguous_or_invalid_options() {
    for args in [
        ["-n", "0"],
        ["-n", "100001"],
        ["--demo", "."],
        ["-n", "abc"],
    ] {
        let output = binary().args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(output.stderr.starts_with(b"githao"));
    }
}

#[test]
fn pipes_stay_plain_even_when_color_requested() {
    let output = binary().args(["--demo", "--color"]).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("├─╮") && text.contains("[main]") && !text.contains('\x1b'));
}
