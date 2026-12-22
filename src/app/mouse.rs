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
            Mouse::ScrollUp => self.key(KeyEvent::from(K::Up))?,
            Mouse::ScrollDown => self.key(KeyEvent::from(K::Down))?,
            Mouse::Moved => {
                if let Mode::Menu(menu) = &mut self.mode
                    && let Some(index) = self.view.popup_index(pos)
                {
                    menu.cursor = index;
                }
            }
            Mouse::Down(button @ (Button::Left | Button::Right)) => self.click(button, pos)?,
            _ => {}
        }
        Ok(())
    }

    fn click(&mut self, button: Button, pos: Position) -> io::Result<()> {
        let is_left = button == Button::Left;
        match self.mode {
            Mode::Menu(_) => match self.view.popup_index(pos) {
                Some(i) if is_left => self.menu_action(i)?,
                _ => self.mode = Mode::Browse,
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
                None => self.mode = Mode::Browse,
            },
            Mode::Browse if is_left && pos.y == 1 => {
                self.browse(K::Char(if pos.x >= self.view.remote_x {
                    'R'
                } else {
                    'b'
                }))?;
            }
            Mode::Browse | Mode::Detail { .. } => self.click_commit(pos, is_left)?,
            Mode::Help => self.mode = Mode::Browse,
            Mode::Search | Mode::Syncing(_) => {}
        }
        Ok(())
    }

    fn click_commit(&mut self, pos: Position, is_left: bool) -> io::Result<()> {
        let Some(offset) = pos.y.checked_sub(self.view.top) else {
            return Ok(());
        };
        let row = usize::from(offset / 2);
        let index = self.first + row;
        if row >= self.view.count || index >= self.history.commits.len() {
            return Ok(());
        }
        let open = self.selected == index || matches!(self.mode, Mode::Detail { .. });
        self.selected = index;
        if !is_left {
            self.commit_menu(Some(pos));
        } else if open {
            self.open_details()?;
        }
        Ok(())
    }
}
