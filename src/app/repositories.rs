use super::{App, Filter, K, Mode, Repository, navigate};
use std::{io, path::Path};

// 選單疊在原檢視上，取消時保留展開的檔案、差異和捲動位置。
pub struct RepoPicker {
    pub cursor: usize,
    pub first: usize,
}

impl App {
    pub fn open(dir: &Path, limit: usize) -> io::Result<Self> {
        let mut error = match Repository::open(dir) {
            Ok(repo) => return Self::new(repo, limit),
            Err(e) if e.kind() == io::ErrorKind::NotFound || !dir.is_dir() => return Err(e),
            Err(e) => e,
        };
        let repos = Repository::children(dir)?;
        // 只載入第一個能顯示的專案，其他專案等切換時再讀取歷史。
        for repo in &repos {
            match Self::new(repo.clone(), limit) {
                Ok(mut app) => {
                    app.repos = repos;
                    return Ok(app);
                }
                Err(e) => error = e,
            }
        }
        Err(error)
    }

    pub fn can_pick_repo(&self) -> bool {
        self.repos.len() > 1
            && matches!(
                self.mode,
                Mode::Browse | Mode::Expanded(_) | Mode::Detail(_)
            )
    }

    pub(super) fn open_repo_picker(&mut self) {
        let Some(cursor) = self.repos.iter().position(|repo| repo == &self.repo) else {
            return;
        };
        self.notice.clear();
        self.repo_picker = Some(RepoPicker { cursor, first: 0 });
    }

    pub(super) fn repo_key(&mut self, key: K) -> io::Result<()> {
        let Some(picker) = &mut self.repo_picker else {
            return Ok(());
        };
        let page = usize::from(self.view.popup.height.max(1));
        if let Some(i) = navigate(key, picker.cursor, page, self.repos.len() - 1) {
            picker.cursor = i;
        } else if key == K::Enter {
            let index = picker.cursor;
            self.select_repo(index)?;
        } else if matches!(key, K::Esc | K::Char('q' | 'p')) {
            self.repo_picker = None;
        }
        Ok(())
    }

    pub(super) fn select_repo(&mut self, index: usize) -> io::Result<()> {
        self.repo_picker = None;
        let Some(repo) = self.repos.get(index) else {
            return Ok(());
        };
        if repo == &self.repo {
            return Ok(());
        }
        let filter = Filter {
            branch: None,
            ..self.filter.clone()
        };
        // 載入成功後才整體替換，讓圖表和後續 Git 操作始終對應同一個專案。
        let mut next = Self::load(repo.clone(), filter).map_err(|_| {
            io::Error::other(format!("無法開啟專案 {}，請確認工作目錄與權限", repo.name))
        })?;
        next.repos = std::mem::take(&mut self.repos);
        *self = next;
        Ok(())
    }
}
