use crate::git::Repository;
use std::{fs, io, process::Stdio};
use tempfile::TempDir;

// 在暫存 repo 中使用真正的提交和合併，讓示範與實際專案走同一套讀取及繪圖流程。
pub fn create() -> io::Result<TempDir> {
    let dir = tempfile::Builder::new().prefix("githao-demo-").tempdir()?;
    let path = dir.path();
    let repo = Repository::demo(&dir);
    let run = |args: &[&str]| run_git(&repo, args);
    let add = |file: &str, content: &str, title: &str| -> io::Result<()> {
        fs::write(path.join(file), content)?;
        run(&["add", "--", file])?;
        run(&["commit", "-qm", title])
    };
    run(&["init", "-q", "--template=", "-b", "main"])?;
    // 把示範遠端放在暫存目錄裡，讓 Pull 和 Push 使用真正的 Git 傳輸。
    let origin = ".git/demo-origin.git";
    run(&["init", "-q", "--bare", "--template=", "-b", "main", origin])?;
    run(&["remote", "add", "origin", origin])?;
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
    run(&["push", "-qu", "origin", "feature/voice:refs/heads/voice"])?;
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
    run(&["push", "-qu", "origin", "main"])?;
    add("story.txt", "第一幕\n第二幕\n尾聲\n", "加入片尾旁白")?;
    fs::write(path.join("voice.toml"), "speed = 1.2\n")?;
    Ok(dir)
}

fn run_git(repo: &Repository, args: &[&str]) -> io::Result<()> {
    let status = repo
        .git()
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("無法建立暫存示範專案"))
    }
}
