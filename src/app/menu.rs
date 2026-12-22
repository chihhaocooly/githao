use super::{App, Branch, K, Label, Mode, navigate};
use crate::git::{Checkout, Direction, Kind};
use ratatui::layout::Position;
use std::io;

#[derive(Clone)]
pub enum Action {
    Details,
    Filter(Option<Label>),
    Merge(Branch),
    Switch(Checkout),
    Pull(String),
    Push(String),
    Refresh,
}

pub struct Menu {
    pub anchor: Option<Position>,
    pub items: Vec<Action>,
    pub cursor: usize,
    pub first: usize,
}

impl App {
    pub(super) fn commit_menu(&mut self, anchor: Option<Position>) {
        let Some(commit) = self.current() else { return };
        // 點分支標籤時只列出該分支，點列上其他位置時保留所有同一提交的分支。
        let hit = anchor.and_then(|pos| {
            self.view
                .labels
                .iter()
                .find(|(rect, _)| rect.contains(pos))
                .map(|(_, i)| *i)
        });
        let mut items = vec![Action::Details];
        for (i, label) in commit.labels.iter().enumerate() {
            if label.is_branch() && hit.is_none_or(|index| index == i) {
                self.branch_actions(
                    &mut items,
                    &Branch {
                        label: label.clone(),
                        id: commit.id.clone(),
                    },
                );
            }
        }
        self.show_menu(items, anchor);
    }

    pub(super) fn branch_menu(&mut self, index: usize, anchor: Option<Position>) {
        let mut items = Vec::new();
        if let Some(branch) = index
            .checked_sub(1)
            .and_then(|i| self.history.branches.get(i))
        {
            self.branch_actions(&mut items, branch);
        }
        self.show_menu(items, anchor);
    }

    fn branch_actions(&self, items: &mut Vec<Action>, branch: &Branch) {
        items.push(Action::Filter(Some(branch.label.clone())));
        if let Some(upstream) = self.history.upstream_for(branch) {
            items.push(Action::Pull(upstream.name()));
            items.push(Action::Push(upstream.name()));
        }
        if self.history.can_merge(branch) {
            items.push(Action::Merge(branch.clone()));
        }
        if let Some(target) = self.history.checkout_target(branch) {
            items.push(Action::Switch(target));
        }
    }

    fn show_menu(&mut self, mut items: Vec<Action>, anchor: Option<Position>) {
        if self.filter.branch.is_some() || items.is_empty() {
            items.push(Action::Filter(None));
        }
        items.push(Action::Refresh);
        self.notice.clear();
        self.mode = Mode::Menu(Menu {
            anchor,
            items,
            cursor: 0,
            first: 0,
        });
    }

    pub(super) fn menu_key(&mut self, key: K) -> io::Result<()> {
        let Mode::Menu(menu) = &mut self.mode else {
            return Ok(());
        };
        let page = usize::from(self.view.popup.height);
        if let Some(i) = navigate(key, menu.cursor, page, menu.items.len() - 1) {
            menu.cursor = i;
        } else if key == K::Enter {
            let index = menu.cursor;
            self.menu_action(index)?;
        } else if matches!(key, K::Esc | K::Char('q' | 'm')) {
            self.mode = Mode::Browse;
        }
        Ok(())
    }

    pub(super) fn menu_action(&mut self, index: usize) -> io::Result<()> {
        let Mode::Menu(menu) = &self.mode else {
            return Ok(());
        };
        let Some(action) = menu.items.get(index).cloned() else {
            return Ok(());
        };
        self.mode = Mode::Browse;
        match action {
            Action::Details => self.open_details()?,
            Action::Filter(branch) => self.filter_branch(branch)?,
            Action::Merge(source) => self.mode = Mode::ConfirmMerge(source),
            Action::Switch(target) => self.switch_branch(target),
            Action::Pull(_) => self.start_transfer(Direction::Pull),
            Action::Push(target) => self.mode = Mode::ConfirmPush(target),
            Action::Refresh => self.reload(self.filter.clone())?,
        }
        Ok(())
    }

    pub(super) fn select_head(&mut self) -> io::Result<()> {
        let head_index = |app: &Self| {
            app.history
                .commits
                .iter()
                .position(|c| Some(&c.id) == app.history.head.as_ref())
        };
        if let Some(index) = head_index(self) {
            self.selected = index;
            return Ok(());
        }
        // 篩選條件或載入筆數可能擋住新 HEAD，這時才改為只看目前分支。
        self.filter_branch(Some(Label {
            kind: Kind::Local,
            name: self.history.branch.clone(),
        }))?;
        self.selected = head_index(self).unwrap_or(0);
        Ok(())
    }

    fn switch_branch(&mut self, target: Checkout) {
        if let Err(error) = self.repo.switch(&self.history, &target) {
            // 分支可能在選單開啟後被刪除，原本的篩選條件也可能已失效。
            let refreshed = self.reload(self.filter.clone()).or_else(|_| self.branch(0));
            self.notice = if refreshed.is_err() {
                format!("{error}，請按 r 重新讀取")
            } else if self.history.branch == target.local_name {
                format!("已在 {}，但 Git 回報錯誤", self.history.branch)
            } else {
                error.to_string()
            };
            return;
        }
        if self.branch(0).is_err() {
            self.notice = "已切換分支，請按 r 重新讀取".into();
            return;
        }
        if self.history.branch != target.local_name {
            self.notice = "目前分支已變動，請確認右上角的分支名稱".into();
            return;
        }
        if self.select_head().is_err() {
            self.notice = "已切換分支，請按 r 重新讀取".into();
            return;
        }
        self.notice = format!("已切換到 {}", self.history.branch);
        if target.source.label.kind == Kind::Remote {
            let remote = &target.source.label.name;
            if self
                .history
                .remote_upstream
                .as_ref()
                .is_some_and(|up| up.tracking == *remote)
            {
                self.notice.push_str(&format!("，追蹤 {remote}"));
            } else {
                self.notice = "已切換，請用 git branch -vv 確認上游設定".into();
            }
        }
    }

    pub(super) fn confirm_action(&mut self) {
        // 視窗太小、無法顯示完整來源與目標時，鍵盤也不能跳過確認。
        if self.view.confirm.is_empty() {
            return;
        }
        match self.mode {
            Mode::ConfirmMerge(_) => self.confirm_merge(),
            Mode::ConfirmPush(_) => self.start_transfer(Direction::Push),
            _ => {}
        }
    }

    fn confirm_merge(&mut self) {
        let Mode::ConfirmMerge(source) = &self.mode else {
            return;
        };
        let old_head = self.history.head.clone();
        let result = self.repo.merge(&self.history, source);
        self.mode = Mode::Browse;
        // 即使 Git 回報衝突，也要重新載入工作目錄，避免留在來源分支的篩選畫面。
        if self.branch(0).is_err() {
            self.notice = match result {
                Ok(()) => "Git 已執行合併，請按 r 重新讀取".into(),
                Err(e) => format!("{e}，請按 r 重新讀取"),
            };
            return;
        }
        self.notice = match result {
            Err(e) => {
                if !self.history.changes.is_empty() {
                    self.selected = 0;
                }
                e.to_string()
            }
            Ok(()) if self.history.head == old_head => "目前分支已包含這些提交".into(),
            Ok(()) if self.select_head().is_err() => "已合併，請按 r 重新讀取".into(),
            Ok(()) => format!("已合併到 {}", self.history.branch),
        };
    }
}
