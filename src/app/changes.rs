use super::{App, K, Mode, navigate};
use crate::git::Change;
use ratatui::layout::Rect;
use std::io;

#[derive(Default)]
pub struct Expansion {
    pub files: Vec<Change>,
    pub cursor: usize,
    pub first: usize,
    pub patch: Option<Patch>,
}

#[derive(Default)]
pub struct Patch {
    pub lines: Vec<String>,
    pub scroll: usize,
    pub offset: u16,
}

impl Patch {
    pub(super) fn scroll(&mut self, key: K, area: Rect) {
        const STEP: u16 = 8;
        let page = usize::from(area.height.saturating_sub(1).max(1));
        if let Some(i) = navigate(
            key,
            self.scroll,
            page,
            self.lines.len().saturating_sub(page),
        ) {
            self.scroll = i;
        } else {
            match key {
                K::Left => self.offset = self.offset.saturating_sub(STEP),
                K::Right => self.offset = self.offset.saturating_add(STEP),
                _ => {}
            }
        }
    }
}

impl App {
    pub(super) fn expand(&mut self) -> io::Result<()> {
        if let Some(commit) = self.current() {
            self.mode = Mode::Expanded(Expansion {
                files: self.repo.changed_files(&self.history, commit)?,
                ..Default::default()
            });
        }
        Ok(())
    }

    pub(super) fn open_details(&mut self) -> io::Result<()> {
        if let Some(commit) = self.current() {
            self.mode = Mode::Detail(Patch {
                lines: self.repo.details(&self.history, commit)?,
                ..Default::default()
            });
        }
        Ok(())
    }

    pub(super) fn open_file(&mut self, index: usize) -> io::Result<()> {
        let Mode::Expanded(panel) = &mut self.mode else {
            return Ok(());
        };
        let Some(file) = panel.files.get(index) else {
            return Ok(());
        };
        self.notice.clear();
        let lines = self
            .repo
            .file_diff(&self.history.commits[self.selected], file)?;
        panel.cursor = index;
        panel.patch = Some(Patch {
            lines,
            ..Default::default()
        });
        Ok(())
    }

    pub(super) fn move_file(&mut self, key: K) -> io::Result<()> {
        let Mode::Expanded(panel) = &mut self.mode else {
            return Ok(());
        };
        let count = usize::from(self.view.files.height.max(1));
        if let Some(index) = navigate(
            key,
            panel.cursor,
            count,
            panel.files.len().saturating_sub(1),
        ) && index != panel.cursor
        {
            if panel.patch.is_some() {
                return self.open_file(index);
            }
            panel.cursor = index;
        }
        Ok(())
    }

    pub(super) fn expanded_key(&mut self, key: K) -> io::Result<()> {
        let Mode::Expanded(panel) = &mut self.mode else {
            return Ok(());
        };
        match key {
            K::Esc | K::Char('q') | K::Enter if panel.patch.is_some() => panel.patch = None,
            K::Esc | K::Char('q') | K::Left if panel.patch.is_none() => self.mode = Mode::Browse,
            K::Char('d' | 'm' | 'r' | 'b' | 'a' | 'R' | '/' | '?') => self.browse(key)?,
            _ if let Some(patch) = &mut panel.patch => patch.scroll(key, self.view.diff),
            K::Enter | K::Right => {
                let index = panel.cursor;
                self.open_file(index)?;
            }
            _ => self.move_file(key)?,
        }
        Ok(())
    }
}
