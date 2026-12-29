mod changes;
mod menu;
mod repositories;

use super::*;
use crate::{
    app::Mode,
    git::{Commit, Kind},
    graph::{Glyph, Graph},
};
use crossterm::event::{
    KeyCode as K, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use std::{fs, path::Path, process::Command};

fn commit(id: &str, parents: &[&str]) -> Commit {
    Commit {
        id: id.into(),
        parents: parents.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    }
}
fn line(row: &[Glyph]) -> String {
    row.iter()
        .map(|g| g.mark)
        .collect::<String>()
        .trim_end()
        .into()
}

#[test]
fn main_stays_left_when_a_feature_folds_into_its_parent() {
    let g = Graph::build(
        &[
            commit("m", &["a", "b"]),
            commit("b", &["r"]),
            commit("a", &["r"]),
            commit("r", &[]),
        ],
        None,
    );
    assert_eq!(line(&g.rows[0].link), "├─╮");
    assert_eq!(line(&g.rows[1].node), "│ ●");
    assert_eq!(line(&g.rows[2].link), "├─╯");
    assert_eq!(line(&g.rows[3].node), "●");
    assert_eq!(g.rows[0].node[0].lane, g.rows[3].node[0].lane);
    assert_ne!(g.rows[0].node[0].lane, g.rows[1].node[2].lane);
}

#[test]
fn octopus_and_existing_parent_lanes() {
    let g = Graph::build(
        &[
            commit("m", &["a", "b", "c"]),
            commit("c", &["a"]),
            commit("b", &["a"]),
            commit("a", &[]),
        ],
        None,
    );
    assert_eq!(line(&g.rows[0].link), "├─┬─╮");
    assert_eq!(line(&g.rows[1].link), "├─┼─╯");
    assert_eq!(line(&g.rows[2].link), "├─╯");
    assert_eq!(line(&g.rows[3].link), "");
}

#[test]
fn terminal_escape_sequences_are_neutralized() {
    assert_eq!(git::clean("a\x1b[2J\u{202e}b\tc"), "a [2J b c");
}

#[test]
fn hollow_circle_marks_head_even_on_a_side_lane() {
    let commits = [
        commit("other", &["base"]),
        commit("head", &["base"]),
        commit("base", &[]),
    ];
    let graph = Graph::build(&commits, Some("head"));
    assert_eq!(line(&graph.rows[0].node), "●");
    assert_eq!(line(&graph.rows[1].node), "│ ○");
    assert_eq!(line(&graph.rows[2].node), "●");
    let filtered = Graph::build(&commits[..1], Some("head"));
    assert_eq!(line(&filtered.rows[0].node), "●");
}

fn key(app: &mut App, code: K) {
    app.key(KeyEvent::from(code)).unwrap();
}

fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
    .unwrap();
}

fn click(app: &mut App, column: u16, row: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), column, row);
}

fn screen(app: &mut App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| ui::draw(f, app)).unwrap();
    let buf = term.backend().buffer();
    let mut result = String::new();
    for y in 0..h {
        let mut skip = false;
        for x in 0..w {
            let text = buf[(x, y)].symbol();
            if skip {
                skip = false;
                continue;
            }
            skip = unicode_width::UnicodeWidthStr::width(text) > 1;
            result.push_str(text);
        }
        result.push('\n');
    }
    result
}

fn raw_git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn empty_repo_and_untracked_filename() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path();
    raw_git(path, &["init", "-q", "--template=", "-b", "main"]);
    let mut app = App::new(Repository::open(path).unwrap(), 50).unwrap();
    assert!(screen(&mut app, 56, 16).contains("還沒有提交"));
    key(&mut app, K::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    fs::write(path.join("空 白.txt"), "test").unwrap();
    key(&mut app, K::Char('r'));
    assert_eq!(app.history.changes.len(), 1);
    assert_eq!(app.history.changes[0].summary(), "??  空 白.txt");
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 56, 16).contains("空 白.txt"));
}

#[test]
fn demo_real_git_actions_are_read_only() {
    let tmp = demo::create().unwrap();
    let dir = tmp.path();
    let before = raw_git(dir, &["status", "-sb"]);
    let mut app = App::new(Repository::demo(&tmp), 3).unwrap();
    assert_eq!(app.history.commits.len(), 4);
    assert!(app.history.has_more);
    assert!(app.current().unwrap().is_worktree());
    key(&mut app, K::Char('d'));
    let Mode::Detail(patch) = &app.mode else {
        panic!()
    };
    assert!(patch.lines.iter().any(|l| l == "+speed = 1.2"));
    key(&mut app, K::Esc);
    key(&mut app, K::Char('l'));
    key(&mut app, K::Char('l'));
    assert_eq!(app.history.commits.len(), 11);
    assert!(!app.history.has_more);
    for ch in "/雙語".chars() {
        key(&mut app, K::Char(ch));
    }
    key(&mut app, K::Enter);
    assert_eq!(app.current().unwrap().summary, "合併雙語字幕");
    key(&mut app, K::Char('n'));
    assert_eq!(app.current().unwrap().summary, "完成雙語字幕");
    key(&mut app, K::Char('N'));
    key(&mut app, K::Char('d'));
    let Mode::Detail(patch) = &app.mode else {
        panic!()
    };
    assert!(patch.lines.iter().any(|l| l == "+Hello"));
    key(&mut app, K::Esc);
    key(&mut app, K::Char('b'));
    key(&mut app, K::Down);
    key(&mut app, K::Enter);
    assert_eq!(app.current().unwrap().summary, "完成雙語字幕");
    assert_eq!(app.history.branch, "main");
    key(&mut app, K::Char('a'));
    key(&mut app, K::Char('R'));
    assert!(
        app.history
            .branches
            .iter()
            .all(|r| r.label.kind != Kind::Remote)
    );
    assert_eq!(raw_git(dir, &["status", "-sb"]), before);
}

#[test]
fn commit_time_keeps_author_timezone_and_minutes_at_all_widths() {
    let tmp = tempfile::tempdir().unwrap();
    raw_git(tmp.path(), &["init", "-q", "--template=", "-b", "main"]);
    raw_git(
        tmp.path(),
        &[
            "-c",
            "user.name=Demo",
            "-c",
            "user.email=demo@example.invalid",
            "commit",
            "--allow-empty",
            "--date=2025-01-02T07:05:49+0545",
            "-qm",
            "測試",
        ],
    );
    let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
    let expected = "2025-01-02 07:05";
    for w in 32..=96 {
        let view = screen(&mut app, w, 16);
        let mut row = view.lines().skip(3).take(2);
        assert!(row.any(|line| line.contains(expected)), "寬度 {w}\n{view}");
    }
    let commit = app.current().unwrap();
    assert!(commit.matches("2025-01-02") && commit.matches("07:05"));
    assert!(!commit.matches("07:05:49"));
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 72, 24).contains("時間  2025-01-02 07:05"));
    key(&mut app, K::Esc);
    key(&mut app, K::Char('d'));
    let Mode::Detail(patch) = &app.mode else {
        panic!("未開啟整筆變更詳情")
    };
    assert!(patch.lines.iter().any(|line| line.contains(expected)));
}

#[test]
fn narrow_wide_and_mouse_events() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 500).unwrap();
    let wide = screen(&mut app, 96, 29);
    assert!(wide.lines().next().unwrap().contains("○ main"));
    assert!(wide.lines().nth(3).unwrap().contains('◇'));
    assert!(wide.lines().nth(5).unwrap().contains('○'));
    assert!(wide.find("日期").unwrap() < wide.find("作者").unwrap());
    assert!(wide.contains("日期") && wide.contains("作者") && wide.contains("提交碼"));
    assert!(wide.contains("├─╮") && wide.contains("│ │ ●"));
    let narrow = screen(&mut app, 42, 16);
    assert!(narrow.contains("分支圖") && !narrow.contains("作者"));
    let click = |column, row| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    app.mouse(click(10, 5)).unwrap();
    assert_eq!(app.selected, 1);
    assert!(matches!(app.mode, Mode::Expanded(_)));
    assert!(screen(&mut app, 42, 16).contains("story.txt"));
    app.mouse(click(10, 5)).unwrap();
    assert!(matches!(app.mode, Mode::Browse));
    app.mouse(click(10, 5)).unwrap();
    for (w, h) in [(32, 10), (20, 10), (30, 3), (1, 1), (80, 23)] {
        screen(&mut app, w, h);
    }
    key(&mut app, K::Esc);
    app.mouse(click(3, 1)).unwrap();
    assert!(matches!(app.mode, Mode::Branches(_)));
    screen(&mut app, 32, 10);
    key(&mut app, K::Esc);
    key(&mut app, K::Char('G'));
    assert!(screen(&mut app, 55, 13).contains("建立聲音日記專案"));
}

#[test]
fn cancelling_search_restores_the_query_selection_and_viewport() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 50).unwrap();
    for ch in "/旁白".chars() {
        key(&mut app, K::Char(ch));
    }
    key(&mut app, K::Enter);
    let before = screen(&mut app, 80, 10);
    let selected = app.selected;
    for ch in "/建立".chars() {
        key(&mut app, K::Char(ch));
    }
    screen(&mut app, 80, 10);
    assert_ne!(app.selected, selected);
    key(&mut app, K::Esc);
    assert_eq!(app.query, "旁白");
    assert_eq!(screen(&mut app, 80, 10), before);
    key(&mut app, K::Char('n'));
    assert_ne!(app.selected, selected);
}

#[test]
fn closing_panels_restores_the_graph_and_more_commits_can_load_from_each_view() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 2).unwrap();
    key(&mut app, K::Down);
    let initial = screen(&mut app, 80, 10);
    for key_code in [K::Enter, K::Char('d')] {
        key(&mut app, key_code);
        screen(&mut app, 80, 10);
        key(&mut app, K::Esc);
        assert_eq!(screen(&mut app, 80, 10), initial);
    }
    for keys in [vec![K::Enter], vec![K::Enter, K::Enter], vec![K::Char('d')]] {
        let previous_limit = app.filter.limit;
        let selected = app.current().unwrap().id.clone();
        for code in keys {
            key(&mut app, code);
            screen(&mut app, 80, 10);
        }
        key(&mut app, K::Char('l'));
        assert_eq!(app.filter.limit, previous_limit * 2);
        assert_eq!(app.current().unwrap().id, selected);
    }
}

#[test]
fn shortcut_help_scrolls_at_minimum_size_and_only_lists_available_actions() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
    assert!(screen(&mut app, 110, 56).contains("Ctrl+L 重畫"));
    assert!(!screen(&mut app, 32, 10).contains("Ctrl+L"));
    key(&mut app, K::Char('?'));
    let help = screen(&mut app, 80, 24);
    assert!(!help.contains("切換專案"));
    assert!(help.contains("重畫並恢復滑鼠"));
    screen(&mut app, 32, 10);
    key(&mut app, K::End);
    assert!(screen(&mut app, 32, 10).contains("返回或離開"));
    key(&mut app, K::Home);
    assert!(screen(&mut app, 32, 10).contains("選取提交"));
    key(&mut app, K::Esc);
    assert!(matches!(app.mode, Mode::Browse));
}
