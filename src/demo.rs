use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

// 在暫存 repo 中使用真正的提交和合併，讓示範與實際專案走同一套讀取及繪圖流程。
pub fn create() -> io::Result<TempDir> {
    let dir = tempfile::Builder::new().prefix("githao-demo-").tempdir()?;
    let path = dir.path();
    let run = |args: &[&str]| run_git(path, args);
    let add = |file: &str, content: &str, title: &str| -> io::Result<()> {
        fs::write(path.join(file), content)?;
        run(&["add", "--", file])?;
        run(&["commit", "-qm", title])
    };
    run(&["init", "-q", "--template=", "-b", "main"])?;
    add("README.md", "# 聲音日記\n", "建立聲音日記專案")?;
    add("story.txt", "第一幕\n", "補上故事腳本")?;
    run(&["switch", "-qc", "feature/voice"])?;
    add("voice.toml", "speed = 1.0\n", "加入旁白語速設定")?;
    run(&["switch", "-qc", "feature/subtitles"])?;
    add("subtitles.txt", "你好\nHello\n", "完成雙語字幕")?;
    run(&["switch", "-q", "feature/voice"])?;
    add("voice.toml", "speed = 1.1\n", "微調旁白節奏")?;
    run(&[
        "merge",
        "-q",
        "--no-ff",
        "feature/subtitles",
        "-m",
        "合併雙語字幕",
    ])?;
    run(&["update-ref", "refs/remotes/origin/voice", "HEAD"])?;
    run(&["switch", "-q", "main"])?;
    add("story.txt", "第一幕\n第二幕\n", "新增第二幕")?;
    run(&[
        "merge",
        "-q",
        "--no-ff",
        "feature/voice",
        "-m",
        "合併旁白與字幕",
    ])?;
    run(&["tag", "v1.0"])?;
    add("README.md", "# 聲音日記\n\n繁體中文版\n", "更新專案說明")?;
    run(&["update-ref", "refs/remotes/origin/main", "HEAD"])?;
    add("story.txt", "第一幕\n第二幕\n尾聲\n", "加入片尾旁白")?;
    fs::write(path.join("voice.toml"), "speed = 1.2\n")?;
    Ok(dir)
}

fn run_git(path: &Path, args: &[&str]) -> io::Result<()> {
    let mut command = Command::new("git");
    // 避開使用者的 hook、簽章設定與外部 GIT_DIR，確保寫入只發生在示範目錄。
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    let status = command
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Demo",
            "-c",
            "user.email=demo@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("無法建立暫存示範專案"))
    }
}
