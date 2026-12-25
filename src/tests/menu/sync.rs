use super::*;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const REMOTE_REF: &str = "refs/heads/feature/login";
const TRACKING_REF: &str = "refs/remotes/team/feature/login";

fn tracked_project() -> (TempDir, TempDir) {
    let local = project();
    let remote = tempfile::tempdir().unwrap();
    raw_git(
        remote.path(),
        &["init", "--bare", "-q", "--template=", "-b", "main"],
    );
    raw_git(
        local.path(),
        &["remote", "add", "team", remote.path().to_str().unwrap()],
    );
    raw_git(
        local.path(),
        &["push", "-qu", "team", "main:refs/heads/feature/login"],
    );
    (local, remote)
}

// Git 2.56 起直接推送到已知網址也會更新本機追蹤分支，改由遠端取回提交來模擬同事推送。
fn advance_remote(local: &Path, remote: &Path) {
    raw_git(
        remote,
        &[
            "fetch",
            "-q",
            local.to_str().unwrap(),
            &format!("refs/heads/topic:{REMOTE_REF}"),
        ],
    );
}

fn wait(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(app.mode, Mode::Syncing(_)) {
        assert!(Instant::now() < deadline, "{}", app.notice);
        app.poll_transfer();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(app.mode, Mode::Browse));
}

fn pull(app: &mut App) {
    right_click_branch(app, "main");
    click_action(app, |a| matches!(a, Action::Pull(_)));
}

fn open_push(app: &mut App) {
    right_click_branch(app, "main");
    click_action(app, |a| matches!(a, Action::Push(_)));
    let text = screen(app, 96, 24);
    assert!(text.contains("確認推送") && text.contains("team/feature/login"));
    assert!(text.contains(&app.history.head.as_ref().unwrap()[..7]));
}

#[test]
fn pull_fast_forwards_remote_with_different_branch_name_and_refreshes_head() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    advance_remote(dir, remote.path());
    assert_ne!(
        raw_git(dir, &["rev-parse", TRACKING_REF]),
        raw_git(dir, &["rev-parse", "topic"])
    );
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    key(&mut app, K::Char('R'));
    pull(&mut app);
    assert!(matches!(app.mode, Mode::Syncing(_)), "{}", app.notice);
    assert!(screen(&mut app, 96, 24).contains("正在從 team/feature/login 拉取"));
    key(&mut app, K::Char('b'));
    assert!(matches!(app.mode, Mode::Syncing(_)));
    wait(&mut app);
    assert!(app.notice.contains("快轉"), "{}", app.notice);
    assert_eq!(fs::read_to_string(dir.join("new")).unwrap(), "change");
    assert_eq!(
        app.current().unwrap().id,
        raw_git(remote.path(), &["rev-parse", REMOTE_REF]).trim()
    );
    assert_eq!(
        raw_git(dir, &["rev-parse", "HEAD"]),
        raw_git(dir, &["rev-parse", TRACKING_REF])
    );
    pull(&mut app);
    wait(&mut app);
    assert!(app.notice.contains("沒有新提交"), "{}", app.notice);
}

#[test]
fn pull_shows_the_new_head_even_when_viewing_an_unrelated_branch() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    raw_git(dir, &["branch", "old"]);
    advance_remote(dir, remote.path());
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    right_click_branch(&mut app, "old");
    click_action(&mut app, |item| matches!(item, Action::Filter(Some(_))));
    assert_eq!(app.filter.branch.as_ref().unwrap().name, "old");
    pull(&mut app);
    wait(&mut app);
    assert!(app.notice.contains("快轉"), "{}", app.notice);
    assert_eq!(
        app.current().unwrap().id,
        raw_git(remote.path(), &["rev-parse", REMOTE_REF]).trim()
    );
}

#[test]
fn push_needs_explicit_confirmation_and_sends_only_commits_to_the_upstream() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    let before = raw_git(remote.path(), &["rev-parse", REMOTE_REF]);
    add_file(dir, "new", "committed");
    fs::write(dir.join("new"), "not committed").unwrap();
    raw_git(
        dir,
        &["config", "remote.team.push", "topic:refs/heads/unrelated"],
    );
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    open_push(&mut app);
    key(&mut app, K::Enter);
    assert!(matches!(app.mode, Mode::ConfirmPush(_)));
    key(&mut app, K::Esc);
    assert_eq!(raw_git(remote.path(), &["rev-parse", REMOTE_REF]), before);
    open_push(&mut app);
    screen(&mut app, 20, 6);
    key(&mut app, K::Char('y'));
    assert!(matches!(app.mode, Mode::ConfirmPush(_)));
    screen(&mut app, 96, 24);
    let button = app.view.confirm;
    click(&mut app, MouseButton::Left, button.x + 1, button.y);
    wait(&mut app);
    assert!(app.notice.contains("Push 完成"), "{}", app.notice);
    assert_eq!(
        raw_git(remote.path(), &["show", "feature/login:new"]),
        "committed"
    );
    assert_eq!(
        raw_git(remote.path(), &["for-each-ref", "--format=%(refname)"]),
        format!("{REMOTE_REF}\n")
    );
    assert_eq!(
        raw_git(dir, &["rev-parse", TRACKING_REF]),
        raw_git(dir, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        fs::read_to_string(dir.join("new")).unwrap(),
        "not committed"
    );
}

#[test]
fn push_rejects_a_new_commit_made_while_confirming() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    let before = raw_git(remote.path(), &["rev-parse", REMOTE_REF]);
    add_file(dir, "first", "ready");
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    open_push(&mut app);
    add_file(dir, "second", "not reviewed");
    key(&mut app, K::Char('y'));
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.notice.contains("變動"), "{}", app.notice);
    assert_eq!(raw_git(remote.path(), &["rev-parse", REMOTE_REF]), before);
}

#[test]
fn pull_protects_worktree_changes_and_refreshes_the_tracking_ref() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    let before = raw_git(dir, &["rev-parse", "HEAD"]);
    advance_remote(dir, remote.path());
    fs::write(dir.join("new"), "local changes").unwrap();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    pull(&mut app);
    wait(&mut app);
    assert!(app.notice.contains("覆寫"), "{}", app.notice);
    assert_eq!(
        fs::read_to_string(dir.join("new")).unwrap(),
        "local changes"
    );
    assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(
        raw_git(dir, &["rev-parse", TRACKING_REF]),
        raw_git(dir, &["rev-parse", "topic"])
    );
}

#[test]
fn divergence_does_not_create_a_merge_rebase_or_force_push() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    advance_remote(dir, remote.path());
    add_file(dir, "other", "local");
    raw_git(dir, &["config", "pull.rebase", "true"]);
    let old = raw_git(dir, &["rev-parse", "main"]);
    let upstream = raw_git(remote.path(), &["rev-parse", REMOTE_REF]);
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    pull(&mut app);
    wait(&mut app);
    assert!(app.notice.contains("分歧"), "{}", app.notice);
    assert_eq!(raw_git(dir, &["rev-parse", TRACKING_REF]), upstream);
    open_push(&mut app);
    key(&mut app, K::Char('y'));
    wait(&mut app);
    assert!(app.notice.contains("遭拒"), "{}", app.notice);
    assert_eq!(raw_git(remote.path(), &["rev-parse", REMOTE_REF]), upstream);
    assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]), old);
    assert_eq!(raw_git(dir, &["status", "--porcelain"]), "");
}

#[test]
fn sync_checks_branch_and_upstream_again_before_writing() {
    let (local, remote) = tracked_project();
    let dir = local.path();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    let before = raw_git(dir, &["rev-parse", "main"]);
    let old = raw_git(remote.path(), &["rev-parse", REMOTE_REF]);
    open_push(&mut app);
    raw_git(dir, &["config", "branch.main.merge", "refs/heads/wrong"]);
    key(&mut app, K::Char('y'));
    assert!(app.notice.contains("變動"), "{}", app.notice);
    assert_eq!(
        raw_git(remote.path(), &["for-each-ref", "--format=%(objectname)"]),
        old
    );
    raw_git(dir, &["config", "branch.main.merge", REMOTE_REF]);
    advance_remote(dir, remote.path());
    key(&mut app, K::Char('r'));
    pull(&mut app);
    raw_git(dir, &["switch", "-qc", "elsewhere"]);
    wait(&mut app);
    assert!(app.notice.contains("變動"), "{}", app.notice);
    assert_eq!(app.history.branch, "elsewhere");
    assert_eq!(raw_git(dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(raw_git(dir, &["rev-parse", "main"]), before);
}

#[test]
fn only_the_current_local_label_with_an_upstream_offers_sync() {
    let (local, _remote) = tracked_project();
    let dir = local.path();
    let mut app = App::new(Repository::open(dir).unwrap(), 50).unwrap();
    for name in ["topic", "team/feature/login"] {
        right_click_branch(&mut app, name);
        let view = screen(&mut app, 96, 24);
        assert!(!view.contains("Pull") && !view.contains("Push"));
        key(&mut app, K::Esc);
        assert!(matches!(app.mode, Mode::Branches(_)));
        key(&mut app, K::Esc);
    }
    key(&mut app, K::End);
    key(&mut app, K::Char('m'));
    let text = screen(&mut app, 96, 24);
    assert!(text.contains("Pull  從 team/feature/login 拉取"));
    assert!(text.contains("Push  推送到 team/feature/login"));
    key(&mut app, K::Esc);
    raw_git(dir, &["branch", "--unset-upstream"]);
    key(&mut app, K::Char('r'));
    right_click_branch(&mut app, "main");
    let text = screen(&mut app, 96, 24);
    assert!(!text.contains("Pull") && !text.contains("Push"));
}
