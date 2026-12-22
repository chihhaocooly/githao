use super::{Branch, History, Kind, Label, Repository};
use std::{io, path::PathBuf, process::Stdio};

const IN_PROGRESS: &[&str] = &[
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_START",
    "rebase-merge",
    "rebase-apply",
    "sequencer",
];

#[derive(Clone)]
pub struct Checkout {
    pub source: Branch,
    pub local_name: String,
}

impl History {
    pub fn checkout_target(&self, source: &Branch) -> Option<Checkout> {
        let local_name = self.switch_name(&source.label)?;
        Some(Checkout {
            source: source.clone(),
            local_name: local_name.to_owned(),
        })
    }

    fn switch_name<'a>(&self, label: &'a Label) -> Option<&'a str> {
        if !label.is_branch() || label.name.contains([' ', '�']) {
            return None;
        }
        let mut name = label.name.as_str();
        if label.kind == Kind::Remote {
            // 遠端名稱也可能含有斜線，移除最長的遠端前綴，保留分支的完整路徑。
            name = self
                .remotes
                .iter()
                .filter_map(|remote| name.strip_prefix(remote.as_str())?.strip_prefix('/'))
                .min_by_key(|suffix| suffix.len())?;
            if self
                .branches
                .iter()
                .any(|b| b.label.kind == Kind::Local && b.label.name == name)
            {
                return None;
            }
        }
        (!matches!(name, "" | "HEAD" | "@")
            && (self.head.is_none() || name != self.branch)
            && !name.starts_with('-'))
        .then_some(name)
    }

    pub fn can_merge(&self, source: &Branch) -> bool {
        let label = &source.label;
        self.head.is_some()
            && !matches!(self.branch.as_str(), "" | "(detached)" | "(null)")
            && label.is_branch()
            && !(label.kind == Kind::Local && label.name == self.branch)
            // 顯示名稱若經過控制字元或無效 UTF-8 替換，不能拿來識別寫入目標。
            && ![&self.branch, &label.name]
                .iter()
                .any(|s| s.contains([' ', '�']))
    }
}

impl Repository {
    pub(super) fn ensure_idle(&self) -> io::Result<PathBuf> {
        // 使用工作樹專屬的 Git 目錄，包含透過 git worktree 建立的專案。
        let dir = self.output(&["rev-parse", "--absolute-git-dir"])?;
        let dir = PathBuf::from(dir.trim_end_matches('\n'));
        for marker in IN_PROGRESS {
            if dir.join(marker).try_exists()? {
                return Err(io::Error::other("請先完成進行中的 Git 操作"));
            }
        }
        Ok(dir)
    }

    pub fn switch(&self, history: &History, target: &Checkout) -> io::Result<()> {
        let label = &target.source.label;
        let local = target.local_name.as_str();
        if history.switch_name(label) != Some(local) {
            return Err(io::Error::other("無法切換到這個分支，請重新選擇"));
        }
        self.ensure_idle()?;
        self.check_branch_state(history, &target.source)?;
        let mut cmd = self.git();
        cmd.env("LC_ALL", "C")
            .args(["switch", "--no-guess", "--no-overwrite-ignore"]);
        if label.kind == Kind::Remote {
            // 讓 Git 一次建立、追蹤及切換。-c 也會拒絕覆寫開啟選單後才建立的分支。
            cmd.args(["--track", "-c", local, "--"])
                .arg(format!("refs/remotes/{}", label.name));
        } else {
            cmd.args(["--", local]);
        }
        let out = cmd.stdout(Stdio::null()).output()?;
        if out.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&out.stderr);
        let message = if error.contains("would be overwritten") {
            "切換會覆寫本機變更，請先保留檔案或提交"
        } else if error.contains("already exists") {
            "已有同名本機分支，請從本機分支切換"
        } else if error.contains("tracking information") {
            "無法設定追蹤，請檢查遠端分支設定"
        } else if error.contains("already used by worktree")
            || error.contains("already checked out")
        {
            "其他工作樹正在使用這個分支"
        } else {
            "切換分支失敗，請用 git status 檢查"
        };
        Err(io::Error::other(message))
    }

    pub fn merge(&self, history: &History, source: &Branch) -> io::Result<()> {
        if !history.can_merge(source) {
            return Err(io::Error::other("請選擇其他分支合併到目前的本機分支"));
        }
        let dir = self.ensure_idle()?;
        let target = self
            .output(&["symbolic-ref", "--quiet", "HEAD"])
            .map_err(|_| io::Error::other("目前不在本機分支，無法合併"))?;
        if target.trim_end() != format!("refs/heads/{}", history.branch) {
            return Err(io::Error::other("分支已變動，請重新確認合併"));
        }
        let current = self.check_branch_state(history, source)?;
        if !current.changes.is_empty() {
            return Err(io::Error::other("請先提交或用 git stash 收起變更"));
        }

        let kind = if source.label.kind == Kind::Remote {
            "remote-tracking branch"
        } else {
            "branch"
        };
        let message = format!(
            "Merge {kind} '{}' into {}",
            source.label.name, history.branch
        );
        // 傳入已確認的提交碼，避免同名標籤或來源分支移動而合併到別的提交。
        let status = self
            .git()
            .args([
                "merge",
                "--no-edit",
                "--no-autostash",
                "--no-overwrite-ignore",
                "--no-squash",
                "--commit",
                "-m",
                &message,
                "--",
                &source.id,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if status.success() {
            return Ok(());
        }
        if dir.join("MERGE_HEAD").try_exists()? {
            return Err(io::Error::other("合併未完成 · git status 檢查衝突"));
        }
        Err(io::Error::other("合併失敗 · git status 檢查工作目錄"))
    }

    fn check_branch_state(&self, history: &History, branch: &Branch) -> io::Result<History> {
        let namespace = if branch.label.kind == Kind::Local {
            "heads"
        } else {
            "remotes"
        };
        let reference = format!("refs/{namespace}/{}", branch.label.name);
        let tip = self
            .output(&["show-ref", "--verify", "--hash", "--", &reference])
            .map_err(|_| io::Error::other("找不到選取的分支，請重新選擇"))?;
        let current = self.status("--untracked-files=no")?;
        if tip.trim_end() != branch.id
            || current.branch != history.branch
            || current.head != history.head
        {
            return Err(io::Error::other("分支已變動，請重新選擇"));
        }
        Ok(current)
    }
}
