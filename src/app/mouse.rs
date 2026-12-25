use super::{App, K, KeyEvent, Mode, View};
use crossterm::event::{MouseButton as Button, MouseEvent, MouseEventKind as Mouse};
use ratatui::layout::Position;
use std::io;

impl View {
    fn popup_index(&self, pos: Position) -> Option<usize> {
        self.popup
            .contains(pos)
            .then(|| self.popup_start + usize::from(pos.y - self.popup.y))
    }
}

impl App {
    pub fn mouse(&mut self, event: MouseEvent) -> io::Result<()> {
        let pos = Position::new(event.column, event.row);
        match event.kind {
            Mouse::ScrollUp | Mouse::ScrollDown => {
                let key = if event.kind == Mouse::ScrollUp {
                    K::Up
                } else {
                    K::Down
                };
                if self.repo_picker.is_none()
                    && matches!(self.mode, Mode::Expanded(_))
                    && !self.view.diff.contains(pos)
                {
                    if self.view.expansion.contains(pos) {
                        return self.move_file(key);
                    }
                    self.mode = Mode::Browse;
                }
                self.key(KeyEvent::from(key))?;
            }
            Mouse::Moved => {
                if let Some(index) = self.view.popup_index(pos) {
                    if let Some(picker) = &mut self.repo_picker {
                        picker.cursor = index;
                    } else if let Mode::Menu(menu) = &mut self.mode {
                        menu.cursor = index;
                    }
                }
            }
            Mouse::Down(button @ (Button::Left | Button::Right)) => self.click(button, pos)?,
            _ => {}
        }
        Ok(())
    }

    fn click(&mut self, button: Button, pos: Position) -> io::Result<()> {
        let is_left = button == Button::Left;
        if self.repo_picker.is_some() {
            if is_left && let Some(index) = self.view.popup_index(pos) {
                return self.select_repo(index);
            }
            self.repo_picker = None;
            return Ok(());
        }
        if is_left && self.view.repo_button.contains(pos) && self.can_pick_repo() {
            self.open_repo_picker();
            return Ok(());
        }
        match self.mode {
            Mode::Menu(_) => match self.view.popup_index(pos) {
                Some(i) if is_left => self.menu_action(i)?,
                _ => self.back(),
            },
            Mode::ConfirmMerge(_) | Mode::ConfirmPush(_) => {
                if is_left && self.view.confirm.contains(pos) {
                    self.confirm_action();
                } else {
                    self.mode = Mode::Browse;
                }
            }
            Mode::Branches(_) => match self.view.popup_index(pos) {
                Some(i) if is_left => self.branch(i)?,
                Some(i) => self.branch_menu(i, Some(pos)),
                None => self.back(),
            },
            Mode::Browse | Mode::Expanded(_) if is_left && pos.y == 1 => {
                self.browse(K::Char(if pos.x >= self.view.remote_x {
                    'R'
                } else {
                    'b'
                }))?;
            }
            Mode::Expanded(_) | Mode::Detail(_) if self.view.diff.contains(pos) => {
                if is_left && close_hit(self.view.diff, pos) {
                    self.key(KeyEvent::from(K::Esc))?;
                }
            }
            Mode::Expanded(ref panel) if self.view.expansion.contains(pos) => {
                if is_left && self.view.files.contains(pos) {
                    let index = panel.first + usize::from(pos.y - self.view.files.y);
                    self.open_file(index)?;
                } else if is_left && close_hit(self.view.expansion, pos) {
                    self.mode = Mode::Browse;
                }
            }
            Mode::Browse | Mode::Expanded(_) | Mode::Detail(_) => {
                self.click_commit(pos, is_left)?
            }
            Mode::Help(_) => self.back(),
            Mode::Search { .. } | Mode::Syncing(_) => {}
        }
        Ok(())
    }

    fn click_commit(&mut self, pos: Position, is_left: bool) -> io::Result<()> {
        let Some(offset) = pos.y.checked_sub(self.view.top) else {
            return Ok(());
        };
        // 展開區會把後面的提交往下推，點選與右鍵選單都要扣掉這段高度。
        let extra = if pos.y >= self.view.expansion.bottom() {
            self.view.expansion.height
        } else {
            0
        };
        let row = usize::from(offset.saturating_sub(extra) / 2);
        let index = self.view.first_commit + row;
        if row >= self.view.count || index >= self.history.commits.len() {
            return Ok(());
        }
        let collapse = self.selected == index && matches!(self.mode, Mode::Expanded(_));
        self.notice.clear();
        self.selected = index;
        self.reset_view();
        if !is_left {
            self.commit_menu(Some(pos));
        } else if !collapse {
            self.expand()?;
        }
        Ok(())
    }
}

fn close_hit(area: ratatui::layout::Rect, pos: Position) -> bool {
    pos.y == area.y && pos.x >= area.right().saturating_sub(3)
}
