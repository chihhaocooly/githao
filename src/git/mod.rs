mod parse;

use std::{
    collections::HashMap,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_DIFF_BYTES: u64 = 1024 * 1024;
const LOG_FORMAT: &str = "--format=%H%x00%P%x00%as%x00%an%x00%s";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Local,
    Remote,
    Tag,
    Head,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    pub day: String,
    pub summary: String,
    pub labels: Vec<Label>,
}

impl Commit {
    pub fn short_id(&self) -> &str {
        self.id.get(..7).unwrap_or(&self.id)
    }

    pub fn is_worktree(&self) -> bool {
        self.id.is_empty()
    }

    pub fn matches(&self, query: &str) -> bool {
        [&self.summary, &self.id, &self.author, &self.day]
            .into_iter()
            .chain(self.labels.iter().map(|label| &label.name))
            .any(|s| s.to_lowercase().contains(query))
    }
}

#[derive(Default)]
pub struct History {
    pub commits: Vec<Commit>,
    pub branch: String,
    pub head: Option<String>,
    pub changes: Vec<String>,
    pub branches: Vec<Label>,
    pub has_more: bool,
}

#[derive(Clone)]
pub struct Filter {
    pub show_remotes: bool,
    pub branch: Option<Label>,
    pub limit: usize,
}

pub struct Repository {
    path: PathBuf,
    pub name: String,
}

fn git(path: &Path) -> Command {
    let mut cmd = Command::new("git");
    // -C 指定的工作目錄應優先於外層 Git 子程序傳入的位置。
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(key);
    }
    cmd.current_dir(path)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args([
            "--no-pager",
            "--no-optional-locks",
            "-c",
            "color.ui=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotePath=false",
        ])
        .stdin(Stdio::null());
    cmd
}

fn output(path: &Path, args: &[&str]) -> io::Result<String> {
    let out = git(path).args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "Git {} 讀取失敗，請確認工作目錄與存取權限",
            args[0]
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Repository {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let root = output(dir, &["rev-parse", "--show-toplevel"]).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound && dir.exists() {
                io::Error::other("找不到 Git，請確認 Git 已安裝")
            } else {
                io::Error::other("無法開啟 Git 工作目錄。請在專案內執行，或用 githao --demo 試跑")
            }
        })?;
        let path = PathBuf::from(root.strip_suffix('\n').unwrap_or(&root));
        let name = clean(&path.file_name().unwrap_or_default().to_string_lossy());
        Ok(Self { path, name })
    }

    pub fn history(&self, filter: &Filter) -> io::Result<History> {
        let status = output(
            &self.path,
            &[
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--untracked-files=normal",
            ],
        )?;
        let mut history = parse::status(&status);
        let refs = output(
            &self.path,
            &[
                "for-each-ref",
                "--format=%(refname)%00%(objectname)%00%(*objectname)",
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
        )?;
        let labels = parse::labels(&refs, &mut history, filter.show_remotes);
        let current = filter
            .branch
            .as_ref()
            .is_none_or(|b| b.kind == Kind::Local && b.name == history.branch);
        if history.head.is_some() || !labels.is_empty() {
            history.commits = self.log(filter, &history, labels)?;
            history.has_more = history.commits.len() > filter.limit;
            history.commits.truncate(filter.limit);
        }
        if current && !history.changes.is_empty() {
            history.commits.insert(
                0,
                Commit {
                    summary: format!("尚未提交的變更（{}）", history.changes.len()),
                    parents: history.head.iter().cloned().collect(),
                    ..Default::default()
                },
            );
        }
        Ok(history)
    }

    fn log(
        &self,
        filter: &Filter,
        history: &History,
        labels: HashMap<String, Vec<Label>>,
    ) -> io::Result<Vec<Commit>> {
        let limit = format!("--max-count={}", filter.limit + 1);
        let mut args = vec![
            "log",
            "-z",
            "--topo-order",
            "--no-decorate",
            "--no-show-signature",
            "--no-notes",
            &limit,
            LOG_FORMAT,
        ];
        if let Some(selected) = &filter.branch {
            let target = labels
                .iter()
                .find(|(_, refs)| refs.iter().any(|r| r == selected))
                .ok_or_else(|| io::Error::other("找不到選取的分支，請切回全部分支"))?;
            args.push(target.0);
        } else {
            if let Some(id) = &history.head {
                args.push(id);
            }
            args.extend(["--branches", "--tags"]);
            if filter.show_remotes {
                args.push("--remotes");
            }
        }
        args.push("--");
        parse::commits(&output(&self.path, &args)?, labels)
    }

    pub fn details(&self, history: &History, commit: &Commit) -> io::Result<Vec<String>> {
        let mut lines = Vec::new();
        let mut cmd = git(&self.path);
        if commit.is_worktree() {
            lines.extend(history.changes.iter().cloned());
            lines.push(String::new());
            cmd.arg("diff");
            if history.head.is_some() {
                cmd.arg("HEAD");
            } else {
                cmd.arg("--cached");
            }
        } else {
            lines.extend([
                commit.id.clone(),
                format!("{}   {}", commit.author, commit.day),
                String::new(),
            ]);
            cmd.args([
                "show",
                "--no-show-signature",
                "--format=%B",
                "--diff-merges=first-parent",
                &commit.id,
            ]);
        }
        append_patch(cmd, &mut lines)?;
        Ok(lines)
    }
}

fn append_patch(mut cmd: Command, lines: &mut Vec<String>) -> io::Result<()> {
    // 避免大型 patch 耗盡記憶體，也不執行 repo 設定的外部 diff 程式。
    let mut child = cmd
        .args([
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--stat",
            "--patch",
            "--",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(MAX_DIFF_BYTES + 1)
        .read_to_end(&mut bytes);
    let truncated = bytes.len() as u64 > MAX_DIFF_BYTES;
    if truncated || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if !truncated && !status.success() {
        return Err(io::Error::other("無法讀取這筆變更"));
    }
    lines.extend(String::from_utf8_lossy(&bytes).lines().map(clean));
    if truncated {
        lines.push("… 僅顯示前 1 MiB 的內容".into());
    }
    Ok(())
}

// 不讓提交訊息、檔名或 patch 中的控制碼影響終端機。
pub fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}
