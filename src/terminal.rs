use crate::{
    app::{App, Mode},
    ui,
};
use crossterm::{
    event::{
        self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
        Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind,
    },
    execute,
};
use ratatui::{Terminal, backend::Backend};
use std::{io, time::Duration};

const TRANSFER_POLL_INTERVAL: Duration = Duration::from_millis(100);

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableFocusChange, DisableMouseCapture);
        ratatui::restore();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redraw {
    Skip,
    Diff,
    Full,
}

fn dispatch(app: &mut App, event: Event) -> Redraw {
    let action = match event {
        Event::FocusGained | Event::Resize(..) => return Redraw::Full,
        Event::Key(key) if key.kind == KeyEventKind::Release => return Redraw::Skip,
        Event::Key(key)
            if key.code == KeyCode::Char('l') && key.modifiers == KeyModifiers::CONTROL =>
        {
            return Redraw::Full;
        }
        Event::Key(key) => app.key(key),
        Event::Mouse(mouse)
            if matches!(mouse.kind, MouseEventKind::Up(_) | MouseEventKind::Drag(_)) =>
        {
            return Redraw::Skip;
        }
        Event::Mouse(mouse)
            if mouse.kind == MouseEventKind::Moved
                && app.repo_picker.is_none()
                && !matches!(app.mode, Mode::Menu(_)) =>
        {
            return Redraw::Skip;
        }
        Event::Mouse(mouse) => app.mouse(mouse),
        _ => return Redraw::Skip,
    };
    if let Err(error) = action {
        app.notice = error.to_string();
    }
    Redraw::Diff
}

fn draw<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    redraw: Redraw,
) -> Result<(), B::Error> {
    if redraw == Redraw::Full {
        // 畫面可能以相同尺寸重建。只重設前一幀，避免先清空可見畫面造成閃爍。
        // 實際尺寸改變時，draw 會自動調整大小。
        terminal.swap_buffers();
    }
    terminal.draw(|frame| ui::draw(frame, app))?;
    Ok(())
}

fn present<B: Backend<Error = io::Error> + io::Write>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    redraw: Redraw,
) -> io::Result<()> {
    if redraw == Redraw::Skip {
        return Ok(());
    }
    draw(terminal, app, redraw)?;
    if redraw == Redraw::Full {
        execute!(terminal.backend_mut(), EnableMouseCapture)?;
    }
    Ok(())
}

pub fn run(mut app: App) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let _screen = Screen;
    // 有些終端機啟用焦點通知時會立即回報焦點。在重繪時重送會產生事件迴圈。
    execute!(terminal.backend_mut(), EnableFocusChange)?;
    let mut redraw = Redraw::Full;
    while !app.quit {
        if matches!(app.mode, Mode::Syncing(_)) {
            app.poll_transfer();
            if !matches!(app.mode, Mode::Syncing(_)) && redraw == Redraw::Skip {
                redraw = Redraw::Diff;
            }
        }
        present(&mut terminal, &mut app, redraw)?;
        redraw = if matches!(app.mode, Mode::Syncing(_)) && !event::poll(TRANSFER_POLL_INTERVAL)? {
            Redraw::Skip
        } else {
            dispatch(&mut app, event::read()?)
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demo, git::Repository};
    use crossterm::event::{KeyEvent, MouseEvent};
    use ratatui::backend::TestBackend;

    // Windows 直接透過 WinAPI 設定滑鼠，無法在記憶體輸出中檢查 ANSI 控制碼。
    #[cfg(not(windows))]
    #[test]
    fn clicks_and_focus_reports_do_not_request_more_focus_reports() {
        use crossterm::event::MouseButton;
        use ratatui::{TerminalOptions, Viewport, backend::CrosstermBackend, layout::Rect};

        let tmp = demo::create().unwrap();
        let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
        let mut output = Vec::new();
        let viewport = Viewport::Fixed(Rect::new(0, 0, 110, 56));
        let mut terminal = Terminal::with_options(
            CrosstermBackend::new(&mut output),
            TerminalOptions { viewport },
        )
        .unwrap();
        let button = |kind| {
            Event::Mouse(MouseEvent {
                kind,
                column: 4,
                row: 3,
                modifiers: KeyModifiers::NONE,
            })
        };
        present(&mut terminal, &mut app, Redraw::Full).unwrap();
        for event in [
            button(MouseEventKind::Down(MouseButton::Left)),
            button(MouseEventKind::Up(MouseButton::Left)),
            Event::FocusGained,
            Event::FocusGained,
        ] {
            let redraw = dispatch(&mut app, event);
            present(&mut terminal, &mut app, redraw).unwrap();
        }
        drop(terminal);
        let stream = String::from_utf8(output).unwrap();
        assert!(matches!(app.mode, Mode::Expanded(_)));
        assert!(!stream.contains("\x1b[?1004h"));
        assert!(!stream.contains("\x1b[2J"));
        assert_eq!(stream.matches("\x1b[?1006h").count(), 3);
    }

    #[test]
    fn releasing_enter_does_not_open_the_first_file() {
        let tmp = demo::create().unwrap();
        let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
        let enter = |kind| {
            Event::Key(KeyEvent::new_with_kind(
                KeyCode::Enter,
                KeyModifiers::NONE,
                kind,
            ))
        };
        assert_eq!(dispatch(&mut app, enter(KeyEventKind::Press)), Redraw::Diff);
        assert_eq!(
            dispatch(&mut app, enter(KeyEventKind::Release)),
            Redraw::Skip
        );
        assert!(matches!(app.mode, Mode::Expanded(ref detail) if detail.patch.is_none()));
    }

    #[test]
    fn restoring_same_size_terminal_repaints_the_open_diff() {
        let tmp = demo::create().unwrap();
        let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(110, 56)).unwrap();
        for code in [
            KeyCode::Down,
            KeyCode::Enter,
            KeyCode::Enter,
            KeyCode::Right,
        ] {
            app.key(code.into()).unwrap();
        }
        draw(&mut terminal, &mut app, Redraw::Full).unwrap();
        let original = terminal.backend().buffer().clone();
        assert!(!app.view.diff.is_empty());
        for event in [
            Event::FocusGained,
            Event::Resize(110, 56),
            Event::Key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL)),
        ] {
            // 模擬面板換掉終端機畫面，但 Ratatui 的上一幀仍在。
            terminal.backend_mut().clear().unwrap();
            let redraw = dispatch(&mut app, event);
            draw(&mut terminal, &mut app, redraw).unwrap();
            assert_eq!(terminal.backend().buffer(), &original);
        }
    }

    #[test]
    fn redraw_shortcut_does_not_edit_the_search_query() {
        let tmp = demo::create().unwrap();
        let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
        for c in "/a".chars() {
            app.key(KeyCode::Char(c).into()).unwrap();
        }
        let ctrl_l = KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL);
        assert_eq!(dispatch(&mut app, Event::Key(ctrl_l)), Redraw::Full);
        assert!(matches!(app.mode, Mode::Search { .. }));
        assert_eq!(app.query, "a");
        dispatch(&mut app, Event::Key(KeyCode::Char('l').into()));
        assert_eq!(app.query, "al");
    }

    #[test]
    fn pointer_motion_only_redraws_interactive_menus() {
        let tmp = demo::create().unwrap();
        let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
        let moved = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(dispatch(&mut app, moved.clone()), Redraw::Skip);
        assert_eq!(dispatch(&mut app, Event::FocusLost), Redraw::Skip);
        app.key(KeyCode::Char('m').into()).unwrap();
        assert_eq!(dispatch(&mut app, moved), Redraw::Diff);
    }
}
