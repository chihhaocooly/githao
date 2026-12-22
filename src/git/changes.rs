use super::{Commit, DIFF_OPTIONS, History, Repository, append_patch, clean};
use std::{ffi::OsString, io, process::Command};

#[derive(Clone, Debug)]
pub struct Change {
    pub status: String,
    pub stat: Option<(usize, usize)>,
    path: OsString,
    previous: Option<OsString>,
}

impl Change {
    pub(super) fn new(status: &str, path: &str, previous: Option<&str>) -> Self {
        Self {
            status: clean(status),
            stat: None,
            path: path.into(),
            previous: previous.map(Into::into),
        }
    }

    // 顯示時才清理控制字元，交給 Git 的路徑必須保留原始位元組。
    pub fn name(&self) -> String {
        let name = clean(&self.path.to_string_lossy());
        match &self.previous {
            Some(old) => format!("{} → {name}", clean(&old.to_string_lossy())),
            None => name,
        }
    }

    pub fn summary(&self) -> String {
        format!("{}  {}", self.status, self.name())
    }

    pub fn is_untracked(&self) -> bool {
        self.status == "??"
    }
}

impl Repository {
    // 清單與單檔差異使用相同比對範圍，避免路徑篩選改變合併提交的父節點。
    fn comparison(&self, commit: &Commit) -> Command {
        let mut cmd = self.git();
        for mode in [
            "GIT_LITERAL_PATHSPECS",
            "GIT_GLOB_PATHSPECS",
            "GIT_NOGLOB_PATHSPECS",
            "GIT_ICASE_PATHSPECS",
        ] {
            cmd.env_remove(mode);
        }
        if commit.is_worktree() {
            cmd.arg("diff");
            cmd.arg(commit.parents.first().map_or("--cached", String::as_str));
        } else if let Some(parent) = commit.parents.first() {
            cmd.args(["diff", parent, &commit.id]);
        } else {
            cmd.args(["diff-tree", "-r", "--root", "--no-commit-id", &commit.id]);
        }
        cmd.args(DIFF_OPTIONS)
            .args(["--find-renames", "--no-relative"]);
        cmd
    }

    pub fn changed_files(&self, history: &History, commit: &Commit) -> io::Result<Vec<Change>> {
        let output = self
            .comparison(commit)
            .args(["--raw", "--numstat", "-z", "--"])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other("無法讀取變更檔案"));
        }
        let mut files = parse_changes(&output.stdout)?;
        if commit.is_worktree() {
            files.extend(history.changes.iter().filter(|c| c.is_untracked()).cloned());
        }
        Ok(files)
    }

    pub fn file_diff(&self, commit: &Commit, file: &Change) -> io::Result<Vec<String>> {
        if file.is_untracked() {
            return Ok(vec!["尚未追蹤，僅列出路徑".into()]);
        }
        if file.stat.is_none() {
            return Ok(vec!["二進位檔案，無法顯示逐行差異".into()]);
        }
        let mut cmd = self.comparison(commit);
        if file.previous.is_some() {
            // 改名時舊路徑可能成為新路徑的目錄，兩端都要保留。
            cmd.arg("--diff-filter=RC");
        }
        cmd.args(["--patch", "--"]);
        for name in file.previous.iter().chain([&file.path]) {
            let mut include = OsString::from(":(literal)");
            include.push(name);
            cmd.arg(include);
        }
        if file.previous.is_none() {
            // 即使採用 literal，Git 仍會遞迴比對同名目錄。檔案換成目錄時要排除子路徑。
            let mut exclude = OsString::from(":(exclude,literal)");
            exclude.push(&file.path);
            exclude.push("/");
            cmd.arg(exclude);
        }
        let mut lines = Vec::new();
        append_patch(cmd, &mut lines)?;
        // 標題已有檔名，第一個區塊要能直接看到程式碼。保留純改名與權限變更的說明。
        if let Some(start) = lines.iter().position(|line| line.starts_with("@@")) {
            lines.drain(..start);
        }
        if lines.is_empty() {
            lines.push("沒有可顯示的差異，請按 r 更新".into());
        }
        Ok(lines)
    }
}

fn invalid() -> io::Error {
    io::Error::other("無法解析 Git 檔案變更")
}

fn path(bytes: &[u8]) -> io::Result<OsString> {
    if bytes.is_empty() {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes.to_vec()))
    }
    #[cfg(not(unix))]
    {
        Ok(std::str::from_utf8(bytes).map_err(|_| invalid())?.into())
    }
}

// --raw 先列狀態，--numstat 再依相同順序列出增刪行數。-z 讓檔名內的換行、Tab 也能正確解析。
fn parse_changes(raw: &[u8]) -> io::Result<Vec<Change>> {
    let mut fields = raw.split(|&b| b == 0).peekable();
    let mut files = Vec::new();
    while fields.peek().is_some_and(|s| s.starts_with(b":")) {
        let header = fields.next().ok_or_else(invalid)?;
        let status = header
            .rsplit(|&b| b == b' ')
            .next()
            .and_then(|s| s.first())
            .ok_or_else(invalid)?;
        if !status.is_ascii_uppercase() {
            return Err(invalid());
        }
        let previous = match status {
            b'R' | b'C' => Some(path(fields.next().ok_or_else(invalid)?)?),
            _ => None,
        };
        files.push(Change {
            status: char::from(*status).to_string(),
            path: path(fields.next().ok_or_else(invalid)?)?,
            previous,
            stat: None,
        });
    }
    for file in &mut files {
        let mut columns = fields
            .next()
            .ok_or_else(invalid)?
            .splitn(3, |&b| b == b'\t');
        let added = columns.next().ok_or_else(invalid)?;
        let removed = columns.next().ok_or_else(invalid)?;
        let mut name = columns.next().ok_or_else(invalid)?;
        if name.is_empty() {
            let old = path(fields.next().ok_or_else(invalid)?)?;
            if file.previous.as_ref() != Some(&old) {
                return Err(invalid());
            }
            name = fields.next().ok_or_else(invalid)?;
        }
        if path(name)? != file.path {
            return Err(invalid());
        }
        if (added, removed) != (b"-", b"-") {
            let count = |s: &[u8]| std::str::from_utf8(s).ok()?.parse::<usize>().ok();
            file.stat = Some(count(added).zip(count(removed)).ok_or_else(invalid)?);
        }
    }
    if fields.any(|s| !s.is_empty()) {
        return Err(invalid());
    }
    Ok(files)
}
