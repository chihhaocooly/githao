use super::{Branch, History, Kind, REF_FORMAT, Repository, clean, parse};
use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    thread::{self, JoinHandle},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Upstream {
    pub tracking: String,
    remote: String,
    branch: String,
}

impl Upstream {
    // 追蹤 ref 可以由 fetch refspec 重新命名，不能用第一個斜線猜遠端和分支。
    pub(super) fn parse<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<Self> {
        let tracking = fields.next()?.strip_prefix("refs/remotes/")?;
        let remote = fields.next()?;
        let branch = fields.next()?.strip_prefix("refs/heads/")?;
        if remote == "."
            || remote.starts_with('-')
            || tracking.ends_with("/HEAD")
            || [tracking, remote, branch]
                .iter()
                .any(|s| s.is_empty() || s.contains([' ', '�', ':', '*']) || clean(s) != *s)
        {
            return None;
        }
        Some(Self {
            tracking: tracking.into(),
            remote: remote.into(),
            branch: branch.into(),
        })
    }

    pub fn name(&self) -> String {
        format!("{}/{}", self.remote, self.branch)
    }
}

impl History {
    pub fn upstream_for(&self, branch: &Branch) -> Option<&Upstream> {
        let upstream = self.remote_upstream.as_ref()?;
        (branch.label.kind == Kind::Local
            && branch.label.name == self.branch
            && !matches!(self.branch.as_str(), "" | "(detached)" | "(null)")
            && !self.branch.contains([' ', '�'])
            && Some(&branch.id) == self.head.as_ref()
            && self.remotes.contains(&upstream.remote))
        .then_some(upstream)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Pull,
    Push,
}

pub struct Transfer {
    pub direction: Direction,
    pub target: String,
    child: Child,
    errors: Option<JoinHandle<Vec<u8>>>,
}

impl Transfer {
    fn spawn(mut cmd: Command, direction: Direction, target: String) -> io::Result<Self> {
        let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let mut stderr = child.stderr.take().unwrap();
        // 持續排空管線以免 Git 卡住。診斷可能含憑證，介面只顯示分類過的訊息。
        let errors = thread::spawn(move || {
            const MAX_DIAGNOSTIC_BYTES: u64 = 8192;
            let mut bytes = Vec::new();
            let _ = stderr
                .by_ref()
                .take(MAX_DIAGNOSTIC_BYTES)
                .read_to_end(&mut bytes);
            let _ = io::copy(&mut stderr, &mut io::sink());
            bytes
        });
        Ok(Transfer {
            direction,
            target,
            child,
            errors: Some(errors),
        })
    }

    pub fn poll(&mut self) -> Option<io::Result<()>> {
        let status = match self.child.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) => return None,
            Err(e) => return Some(Err(e)),
        };
        if self
            .errors
            .as_ref()
            .is_some_and(|reader| !reader.is_finished())
        {
            return None;
        }
        let bytes = self
            .errors
            .take()
            .and_then(|r| r.join().ok())
            .unwrap_or_default();
        if status.success() {
            return Some(Ok(()));
        }
        let error = String::from_utf8_lossy(&bytes);
        let reason = if error.contains("non-fast-forward") || error.contains("fetch first") {
            "Push 遭拒，請先拉取遠端更新"
        } else if error.contains("couldn't find remote ref") {
            "遠端找不到上游分支"
        } else if error.contains("remote rejected") {
            "遠端拒絕推送，請檢查分支規則或權限"
        } else {
            "傳輸失敗，請檢查網路、遠端與 Git 登入狀態"
        };
        Some(Err(io::Error::other(reason)))
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Repository {
    fn check_sync<'a>(&self, history: &'a History) -> io::Result<(&'a str, &'a Upstream)> {
        self.ensure_idle()?;
        let reference = format!("refs/heads/{}", history.branch);
        let mut current = self.status("--untracked-files=no")?;
        let refs = self.output(&["for-each-ref", REF_FORMAT, "--", &reference])?;
        parse::labels(&refs, &mut current, false);
        let changed = || io::Error::other("分支或上游已變動，請重新選擇");
        let local = current.branches.first().ok_or_else(changed)?;
        if current.branch != history.branch
            || current.head != history.head
            || current.remote_upstream != history.remote_upstream
            || self
                .output(&["symbolic-ref", "--quiet", "HEAD"])?
                .trim_end()
                != reference
        {
            return Err(changed());
        }
        let upstream = history.upstream_for(local).ok_or_else(changed)?;
        Ok((history.head.as_deref().ok_or_else(changed)?, upstream))
    }

    pub fn start_transfer(&self, history: &History, direction: Direction) -> io::Result<Transfer> {
        let (head, upstream) = self.check_sync(history)?;
        let mut cmd = self.git();
        cmd.env("LC_ALL", "C").env("GIT_TERMINAL_PROMPT", "0");
        match direction {
            Direction::Pull => {
                // 只更新指定的追蹤 ref。網路往返後會再核對 HEAD 才快轉本機分支。
                cmd.args([
                    "fetch",
                    "--quiet",
                    "--no-tags",
                    "--no-prune",
                    "--no-recurse-submodules",
                    "--no-write-fetch-head",
                    "--refmap=",
                    "--",
                    &upstream.remote,
                ])
                .arg(format!(
                    "refs/heads/{}:refs/remotes/{}",
                    upstream.branch, upstream.tracking
                ));
            }
            Direction::Push => {
                // 鎖定確認畫面上的提交與單一目標，不套用其他預設推送 refspec。
                cmd.args([
                    "push",
                    "--quiet",
                    "--no-force",
                    "--no-follow-tags",
                    "--no-recurse-submodules",
                    "--",
                    &upstream.remote,
                ])
                .arg(format!("{head}:refs/heads/{}", upstream.branch));
            }
        }
        Transfer::spawn(cmd, direction, upstream.name())
    }

    pub fn fast_forward(&self, history: &History) -> io::Result<()> {
        let (_, upstream) = self.check_sync(history)?;
        let reference = format!("refs/remotes/{}", upstream.tracking);
        let id = self.output(&["show-ref", "--verify", "--hash", "--", &reference])?;
        let out = self
            .git()
            .env("LC_ALL", "C")
            .args([
                "merge",
                "--ff-only",
                "--no-edit",
                "--no-squash",
                "--no-autostash",
                "--no-overwrite-ignore",
                "--",
                id.trim_end(),
            ])
            .stdout(Stdio::null())
            .output()?;
        if out.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&out.stderr);
        let message = if error.contains("fast-forward") {
            "歷史已分歧，無法快轉。請自行合併或 rebase"
        } else if error.contains("would be overwritten") {
            "拉取會覆寫本機變更，請先提交或用 git stash"
        } else {
            "無法快轉，請用 git status 檢查工作目錄"
        };
        Err(io::Error::other(message))
    }
}
