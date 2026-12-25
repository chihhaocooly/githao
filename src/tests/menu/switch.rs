use super::*;

fn choose_switch(app: &mut App) {
    click_action(app, |item| matches!(item, Action::Switch(_)));
    assert!(matches!(app.mode, Mode::Browse));
}

fn right_click_label(app: &mut App, name: &str) {
    screen(app, 140, 29);
    let label = app
        .view
        .labels
        .iter()
        .find(|(rect, i)| {
            let row = usize::from((rect.y - app.view.top) / 2);
            app.history.commits[row].labels[*i].name == name
        })
        .unwrap()
        .0;
    click(app, MouseButton::Right, label.x, label.y);
}

#[test]
fn right_click_local_label_switches_directly_and_keeps_compatible_edits() {
    let tmp = demo::create().unwrap();
    let dir = tmp.path();
    let before = raw_git(dir, &["rev-parse", "main"]);
    let mut app = App::new(Repository::demo(&tmp), 50).unwrap();
    right_click_label(&mut app, "feature/voice");
    assert!(screen(&mut app, 120, 29).contains("切換到 feature/voice"));
    assert_eq!(raw_git(dir, &["branch", "--show-current"]), "main\n");
    choose_switch(&mut app);
    assert_eq!(
        raw_git(dir, &["branch", "--show-current"]),
        "feature/voice\n"
    );
    assert_eq!(raw_git(dir, &["rev-parse", "main"]), before);
    assert_eq!(
        fs::read_to_string(dir.join("voice.toml")).unwrap(),
        "speed = 1.2\n"
    );
    assert_eq!(app.history.branch, "feature/voice");
    assert_eq!(
        app.current().unwrap().id,
        raw_git(dir, &["rev-parse", "HEAD"]).trim()
    );
    assert!(app.filter.branch.is_none());
    let view = screen(&mut app, 120, 29);
    assert!(view.lines().next().unwrap().contains("○ feature/voice"));
    assert!(
        view.lines()
            .any(|s| s.contains('○') && s.contains("合併雙語字幕"))
    );

    // subtitles 的 voice.toml 版本不同，切過去會蓋到上面保留的未提交修改。
    right_click_branch(&mut app, "feature/subtitles");
    choose_switch(&mut app);
    assert!(app.notice.contains("覆寫"), "{}", app.notice);
    assert_eq!(app.history.branch, "feature/voice");
    assert_eq!(
        fs::read_to_string(dir.join("voice.toml")).unwrap(),
        "speed = 1.2\n"
    );
}

#[test]
fn keyboard_switch_finds_head_outside_loaded_history() {
    let tmp = project();
    let mut app = App::new(Repository::open(tmp.path()).unwrap(), 1).unwrap();
    right_click_branch(&mut app, "topic");
    choose_switch(&mut app);
    assert!(tmp.path().join("new").exists());
    assert_eq!(app.history.branch, "topic");
    key(&mut app, K::Char('b'));
    key(&mut app, K::Down);
    key(&mut app, K::Char('m'));
    assert!(screen(&mut app, 48, 12).contains("切換到 main"));
    key(&mut app, K::End);
    key(&mut app, K::Up);
    key(&mut app, K::Enter);
    assert_eq!(app.history.branch, "main");
    assert!(!tmp.path().join("new").exists());
    assert_eq!(
        app.current().unwrap().id,
        *app.history.head.as_ref().unwrap()
    );
    assert_eq!(app.filter.limit, 1);
}

#[test]
fn no_switch_for_current_or_existing_local_counterpart_and_cancel_is_read_only() {
    let tmp = project();
    let dir = tmp.path();
    add_remote_branch(dir, "origin", "topic", "main");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    for name in ["main", "origin/topic"] {
        right_click_branch(&mut app, name);
        assert!(!screen(&mut app, 96, 29).contains("切換到"));
        key(&mut app, K::Esc);
        assert!(matches!(app.mode, Mode::Branches(_)));
        key(&mut app, K::Esc);
    }
    right_click_branch(&mut app, "topic");
    key(&mut app, K::Esc);
    assert_eq!(raw_git(dir, &["branch", "--show-current"]), "main\n");
}

fn add_remote_branch(dir: &Path, remote: &str, name: &str, tip: &str) {
    raw_git(dir, &["remote", "add", remote, "."]);
    let reference = format!("refs/remotes/{remote}/{name}");
    raw_git(dir, &["update-ref", &reference, tip]);
}

#[test]
fn remote_label_creates_and_tracks_the_selected_branch() {
    let tmp = project();
    let dir = tmp.path();
    add_remote_branch(dir, "origin", "feature/login", "topic");
    add_remote_branch(dir, "backup", "feature/login", "main");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_label(&mut app, "origin/feature/login");
    assert!(
        screen(&mut app, 100, 24)
            .contains("建立並切換到 feature/login · 追蹤 origin/feature/login")
    );
    key(&mut app, K::Esc);
    assert!(raw_git(dir, &["branch", "--list", "feature/login"]).is_empty());
    right_click_label(&mut app, "origin/feature/login");
    choose_switch(&mut app);
    assert_eq!(app.history.branch, "feature/login");
    assert_eq!(
        raw_git(dir, &["symbolic-ref", "HEAD"]),
        "refs/heads/feature/login\n"
    );
    assert_eq!(
        raw_git(dir, &["rev-parse", "--symbolic-full-name", "@{upstream}"]),
        "refs/remotes/origin/feature/login\n"
    );
    assert_eq!(
        raw_git(dir, &["rev-parse", "HEAD"]),
        raw_git(dir, &["rev-parse", "topic"])
    );
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "change");
    assert!(screen(&mut app, 100, 24).contains("○ feature/login"));
    assert!(app.notice.contains("追蹤 origin/feature/login"));
}

#[test]
fn remote_picker_preserves_nested_names_and_selects_the_new_local_head() {
    let tmp = project();
    let dir = tmp.path();
    add_remote_branch(dir, "team/dev", "feature/auth/login", "main");
    let mut app = App::new(Repository::open(dir).unwrap(), 1).unwrap();
    right_click_branch(&mut app, "team/dev/feature/auth/login");
    key(&mut app, K::End);
    key(&mut app, K::Up);
    key(&mut app, K::Enter);
    assert_eq!(app.history.branch, "feature/auth/login");
    assert_eq!(
        raw_git(dir, &["config", "branch.feature/auth/login.remote"]),
        "team/dev\n"
    );
    assert_eq!(
        raw_git(dir, &["config", "branch.feature/auth/login.merge"]),
        "refs/heads/feature/auth/login\n"
    );
    assert_eq!(app.filter.branch.as_ref().unwrap().kind, Kind::Local);
    assert_eq!(Some(&app.current().unwrap().id), app.history.head.as_ref());
}

#[test]
fn remote_checkout_never_resets_or_retargets_an_existing_branch() {
    let tmp = project();
    let dir = tmp.path();
    add_remote_branch(dir, "origin", "feature/login", "topic");
    add_remote_branch(dir, "backup", "feature/login", "main");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, "origin/feature/login");
    raw_git(
        dir,
        &["branch", "--track", "feature/login", "backup/feature/login"],
    );
    choose_switch(&mut app);
    assert_eq!(app.history.branch, "main");
    assert_eq!(
        raw_git(dir, &["rev-parse", "feature/login"]),
        raw_git(dir, &["rev-parse", "main"])
    );
    assert_eq!(
        raw_git(dir, &["config", "branch.feature/login.remote"]),
        "backup\n"
    );
    right_click_branch(&mut app, "origin/feature/login");
    assert!(!screen(&mut app, 96, 29).contains("建立並切換"));
}

#[test]
fn failed_remote_checkout_does_not_create_a_branch_or_overwrite_work() {
    let tmp = project();
    let dir = tmp.path();
    add_remote_branch(dir, "origin", "feature/login", "topic");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, "origin/feature/login");
    fs::write(dir.join("new"), "local").unwrap();
    choose_switch(&mut app);
    assert!(app.notice.contains("覆寫"), "{}", app.notice);
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "local");
    right_click_branch(&mut app, "origin/feature/login");
    raw_git(
        dir,
        &["update-ref", "refs/remotes/origin/feature/login", "main"],
    );
    choose_switch(&mut app);
    assert!(app.notice.contains("分支已變動"));
    assert_eq!(app.history.branch, "main");
    assert!(raw_git(dir, &["branch", "--list", "feature/login"]).is_empty());
}

#[test]
fn switch_refuses_overwriting_worktree_and_stale_branch_tips() {
    let tmp = project();
    let dir = tmp.path();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, "topic");
    fs::write(dir.join("new"), "local").unwrap();
    choose_switch(&mut app);
    assert!(app.notice.contains("覆寫"), "{}", app.notice);
    assert_eq!(app.history.branch, "main");
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "local");
    right_click_branch(&mut app, "topic");
    raw_git(dir, &["branch", "-f", "topic", "main"]);
    choose_switch(&mut app);
    assert!(app.notice.contains("分支已變動"));
    assert_eq!(raw_git(dir, &["branch", "--show-current"]), "main\n");
}

#[test]
fn switch_does_not_take_a_branch_from_another_worktree() {
    let tmp = project();
    let dir = tmp.path();
    let other = tempfile::tempdir().unwrap();
    raw_git(
        dir,
        &[
            "worktree",
            "add",
            "-q",
            other.path().to_str().unwrap(),
            "topic",
        ],
    );
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, "topic");
    choose_switch(&mut app);
    assert!(app.notice.contains("工作樹"), "{}", app.notice);
    assert_eq!(app.history.branch, "main");
    assert_eq!(
        raw_git(other.path(), &["branch", "--show-current"]),
        "topic\n"
    );
}
