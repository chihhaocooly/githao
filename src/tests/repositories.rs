use super::*;

fn init(parent: &Path, name: &str, branch: &str) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir_all(&path).unwrap();
    raw_git(&path, &["init", "-q", "--template=", "-b", branch]);
    path
}

fn seed(dir: &Path, message: &str) {
    fs::write(dir.join("file.txt"), format!("{message}\n")).unwrap();
    raw_git(dir, &["add", "file.txt"]);
    raw_git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            message,
        ],
    );
}

#[test]
fn only_direct_worktrees_are_listed_and_direct_launch_stays_single() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init(root, "group/deep", "deep");
    fs::create_dir_all(root.join("fake/.git")).unwrap();
    assert!(App::open(root, 10).is_err());

    let dir = init(root, "zulu", "main");
    seed(&dir, "initial");
    raw_git(&dir, &["worktree", "add", "-q", "-b", "topic", "../alpha"]);
    assert!(root.join("alpha/.git").is_file());
    init(&dir, "nested", "nested");
    let mut app = App::open(root, 10).unwrap();
    assert_eq!(app.repo.name, "alpha");
    assert_eq!(app.history.branch, "topic");
    key(&mut app, K::Char('p'));
    let menu = screen(&mut app, 80, 20);
    assert_eq!(app.view.popup.height, 2);
    assert!(menu.contains("✓ alpha") && menu.contains("zulu"));

    fs::create_dir(dir.join("src")).unwrap();
    for path in [dir.clone(), dir.join("src")] {
        let mut single = App::open(&path, 10).unwrap();
        key(&mut single, K::Char('p'));
        assert_eq!(single.repo.name, "zulu");
        assert!(!screen(&mut single, 80, 20).contains('▾'));
        assert!(single.view.popup.is_empty());
    }
}

#[test]
fn switch_from_diff_replaces_history_and_leaves_both_worktrees_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let a = init(tmp.path(), "alpha", "main");
    let b = init(tmp.path(), "專案 B", "other");
    seed(&a, "first");
    seed(&b, "second");
    fs::write(a.join("file.txt"), "local edit\n").unwrap();
    raw_git(&a, &["remote", "add", "origin", "."]);
    raw_git(&a, &["update-ref", "refs/remotes/origin/main", "main"]);
    raw_git(&a, &["branch", "--set-upstream-to=origin/main"]);
    let before = raw_git(&a, &["status", "-sb"]);
    let mut app = App::open(tmp.path(), 1).unwrap();
    assert!(app.history.remote_upstream.is_some());
    key(&mut app, K::Char('b'));
    key(&mut app, K::Down);
    key(&mut app, K::Enter);
    assert!(app.filter.branch.is_some());
    app.query = "first".into();
    key(&mut app, K::Enter);
    key(&mut app, K::Enter);
    let diff = screen(&mut app, 90, 24);
    assert!(diff.contains("+local edit") && diff.contains("alpha ▾"));
    let header = app.view.repo_button;
    click(&mut app, header.right() - 1, header.y);
    assert!(screen(&mut app, 90, 24).contains("專案 B"));
    key(&mut app, K::Esc);
    assert_eq!(screen(&mut app, 90, 24), diff);

    click(&mut app, header.x, header.y);
    screen(&mut app, 90, 24);
    let menu = app.view.popup;
    click(&mut app, menu.x + 4, menu.y + 1);
    let next = screen(&mut app, 90, 24);
    assert!(next.contains("專案 B ▾") && next.contains("○ other") && next.contains("second"));
    assert!(!next.contains("local edit") && !next.contains("origin/main"));
    assert!(app.history.remote_upstream.is_none() && app.history.changes.is_empty());
    assert!(app.query.is_empty() && app.filter.branch.is_none());
    assert_eq!(app.filter.limit, 1);
    assert_eq!(app.graph.rows.len(), 1);
    assert!(app.view.diff.is_empty() && app.view.expansion.is_empty());

    fs::write(a.join("file.txt"), "new edit\n").unwrap();
    key(&mut app, K::Char('p'));
    key(&mut app, K::Up);
    key(&mut app, K::Enter);
    assert!(app.current().unwrap().is_worktree());
    key(&mut app, K::Char('d'));
    assert!(screen(&mut app, 90, 24).contains("+new edit"));
    assert_eq!(raw_git(&a, &["status", "-sb"]), before);
    assert_eq!(raw_git(&b, &["status", "-sb"]), "## other\n");
}

#[test]
fn scrolled_picker_maps_clicks_to_the_visible_repository() {
    let tmp = tempfile::tempdir().unwrap();
    for i in 0..16 {
        init(tmp.path(), &format!("repo-{i:02}"), "main");
    }
    let mut app = App::open(tmp.path(), 10).unwrap();
    key(&mut app, K::Char('p'));
    screen(&mut app, 80, 24);
    assert_eq!(app.view.popup.height, 16);
    screen(&mut app, 32, 10);
    key(&mut app, K::End);
    screen(&mut app, 32, 10);
    let area = app.view.popup;
    assert!(app.view.popup_start > 0);
    mouse(&mut app, MouseEventKind::ScrollUp, area.x, area.y);
    let menu = screen(&mut app, 32, 10);
    assert!(menu.contains("▸   repo-14"));
    click(&mut app, area.x + 4, area.bottom() - 2);
    assert_eq!(app.repo.name, "repo-14");
    key(&mut app, K::Char('p'));
    screen(&mut app, 32, 10);
    click(&mut app, 0, 9);
    assert!(!app.quit);
    screen(&mut app, 32, 10);
    assert!(app.view.popup.is_empty());
}

#[test]
fn failed_switch_does_not_replace_the_current_view() {
    let tmp = tempfile::tempdir().unwrap();
    let a = init(tmp.path(), "a", "main");
    let b = init(tmp.path(), "b", "other");
    seed(&a, "keep this");
    let mut app = App::open(tmp.path(), 10).unwrap();
    key(&mut app, K::Char('d'));
    key(&mut app, K::Char('p'));
    key(&mut app, K::Down);
    fs::rename(b, tmp.path().join("moved")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(tmp.path().join("moved"), tmp.path().join("b")).unwrap();
    assert!(app.key(KeyEvent::from(K::Enter)).is_err());
    assert!(app.repo_picker.is_none());
    assert_eq!(app.repo.name, "a");
    assert_eq!(app.current().unwrap().summary, "keep this");
    assert!(matches!(app.mode, Mode::Detail(_)));
}

#[test]
fn picker_shortcut_does_not_intercept_search_or_branch_selection() {
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path(), "a", "main");
    init(tmp.path(), "b", "other");
    let mut app = App::open(tmp.path(), 10).unwrap();
    key(&mut app, K::Char('/'));
    key(&mut app, K::Char('p'));
    assert_eq!(app.query, "p");
    key(&mut app, K::Esc);
    key(&mut app, K::Char('b'));
    key(&mut app, K::Char('p'));
    assert!(app.repo_picker.is_none());
    assert!(matches!(app.mode, Mode::Branches(_)));
}

#[cfg(unix)]
#[test]
fn a_replaced_active_root_cannot_redirect_branch_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let a = init(tmp.path(), "a", "main");
    seed(&a, "base");
    raw_git(&a, &["branch", "topic"]);
    raw_git(tmp.path(), &["clone", "-q", "--template=", "a", "b"]);
    let b = tmp.path().join("b");
    raw_git(&b, &["branch", "topic"]);
    let mut app = App::open(tmp.path(), 10).unwrap();
    let topic = app
        .history
        .branches
        .iter()
        .find(|b| b.label.name == "topic")
        .unwrap();
    let checkout = app.history.checkout_target(topic).unwrap();

    fs::rename(&a, tmp.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&b, &a).unwrap();
    let result = app.repo.switch(&app.history, &checkout);
    assert_eq!(raw_git(&b, &["branch", "--show-current"]), "main\n");
    assert!(result.is_err());
    assert!(app.key(KeyEvent::from(K::Char('r'))).is_err());
    assert_eq!(app.repo.name, "a");
    key(&mut app, K::Char('p'));
    key(&mut app, K::Down);
    key(&mut app, K::Enter);
    assert_eq!(app.repo.name, "b");
}
