mod changes;
mod menu;
mod mouse;
mod repositories;
mod sync;

use crate::{
    git::{Branch, Commit, Filter, History, Label, Repository, Transfer},
    graph::Graph,
};
pub use changes::{Expansion, Patch};
use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
pub use menu::{Action, Menu};
use ratatui::layout::Rect;
pub use repositories::RepoPicker;
use std::io;
use unicode_segmentation::UnicodeSegmentation;

pub enum Mode {
    Browse,
    Search {
        selected: usize,
        first: usize,
        query: String,
    },
    Branches(usize),
    Menu(Menu),
    ConfirmMerge(Branch),
    ConfirmPush(String),
    Syncing(Transfer),
    Help(usize),
    Expanded(Expansion),
    Detail(Patch),
}

#[derive(Default)]
pub struct View {
    pub top: u16,
    pub first_commit: usize,
    pub count: usize,
    pub expansion: Rect,
    pub files: Rect,
    pub diff: Rect,
    pub repo_button: Rect,
    pub popup: Rect,
    pub popup_start: usize,
    pub help_last: usize,
    pub labels: Vec<(Rect, usize)>,
    pub confirm: Rect,
    pub graph_start: usize,
    pub graph_width: usize,
    pub remote_x: u16,
}

pub struct App {
    pub repo: Repository,
    pub repos: Vec<Repository>,
    pub repo_picker: Option<RepoPicker>,
    pub history: History,
    pub graph: Graph,
    pub filter: Filter,
    pub mode: Mode,
    back_stack: Vec<Mode>,
    pub selected: usize,
    pub first: usize,
    pub query: String,
    pub notice: String,
    pub view: View,

    pub quit: bool,
}

impl App {
    pub fn new(repo: Repository, limit: usize) -> io::Result<Self> {
        let filter = Filter {
            show_remotes: true,
            branch: None,
            limit,
        };
        Self::load(repo, filter)
    }

    fn load(repo: Repository, filter: Filter) -> io::Result<Self> {
        let history = repo.history(&filter)?;
        Ok(Self {
            graph: Graph::build(&history.commits, history.head.as_deref()),
            history,
            repo,
            repos: Vec::new(),
            repo_picker: None,
            filter,

            mode: Mode::Browse,
            back_stack: Vec::new(),
            selected: 0,
            first: 0,
            query: String::new(),
            notice: String::new(),
            view: View::default(),
            quit: false,
        })
    }

    // 暫時檢視可逐層取消。選取其他提交、重新載入或執行操作後，舊面板就不再適用。
    fn open_layer(&mut self, next: Mode) {
        let previous = std::mem::replace(&mut self.mode, next);
        if !matches!(previous, Mode::Browse) {
            self.back_stack.push(previous);
        }
    }

    fn back(&mut self) {
        self.mode = self.back_stack.pop().unwrap_or(Mode::Browse);
    }

    fn reset_view(&mut self) {
        self.back_stack.clear();
        self.mode = Mode::Browse;
    }

    pub fn current(&self) -> Option<&Commit> {
        self.history.commits.get(self.selected)
    }

    fn reload(&mut self, filter: Filter) -> io::Result<()> {
        let history = self.repo.history(&filter)?;
        let old = self.current();
        self.selected = if self.filter.branch != filter.branch {
            0
        } else {
            history
                .commits
                .iter()
                .position(|c| old.is_some_and(|o| o.id == c.id))
                .unwrap_or(0)
        };
        self.graph = Graph::build(&history.commits, history.head.as_deref());
        self.history = history;
        self.filter = filter;
        self.reset_view();
        self.notice = "已更新".into();
        Ok(())
    }

    fn choose(&mut self, index: usize) {
        self.selected = index.min(self.history.commits.len().saturating_sub(1));
    }

    fn search(&mut self, reverse: bool, include_current: bool) {
        if self.query.is_empty() {
            return;
        }
        let q = self.query.to_lowercase();
        let n = self.history.commits.len();
        for step in 0..n {
            let delta = step + usize::from(!include_current);
            let next = (self.selected + if reverse { n - delta } else { delta }) % n;
            if self.history.commits[next].matches(&q) {
                self.selected = next;
                return;
            }
        }
        self.notice = "已載入的歷史中找不到符合項目".into();
    }

    fn search_key(&mut self, key: K) {
        let Mode::Search {
            selected,
            first,
            query,
        } = &mut self.mode
        else {
            return;
        };
        match key {
            K::Char(c) if !c.is_control() && self.query.len() < 256 => self.query.push(c),
            K::Backspace => {
                if let Some((idx, _)) = self.query.grapheme_indices(true).next_back() {
                    self.query.truncate(idx);
                }
            }
            K::Esc => {
                self.query = std::mem::take(query);
                self.selected = *selected;
                self.first = *first;
                self.back();
                return;
            }
            K::Enter => self.reset_view(),
            _ => {}
        }
        self.search(false, true);
    }

    fn branch(&mut self, index: usize) -> io::Result<()> {
        let branch = index
            .checked_sub(1)
            .and_then(|i| self.history.branches.get(i))
            .map(|b| b.label.clone());
        self.filter_branch(branch)
    }

    fn filter_branch(&mut self, branch: Option<Label>) -> io::Result<()> {
        self.reload(Filter {
            branch,
            ..self.filter.clone()
        })
    }

    fn branch_key(&mut self, key: K, cursor: usize) -> io::Result<()> {
        let page = usize::from(self.view.popup.height);
        if let Some(i) = navigate(key, cursor, page, self.history.branches.len()) {
            self.mode = Mode::Branches(i);
            return Ok(());
        }
        match key {
            K::Enter => self.branch(cursor)?,
            K::Char('m') => self.branch_menu(cursor, None),
            K::Esc | K::Char('q' | 'b') => self.back(),
            _ => {}
        }
        Ok(())
    }

    fn browse(&mut self, key: K) -> io::Result<()> {
        let page = self.view.count.max(1);
        if let Some(index) = navigate(
            key,
            self.selected,
            page,
            self.history.commits.len().saturating_sub(1),
        ) {
            self.choose(index);
            return Ok(());
        }
        match key {
            K::Char('q') | K::Esc => self.quit = true,
            K::Char('r') => self.reload(self.filter.clone())?,
            K::Char('l') if self.history.has_more && self.filter.limit >= crate::MAX_LIMIT => {
                self.notice = "已達載入上限，請用 b 縮小分支範圍".into();
            }
            K::Char('l') if self.history.has_more => {
                self.reload(Filter {
                    limit: self.filter.limit.saturating_mul(2).min(crate::MAX_LIMIT),
                    ..self.filter.clone()
                })?;
            }
            K::Char('b') => {
                let i = self
                    .history
                    .branches
                    .iter()
                    .position(|b| Some(&b.label) == self.filter.branch.as_ref());
                self.open_layer(Mode::Branches(i.map_or(0, |n| n + 1)));
            }
            K::Char('a') => self.branch(0)?,
            K::Char('m') => self.commit_menu(None),
            K::Char('R') => {
                self.reload(Filter {
                    show_remotes: !self.filter.show_remotes,
                    branch: None,
                    ..self.filter.clone()
                })?;
            }
            K::Char('/') => {
                let query = std::mem::take(&mut self.query);
                self.open_layer(Mode::Search {
                    selected: self.selected,
                    first: self.first,
                    query,
                });
            }
            K::Char('n') | K::Char('N') => self.search(key == K::Char('N'), false),
            K::Char('?') => self.open_layer(Mode::Help(0)),
            K::Enter | K::Right => self.expand()?,
            K::Char('d') => self.open_details()?,
            _ => {}
        }
        Ok(())
    }

    pub fn key(&mut self, key: KeyEvent) -> io::Result<()> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == K::Char('c') {
            self.quit = true;
            return Ok(());
        }
        if matches!(self.mode, Mode::Syncing(_)) {
            return Ok(());
        }
        self.notice.clear();
        if self.repo_picker.is_some() {
            return self.repo_key(key.code);
        }
        if key.code == K::Char('p') && self.can_pick_repo() {
            self.open_repo_picker();
            return Ok(());
        }
        match &mut self.mode {
            Mode::Browse => self.browse(key.code)?,
            Mode::Help(first) => {
                let page = usize::from(self.view.popup.height);
                if let Some(i) = navigate(key.code, *first, page, self.view.help_last) {
                    *first = i;
                } else {
                    self.back();
                }
            }
            Mode::Menu(_) => self.menu_key(key.code)?,
            Mode::Syncing(_) => {}
            Mode::ConfirmMerge(_) | Mode::ConfirmPush(_) => match key.code {
                K::Char('y') if key.modifiers.is_empty() => self.confirm_action(),
                K::Esc | K::Char('n' | 'q') => self.mode = Mode::Browse,
                _ => {}
            },
            Mode::Branches(cursor) => {
                let cursor = *cursor;
                self.branch_key(key.code, cursor)?;
            }
            Mode::Search { .. } => self.search_key(key.code),
            Mode::Expanded(_) | Mode::Detail(_) if matches!(key.code, K::Char('l' | 'r')) => {
                self.browse(key.code)?;
            }
            Mode::Expanded(_) => self.expanded_key(key.code)?,
            Mode::Detail(patch) => {
                if matches!(key.code, K::Esc | K::Char('q') | K::Enter) {
                    self.back();
                } else {
                    patch.scroll(key.code, self.view.diff);
                }
            }
        }
        Ok(())
    }
}

fn navigate(code: K, at: usize, page: usize, end: usize) -> Option<usize> {
    Some(match code {
        K::Up | K::Char('k') => at.saturating_sub(1),
        K::Down | K::Char('j') => (at + 1).min(end),
        K::PageUp => at.saturating_sub(page),
        K::PageDown => (at + page).min(end),
        K::Home | K::Char('g') => 0,
        K::End | K::Char('G') => end,
        _ => return None,
    })
}
