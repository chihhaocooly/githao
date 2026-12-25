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
fn parent_directory_uses_the_first_project_for_plain_output() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let empty = binary().current_dir(root).output().unwrap();
    assert!(!empty.status.success());
    assert!(
        String::from_utf8(empty.stderr)
            .unwrap()
            .contains("父資料夾")
    );

    for name in ["beta", "alpha"] {
        let dir = root.join(name);
        let init = Command::new("git")
            .args(["init", "-q", "--template=", "-b", "main"])
            .arg(&dir)
            .output()
            .unwrap();
        assert!(init.status.success());
        std::fs::write(dir.join("untracked"), "").unwrap();
        if name == "beta" {
            std::fs::write(dir.join("extra"), "").unwrap();
        }
    }
    for output in [
        binary().current_dir(root).output().unwrap(),
        binary().arg(root).arg("--print").output().unwrap(),
        binary().arg("-C").arg(root).output().unwrap(),
    ] {
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("尚未提交的變更（1）") && !text.contains("（2）"));
        assert!(!text.contains('\x1b'));
    }
}

#[test]
fn demo_ignores_external_git_config_after_setup() {
    let output = binary()
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.bare")
        .env("GIT_CONFIG_VALUE_0", "true")
        .args(["--demo", "--print"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("[origin/main]")
    );
}

#[test]
fn pipes_stay_plain_even_when_color_requested() {
    let output = binary().args(["--demo", "--color"]).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("├─╮") && text.contains("[main]") && !text.contains('\x1b'));
    assert!(text.starts_with('◇'));
    assert_eq!(text.matches('○').count(), 1);
    assert!(
        text.lines()
            .any(|s| s.starts_with('○') && s.contains("[main]"))
    );
}
