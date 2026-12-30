use super::{Repository, clean};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

// 檔名只在顯示時才允許替換無效字元，避免 Git 讀寫到同名的其他路徑。
pub(super) fn os_path(bytes: &[u8]) -> io::Result<OsString> {
    let invalid = || io::Error::other("Git 路徑格式錯誤");
    if bytes.is_empty() || bytes.contains(&0) {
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

fn absolute_path(bytes: &[u8]) -> io::Result<PathBuf> {
    // 目錄本身也可能以換行結尾，只移除 rev-parse 額外輸出的一個換行。
    let path = PathBuf::from(os_path(bytes.strip_suffix(b"\n").unwrap_or(bytes))?);
    if !path.is_absolute() {
        return Err(io::Error::other("Git 未提供絕對路徑"));
    }
    Ok(path)
}

impl Repository {
    pub(super) fn git_path(&self, option: &str) -> io::Result<PathBuf> {
        absolute_path(&self.raw_output(&["rev-parse", option])?)
    }

    pub fn open(dir: &Path) -> io::Result<Self> {
        let mut repo = Self {
            path: dir.into(),
            name: String::new(),
            is_demo: false,
        };
        repo.path = repo.git_path("--show-toplevel").map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound && dir.exists() {
                io::Error::new(io::ErrorKind::NotFound, "找不到 Git，請確認 Git 已安裝")
            } else {
                io::Error::other(
                    "無法開啟 Git 工作目錄。請指定 Git 專案或包含專案的父資料夾，或用 githao --demo 試跑",
                )
            }
        })?;
        repo.name = clean(&repo.path.file_name().unwrap_or_default().to_string_lossy());
        Ok(repo)
    }

    pub fn children(dir: &Path) -> io::Result<Vec<Self>> {
        let mut repos = Vec::new();
        for entry in fs::read_dir(dir.canonicalize()?)?.flatten() {
            if !entry.file_type().is_ok_and(|ty| ty.is_dir()) {
                continue;
            }
            let path = entry.path();
            // 連結工作樹的 .git 是檔案，一般專案的 .git 是目錄。
            if path.join(".git").exists()
                && let Ok(repo) = Self::open(&path)
                // Windows 的 canonicalize 會加上延伸路徑前綴，Git 回傳的根目錄也要用相同格式比較。
                && repo.path.canonicalize().is_ok_and(|root| root == path)
            {
                repos.push(repo);
            }
        }
        repos.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(repos)
    }

    pub(super) fn ensure_root(&self) -> io::Result<()> {
        // 另一份 clone 可以有完全相同的 HEAD 和分支，操作前仍須核對工作目錄。
        if !self.is_demo && self.git_path("--show-toplevel")? != self.path {
            return Err(io::Error::other("專案根目錄已變更，請重新開啟專案"));
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn git_paths_keep_raw_bytes_and_trailing_newlines() {
        let path = absolute_path(b"/repo-\xff\n\n").unwrap();
        assert_eq!(path.as_os_str().as_bytes(), b"/repo-\xff\n");
        assert!(absolute_path(b"relative\n").is_err());
        assert!(absolute_path(b"/one\0two\n").is_err());
    }
}
