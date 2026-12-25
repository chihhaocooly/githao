mod switch;
mod sync;

use super::*;
use crate::app::Action;

fn click(app: &mut App, button: MouseButton, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(button),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
    .unwrap();
}

fn right_click_branch(app: &mut App, name: &str) {
    key(app, K::Char('b'));
    assert!(matches!(app.mode, Mode::Branches(_)));
    screen(app, 96, 29);
    let index = app
        .history
        .branches
        .iter()
        .position(|b| b.label.name == name)
        .unwrap()
        + 1;
    let rect = app.view.popup;
    click(app, MouseButton::Right, rect.x + 8, rect.y + index as u16);
}

fn click_action(app: &mut App, matches: impl Fn(&Action) -> bool) {
    screen(app, 96, 29);
    let Mode::Menu(menu) = &app.mode else {
        panic!()
    };
    let index = menu.items.iter().position(matches).unwrap();
    let rect = app.view.popup;
    click(app, MouseButton::Left, rect.x + 3, rect.y + index as u16);
}

fn choose_merge(app: &mut App) {
    click_action(app, |item| matches!(item, Action::Merge(_)));
    assert!(screen(app, 96, 29).contains("確認合併"));
}

// 隔離測試專案的身分、簽章及 hooks，避免存取使用者的憑證。
fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    raw_git(dir, &["init", "-q", "--template=", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
        ("merge.ff", "true"),
    ] {
        raw_git(dir, &["config", key, value]);
    }
    add_file(dir, "base", "initial");
    raw_git(dir, &["switch", "-qc", "topic"]);
    add_file(dir, "new", "change");
    raw_git(dir, &["switch", "-q", "main"]);
    tmp
}

fn add_file(dir: &Path, path: &str, content: &str) {
    fs::write(dir.join(path), content).unwrap();
    raw_git(dir, &["add", "--", path]);
    raw_git(dir, &["commit", "-qm", content]);
}

#[test]
fn mouse_merge_requires_confirmation_and_fast_forwards_current_branch() {
    let tmp = project();
    let dir = tmp.path();
    raw_git(dir, &["tag", "topic", "main"]);
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    let old = app.history.head.clone();
    screen(&mut app, 96, 29);
    let y = app.view.top;
    click(&mut app, MouseButton::Right, 1, y + 1);
    assert!(screen(&mut app, 96, 29).contains("合併 topic → main"));
    choose_merge(&mut app);
    key(&mut app, K::Enter);
    assert!(matches!(app.mode, Mode::ConfirmMerge(_)));
    key(&mut app, K::Esc);
    assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]).trim(), old.unwrap());
    assert!(!dir.join("new").exists());

    screen(&mut app, 96, 29);
    click(&mut app, MouseButton::Right, 9, y);
    choose_merge(&mut app);
    let button = app.view.confirm;
    click(&mut app, MouseButton::Left, button.x + 1, button.y);
    assert_eq!(app.notice, "已合併到 main");
    assert_eq!(app.history.branch, "main");
    assert_eq!(
        app.current().unwrap().id,
        raw_git(dir, &["rev-parse", "refs/heads/topic"]).trim()
    );
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "change");
    assert_eq!(raw_git(dir, &["status", "-sb"]), "## main\n");
}

#[test]
fn branch_picker_merges_into_checked_out_branch_even_when_filtered() {
    let tmp = project();
    let dir = tmp.path();
    raw_git(dir, &["switch", "-qc", "release"]);
    add_file(dir, "other", "another");
    let mut app = App::new(Repository::open(dir).unwrap(), 1).unwrap();
    right_click_branch(&mut app, "topic");
    assert!(screen(&mut app, 72, 16).contains("合併 topic → release"));
    key(&mut app, K::Enter);
    assert_eq!(app.filter.branch.as_ref().unwrap().name, "topic");
    assert_eq!(app.history.branch, "release");
    assert!(
        !screen(&mut app, 72, 16)
            .lines()
            .nth(3)
            .unwrap()
            .contains('○')
    );
    key(&mut app, K::Char('m'));
    key(&mut app, K::Down);
    key(&mut app, K::Down);
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 32, 10).contains("確認合併"));
    key(&mut app, K::Char('y'));
    assert_eq!(app.notice, "已合併到 release");
    assert!(app.filter.branch.is_none());
    assert_eq!(app.current().unwrap().parents.len(), 2);
    assert_eq!(
        raw_git(dir, &["rev-parse", "HEAD^2"]),
        raw_git(dir, &["rev-parse", "topic"])
    );
    assert_eq!(
        raw_git(dir, &["rev-parse", "HEAD^1^"]),
        raw_git(dir, &["rev-parse", "main"])
    );
}

#[test]
fn label_hit_testing_and_scrolled_menus_keep_sources_separate() {
    let tmp = project();
    let dir = tmp.path();
    raw_git(dir, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    raw_git(
        dir,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/topic",
        ],
    );
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    screen(&mut app, 140, 29);
    let top = app.view.top;
    let remote = app
        .view
        .labels
        .iter()
        .find(|(rect, index)| {
            rect.y == top && app.history.commits[0].labels[*index].name == "origin/topic"
        })
        .unwrap()
        .0;
    click(&mut app, MouseButton::Right, remote.x, top);
    let text = screen(&mut app, 140, 29);
    assert!(text.contains("合併 遠端 origin/topic → main"));
    assert!(!text.contains("合併 topic → main"));
    assert!(!text.contains("合併 遠端 origin/HEAD"));
    let rect = app.view.popup;
    click(&mut app, MouseButton::Left, 0, rect.y);
    assert!(matches!(app.mode, Mode::Browse));

    for i in 0..8 {
        raw_git(dir, &["branch", &format!("also-{i}"), "topic"]);
    }
    key(&mut app, K::Char('r'));
    key(&mut app, K::Char('m'));
    key(&mut app, K::End);
    screen(&mut app, 32, 10);
    assert!(app.view.popup_start > 0);
    let rect = app.view.popup;
    let start = app.view.popup_start;
    let row = rect.bottom() - 2;
    app.mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: rect.x,
        row,
        modifiers: KeyModifiers::NONE,
    })
    .unwrap();
    screen(&mut app, 32, 10);
    assert_eq!(app.view.popup_start, start);
    click(&mut app, MouseButton::Left, rect.x, row);
    let Mode::ConfirmMerge(source) = &app.mode else {
        panic!()
    };
    assert_eq!(source.label.name, "origin/topic");
    screen(&mut app, 32, 10);
    key(&mut app, K::Char('y'));
    assert_eq!(app.notice, "已合併到 main");
}

#[test]
fn long_names_require_a_visible_confirmation_and_outside_clicks_cancel() {
    let tmp = project();
    let dir = tmp.path();
    let name = format!("feature/{}", "登入".repeat(12));
    raw_git(dir, &["branch", &name, "topic"]);
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, &name);
    choose_merge(&mut app);
    assert!(screen(&mut app, 32, 10).contains("請放大視窗"));
    key(&mut app, K::Char('y'));
    assert!(matches!(app.mode, Mode::ConfirmMerge(_)));
    assert!(screen(&mut app, 96, 29).contains(&name));
    let button = app.view.confirm;
    click(&mut app, MouseButton::Left, button.x - 1, button.y);
    assert!(matches!(app.mode, Mode::Browse));
    assert!(!dir.join("new").exists());
}

#[test]
fn merge_protects_untracked_files_that_would_be_overwritten() {
    let tmp = project();
    let dir = tmp.path();
    fs::write(dir.join("new"), "local").unwrap();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    let old = app.history.head.clone();
    right_click_branch(&mut app, "topic");
    choose_merge(&mut app);
    key(&mut app, K::Char('y'));
    assert!(app.notice.contains("合併失敗"));
    assert_eq!(app.history.head, old);
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "local");
}

#[test]
fn cannot_merge_self_tag_worktree_or_into_detached_head() {
    let tmp = project();
    let dir = tmp.path();
    raw_git(dir, &["tag", "v1"]);
    fs::write(dir.join("untracked"), "").unwrap();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    for row in [0, 2] {
        app.selected = row;
        key(&mut app, K::Char('m'));
        let Mode::Menu(menu) = &app.mode else {
            panic!()
        };
        assert!(
            !menu
                .items
                .iter()
                .any(|item| matches!(item, Action::Merge(_)))
        );
        key(&mut app, K::Esc);
    }
    raw_git(dir, &["switch", "--detach", "main"]);
    key(&mut app, K::Char('r'));
    right_click_branch(&mut app, "topic");
    assert!(!screen(&mut app, 72, 16).contains("合併 topic"));
    assert_eq!(app.history.branch, "(detached)");
    assert!(
        screen(&mut app, 72, 16)
            .lines()
            .nth(7)
            .unwrap()
            .contains('○')
    );
    key(&mut app, K::Esc);
    assert!(matches!(app.mode, Mode::Branches(_)));
    key(&mut app, K::Esc);
    raw_git(dir, &["update-ref", "refs/remotes/origin/main", "main"]);
    raw_git(dir, &["symbolic-ref", "HEAD", "refs/remotes/origin/main"]);
    key(&mut app, K::Char('r'));
    right_click_branch(&mut app, "topic");
    assert!(!screen(&mut app, 72, 16).contains("合併 topic"));
}

#[test]
fn confirm_rechecks_ref_names_tips_worktree_and_in_progress_operations() {
    let tmp = project();
    let dir = tmp.path();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    let before = raw_git(dir, &["rev-parse", "main"]);
    for args in [
        &["switch", "-qc", "same-commit"][..],
        &["branch", "-f", "topic", "main"],
    ] {
        right_click_branch(&mut app, "topic");
        choose_merge(&mut app);
        raw_git(dir, args);
        key(&mut app, K::Char('y'));
        assert!(app.notice.contains("分支已變動"));
        assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]), before);
        assert!(!dir.join("new").exists());
    }
    raw_git(dir, &["branch", "-f", "topic", "topic@{1}"]);
    key(&mut app, K::Char('r'));
    right_click_branch(&mut app, "topic");
    choose_merge(&mut app);
    fs::write(dir.join("base"), "本機變更").unwrap();
    key(&mut app, K::Char('y'));
    assert!(app.notice.contains("git stash"));
    assert_eq!(fs::read_to_string(dir.join("base")).unwrap(), "本機變更");
    assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]), before);
    raw_git(dir, &["restore", "base"]);
    right_click_branch(&mut app, "topic");
    choose_merge(&mut app);
    fs::write(dir.join(".git/MERGE_HEAD"), &before).unwrap();
    key(&mut app, K::Char('y'));
    assert!(app.notice.contains("進行中"));
    assert!(!dir.join("new").exists());
}

#[test]
fn conflict_refreshes_the_worktree_and_preserves_both_versions() {
    let tmp = project();
    let dir = tmp.path();
    add_file(dir, "new", "local");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    let old = app.history.head.clone();
    right_click_branch(&mut app, "topic");
    choose_merge(&mut app);
    key(&mut app, K::Char('y'));
    assert!(app.notice.contains("git status"));
    assert_eq!(app.history.head, old);
    assert!(app.current().unwrap().is_worktree());
    assert_eq!(app.history.changes.len(), 1);
    assert_eq!(app.history.changes[0].summary(), "AA  new");
    assert_eq!(raw_git(dir, &["show", ":2:new"]), "local");
    assert_eq!(raw_git(dir, &["show", ":3:new"]), "change");
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 90, 24).contains("衝突 new"));
    raw_git(dir, &["checkout", "--ours", "--", "new"]);
    key(&mut app, K::Char('r'));
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 90, 24).contains("衝突 new"));
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 90, 24).contains("尚未解決"));
    assert_eq!(raw_git(dir, &["status", "--porcelain"]), "AA new\n");
}
