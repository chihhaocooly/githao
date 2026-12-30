use super::{Branch, Change, Commit, History, Kind, Label, Upstream, clean};
use std::{collections::HashMap, io};

pub(super) fn is_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn status(raw: &[u8]) -> io::Result<History> {
    let mut history = History::default();
    let mut entries = raw.split(|&b| b == 0);
    let invalid = || io::Error::other("Git 工作目錄狀態格式錯誤");
    while let Some(item) = entries.next() {
        if let Some(id) = item.strip_prefix(b"# branch.oid ") {
            let id = std::str::from_utf8(id).map_err(|_| invalid())?;
            history.head = is_oid(id).then(|| id.to_string());
        } else if let Some(name) = item.strip_prefix(b"# branch.head ") {
            history.branch = clean(&String::from_utf8_lossy(name));
        } else if let Some(path) = item.strip_prefix(b"? ") {
            history.changes.push(Change::new("??", path, None)?);
        } else {
            // porcelain v2 的重新命名項目多帶一個 NUL 分隔的舊路徑。
            let fields = match item.first() {
                Some(b'1') => 9,
                Some(b'2') => 10,
                Some(b'u') => 11,
                _ => continue,
            };
            let mut parts = item.splitn(fields, |&b| b == b' ');
            let state =
                std::str::from_utf8(parts.nth(1).ok_or_else(invalid)?).map_err(|_| invalid())?;
            let path = parts.last().ok_or_else(invalid)?;
            let from = if fields == 10 {
                Some(entries.next().ok_or_else(invalid)?)
            } else {
                None
            };
            history.changes.push(Change::new(state, path, from)?);
        }
    }
    Ok(history)
}

pub(super) fn labels(
    raw: &str,
    history: &mut History,
    remotes: bool,
) -> HashMap<String, Vec<Label>> {
    let mut labels: HashMap<String, Vec<Label>> = HashMap::new();
    for line in raw.lines() {
        let mut fields = line.split('\0');
        let (Some(r), Some(id), Some(peeled)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let target = if peeled.is_empty() { id } else { peeled };
        if !is_oid(target) {
            continue;
        }
        let (kind, name) = if let Some(n) = r.strip_prefix("refs/heads/") {
            (Kind::Local, n)
        } else if let Some(n) = r.strip_prefix("refs/remotes/").filter(|_| remotes) {
            (Kind::Remote, n)
        } else if let Some(n) = r.strip_prefix("refs/tags/") {
            (Kind::Tag, n)
        } else {
            continue;
        };
        let label = Label {
            name: clean(name),
            kind,
        };
        // HEAD 可指向遠端 ref，不能從 status 的佔位字串或相同的提交碼推斷目前分支。
        if kind == Kind::Local
            && name == history.branch
            && history.head.as_deref() == Some(target)
            && fields.next() == Some("*")
        {
            history.has_local_head = true;
            history.remote_upstream = Upstream::parse(fields);
        }
        if label.is_branch() {
            history.branches.push(Branch {
                label: label.clone(),
                id: target.to_owned(),
            });
        }
        labels.entry(target.to_owned()).or_default().push(label);
    }
    if let Some(id) = &history.head {
        let list = labels.entry(id.clone()).or_default();
        if history.has_local_head
            && let Some(index) = list
                .iter()
                .position(|r| r.kind == Kind::Local && r.name == history.branch)
        {
            list.swap(0, index);
        } else {
            list.insert(
                0,
                Label {
                    name: "HEAD".to_owned(),
                    kind: Kind::Head,
                },
            );
        }
    }
    labels
}

pub(super) fn commits(
    raw: &str,
    mut labels: HashMap<String, Vec<Label>>,
) -> io::Result<Vec<Commit>> {
    let mut result = Vec::new();
    let mut fields = raw.split_terminator('\0');
    while let Some(id) = fields.next() {
        let (Some(p), Some(authored_at), Some(author), Some(summary)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(io::Error::other("不完整的 Git 歷史"));
        };
        if !is_oid(id) || !p.split_whitespace().all(is_oid) {
            return Err(io::Error::other("提交識別碼格式錯誤"));
        }
        result.push(Commit {
            id: id.to_owned(),
            parents: p.split_whitespace().map(str::to_string).collect(),
            author: clean(author),
            authored_at: clean(authored_at),
            summary: clean(summary),
            labels: labels.remove(id).unwrap_or_default(),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_branch_at_the_same_commit_is_not_proof_of_a_local_head() {
        let id = "a".repeat(40);
        let raw = format!("# branch.oid {id}\0# branch.head main\0");
        let mut history = status(raw.as_bytes()).unwrap();
        let refs = format!(
            "refs/heads/main\0{id}\0\0 \0refs/remotes/origin/main\0origin\0refs/heads/main\n\
             refs/heads/topic\0{id}\0\0 \0\0\0\n\
             refs/remotes/origin/main\0{id}\0\0*\0\0\0\n"
        );
        labels(&refs, &mut history, false);
        assert!(!history.can_merge(&history.branches[1]));
        assert!(history.remote_upstream.is_none());
    }

    #[test]
    fn status_rename_consumes_old_path_and_newline_is_safe() {
        let raw = "2 R. N... 100644 100644 100644 a b R100 新 檔\0舊 檔\0? f\ng\0";
        let changes = status(raw.as_bytes()).unwrap().changes;
        assert_eq!(changes[0].summary(), "R.  舊 檔 → 新 檔");
        assert_eq!(changes[1].summary(), "??  f g");
    }

    #[test]
    fn nul_safe_log_and_sha256() {
        let id = "a".repeat(64);
        let raw = format!("{id}\0\02025-01-02 07:05\0作者\0包含|和\x1b[31m控制碼\0");
        let rows = commits(&raw, HashMap::new()).unwrap();
        assert_eq!(rows[0].authored_at, "2025-01-02 07:05");
        assert_eq!(rows[0].summary, "包含|和 [31m控制碼");
        assert!(commits("invalid\0", HashMap::new()).is_err());
    }
}
