use super::{App, Mode};
use crate::git::Direction;
use std::io;

impl App {
    pub(super) fn start_transfer(&mut self, direction: Direction) {
        match self.repo.start_transfer(&self.history, direction) {
            Ok(transfer) => {
                let target = &transfer.target;
                self.notice = match direction {
                    Direction::Pull => format!("正在從 {target} 拉取…"),
                    Direction::Push => format!("正在推送到 {target}…"),
                };
                self.mode = Mode::Syncing(transfer);
            }
            Err(e) => self.finish_transfer(direction, Err(e)),
        }
    }

    pub fn poll_transfer(&mut self) {
        let Mode::Syncing(transfer) = &mut self.mode else {
            return;
        };
        let Some(mut result) = transfer.poll() else {
            return;
        };
        let direction = transfer.direction;
        if result.is_ok() && direction == Direction::Pull {
            result = self.repo.fast_forward(&self.history);
        }
        self.finish_transfer(direction, result);
    }

    fn finish_transfer(&mut self, direction: Direction, result: io::Result<()>) {
        let target = self
            .history
            .remote_upstream
            .as_ref()
            .map(|up| up.name())
            .unwrap_or_default();
        self.mode = Mode::Browse;
        let previous = self.history.head.clone();
        // 即使快轉被拒絕，fetch 仍可能已移動遠端追蹤分支。
        let refreshed = self.reload(self.filter.clone()).or_else(|_| self.branch(0));
        if refreshed.is_err() {
            self.notice = match result {
                Ok(()) => "傳輸完成，請按 r 重新讀取".into(),
                Err(e) => format!("{e}，請按 r 重新讀取"),
            };
            return;
        }
        self.notice = match result {
            Err(e) => e.to_string(),
            Ok(()) if direction == Direction::Push => format!("Push 完成 · {target}"),
            Ok(()) if previous == self.history.head => "Pull 完成，沒有新提交".into(),
            Ok(()) if self.select_head().is_err() => "Pull 完成，請按 r 重新讀取".into(),
            Ok(()) => format!("Pull 完成，已快轉 {}", self.history.branch),
        };
    }
}
