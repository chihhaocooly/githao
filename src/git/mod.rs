mod branches;
mod changes;
mod parse;
mod sync;

pub use branches::Checkout;
pub use changes::Change;
use std::{
    collections::HashMap,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub use sync::{Direction, Transfer, Upstream};

const MAX_DIFF_BYTES: u64 = 1024 * 1024;
// 所有檢視都只需要純文字，避免呼叫專案設定的外部差異及轉檔程式。
const DIFF_OPTIONS: [&str; 3] = ["--no-color", "--no-ext-diff", "--no-textconv"];
const LOG_FORMAT: &str = "--format=%H%x00%P%x00%as%x00%an%x00%s";
const REF_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(*objectname)%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)";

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

impl Label {
    pub fn is_branch(&self) -> bool {
        self.kind == Kind::Local || (self.kind == Kind::Remote && !self.name.ends_with("/HEAD"))
    }
}

#[derive(Debug, Clone)]
pub struct Branch {
    pub label: Label,
    pub id: String,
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
    pub remote_upstream: Option<Upstream>,
    pub changes: Vec<Change>,
    pub branches: Vec<Branch>,
    remotes: Vec<String>,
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
    is_demo: bool,
}

impl Repository {
    pub fn demo(dir: &tempfile::TempDir) -> Self {
        Self {
            path: dir.path().into(),
            name: "示範專案".into(),
            is_demo: true,
        }
    }

    pub(crate) fn git(&self) -> Command {
        let mut cmd = Command::new("git");
        if self.is_demo {
            // 示範期間也須隔離使用者的 hooks、遠端網址改寫與推送設定。
            for (key, _) in std::env::vars_os() {
                if key.to_string_lossy().starts_with("GIT_") {
                    cmd.env_remove(key);
                }
            }
            cmd.env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .args([
                    "-c",
                    "user.name=Demo",
                    "-c",
                    "user.email=demo@example.invalid",
                    "-c",
                    "core.hooksPath=/dev/null",
                ]);
        }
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
        cmd.current_dir(&self.path)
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

    fn output(&self, args: &[&str]) -> io::Result<String> {
        let out = self.git().args(args).output()?;
        if !out.status.success() {
            return Err(io::Error::other(format!(
                "Git {} 讀取失敗，請確認工作目錄與存取權限",
                args[0]
            )));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn open(dir: &Path) -> io::Result<Self> {
        let mut repo = Self {
            path: dir.into(),
            name: String::new(),
            is_demo: false,
        };
        let root = repo
            .output(&["rev-parse", "--show-toplevel"])
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound && dir.exists() {
                    io::Error::other("找不到 Git，請確認 Git 已安裝")
                } else {
                    io::Error::other(
                        "無法開啟 Git 工作目錄。請在專案內執行，或用 githao --demo 試跑",
                    )
                }
            })?;
        repo.path = PathBuf::from(root.strip_suffix('\n').unwrap_or(&root));
        repo.name = clean(&repo.path.file_name().unwrap_or_default().to_string_lossy());
        Ok(repo)
    }

    fn status(&self, untracked: &str) -> io::Result<History> {
        let status = self.output(&["status", "--porcelain=v2", "-z", "--branch", untracked])?;
        Ok(parse::status(&status))
    }

    pub fn history(&self, filter: &Filter) -> io::Result<History> {
        let mut history = self.status("--untracked-files=normal")?;
        let refs = self.output(&[
            "for-each-ref",
            REF_FORMAT,
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ])?;
        let labels = parse::labels(&refs, &mut history, filter.show_remotes);
        if history.remote_upstream.is_some()
            || history
                .branches
                .iter()
                .any(|b| b.label.kind == Kind::Remote)
        {
            history.remotes = self
                .output(&["remote"])?
                .lines()
                .map(str::to_owned)
                .collect();
        }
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
        parse::commits(&self.output(&args)?, labels)
    }

    pub fn details(&self, history: &History, commit: &Commit) -> io::Result<Vec<String>> {
        let mut lines = Vec::new();
        let mut cmd = self.git();
        if commit.is_worktree() {
            lines.extend(history.changes.iter().map(Change::summary));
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
        cmd.args(DIFF_OPTIONS).args(["--stat", "--patch", "--"]);
        append_patch(cmd, &mut lines)?;
        Ok(lines)
    }
}

fn append_patch(mut cmd: Command, lines: &mut Vec<String>) -> io::Result<()> {
    // 避免大型 patch 耗盡記憶體。
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(MAX_DIFF_BYTES + 1)
        .read_to_end(&mut bytes);
    let truncated = bytes.len() as u64 > MAX_DIFF_BYTES;
    bytes.truncate(MAX_DIFF_BYTES as usize);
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
