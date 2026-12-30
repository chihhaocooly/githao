use super::*;

fn click_file(app: &mut App, row: u16) {
    let area = app.view.files;
    assert!(row < area.height);
    click(app, area.x + 7, area.y + row);
}

fn expanded(app: &App) -> &app::Expansion {
    let Mode::Expanded(panel) = &app.mode else {
        panic!("未展開檔案清單")
    };
    panel
}

#[test]
fn click_merge_then_switch_files_and_collapse() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 500).unwrap();
    let before = raw_git(tmp.path(), &["status", "-sb"]);
    let list = screen(&mut app, 100, 29);
    let row = list
        .lines()
        .position(|l| l.contains("合併旁白與字幕"))
        .unwrap() as u16;
    click(&mut app, 1, row);
    let view = screen(&mut app, 100, 29);
    assert_eq!(app.view.expansion.y, row + 2);
    assert_eq!(expanded(&app).files.len(), 2);
    assert!(expanded(&app).patch.is_none());
    assert!(app.view.diff.is_empty());
    assert!(view.contains("父提交") && view.contains("變更檔案"));
    assert!(view.contains("subtitles.txt") && view.contains("voice.toml"));
    assert!(!view.contains("+Hello"));
    for line in view
        .lines()
        .skip(row as usize + 2)
        .take(app.view.expansion.height as usize)
    {
        assert!(line.starts_with(" │ │"));
    }
    click_file(&mut app, 0);
    let first = screen(&mut app, 100, 29);
    let split = app.view.diff;
    assert_eq!(split, ratatui::layout::Rect::new(0, 15, 100, 12));
    assert!(app.view.expansion.bottom() <= split.y);
    assert!(
        first
            .lines()
            .nth(15)
            .unwrap()
            .starts_with(" 差異  subtitles.txt")
    );
    assert!(first.find("變更檔案").unwrap() < first.find("+Hello").unwrap());
    assert!(!first.contains("+speed"));
    key(&mut app, K::Right);
    click_file(&mut app, 1);
    let second = screen(&mut app, 100, 29);
    assert!(second.contains("+speed = 1.1") && !second.contains("+Hello"));
    assert_eq!(app.view.diff, split);
    assert!(app.view.diff.y >= app.view.files.bottom());
    let diff = app.view.diff;
    click(&mut app, diff.right() - 2, diff.y);
    screen(&mut app, 100, 29);
    assert!(expanded(&app).patch.is_none());
    assert!(app.view.diff.is_empty());
    assert_eq!(app.view.expansion.y, row + 2);
    assert_eq!(expanded(&app).cursor, 1);
    click(&mut app, 1, row);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(raw_git(tmp.path(), &["status", "-sb"]), before);
}

#[test]
fn shifted_commits_and_context_menu_hit_the_visible_row() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 500).unwrap();
    screen(&mut app, 96, 29);
    click(&mut app, 1, 3);
    let view = screen(&mut app, 96, 29);
    assert!(view.contains("voice.toml") && view.contains("+1 -1"));
    click_file(&mut app, 0);
    let view = screen(&mut app, 96, 29);
    assert!(view.contains("-speed = 1.1") && view.contains("+speed = 1.2"));
    let next = app.view.expansion.bottom();
    assert!(next < app.view.diff.y);
    assert!(
        view.lines()
            .nth(usize::from(next))
            .unwrap()
            .contains("加入片尾旁白")
    );
    assert!(
        view.lines()
            .skip(usize::from(app.view.diff.y))
            .all(|line| !line.contains('│'))
    );
    click(&mut app, 1, next);
    assert_eq!(app.selected, 1);
    assert_eq!(expanded(&app).files[0].name(), "story.txt");
    screen(&mut app, 96, 29);
    let next = app.view.expansion.bottom();
    mouse(&mut app, MouseEventKind::Down(MouseButton::Right), 1, next);
    assert_eq!(app.selected, 2);
    assert!(matches!(app.mode, Mode::Menu(_)));
    key(&mut app, K::Enter);
    assert_eq!(expanded(&app).files[0].name(), "README.md");
    assert!(screen(&mut app, 32, 10).contains("README.md"));
    let area = app.view.expansion;
    click(&mut app, area.right() - 2, area.y);
    assert!(matches!(app.mode, Mode::Browse));
}

#[test]
fn clicks_use_the_scrolled_graph_while_the_bottom_pane_is_open() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 500).unwrap();
    let list = screen(&mut app, 100, 29);
    let row = list
        .lines()
        .position(|l| l.contains("微調旁白節奏"))
        .unwrap() as u16;
    click(&mut app, 3, row);
    screen(&mut app, 100, 29);
    click_file(&mut app, 0);
    let split = screen(&mut app, 100, 29);
    assert!(split.contains("-speed = 1.0") && split.contains("+speed = 1.1"));
    assert!(app.view.first_commit > 0);
    let diff = app.view.diff;
    click(&mut app, 1, diff.bottom() - 1);
    assert!(expanded(&app).patch.is_some());
    let top = app.view.top;
    assert!(
        split
            .lines()
            .nth(usize::from(top))
            .unwrap()
            .contains("合併雙語字幕")
    );
    click(&mut app, 3, top);
    assert_eq!(app.current().unwrap().summary, "合併雙語字幕");
    assert!(expanded(&app).patch.is_none());
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    raw_git(tmp.path(), &["init", "--template=", "-q", "-b", "main"]);
    tmp
}

fn save(dir: &Path) {
    raw_git(dir, &["add", "-A"]);
    raw_git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "--allow-empty",
            "-qm",
            "測試提交",
        ],
    );
}

#[test]
fn scroll_files_and_patch_independently_even_after_resize() {
    let tmp = repo();
    let dir = tmp.path();
    for i in 0..15 {
        let contents = (0..30)
            .map(|n| format!("file{i:02} line {n}\n"))
            .collect::<String>();
        fs::write(dir.join(format!("file{i:02}.txt")), contents).unwrap();
    }
    save(dir);
    let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
    key(&mut app, K::Enter);
    screen(&mut app, 60, 18);
    key(&mut app, K::End);
    screen(&mut app, 60, 18);
    let first = expanded(&app).first;
    assert!(first > 0);
    click_file(&mut app, 0);
    let view = screen(&mut app, 60, 18);
    assert!(view.contains(&format!("+file{first:02} line 0")));
    let diff = app.view.diff;
    mouse(&mut app, MouseEventKind::ScrollDown, diff.x + 1, diff.y + 1);
    assert_eq!(expanded(&app).patch.as_ref().unwrap().scroll, 1);
    assert_eq!(expanded(&app).cursor, first);
    let files = app.view.files;
    mouse(&mut app, MouseEventKind::ScrollDown, files.x + 1, files.y);
    assert_eq!(expanded(&app).cursor, first + 1);
    assert_eq!(expanded(&app).patch.as_ref().unwrap().scroll, 0);
    assert!(screen(&mut app, 60, 18).contains(&format!("+file{:02} line 0", first + 1)));
    for (w, h) in [
        (32, 10),
        (32, 11),
        (60, 12),
        (100, 13),
        (120, 60),
        (140, 45),
    ] {
        screen(&mut app, w, h);
        assert!(app.view.files.height > 0 && app.view.diff.height >= 2);
        assert_eq!(app.view.diff.x, 0);
        assert_eq!(app.view.diff.width, w);
        assert_eq!(app.view.diff.bottom(), h - 2);
        assert_eq!(app.view.diff.y, h.div_ceil(2).max(6));
        assert!(app.view.diff.y >= app.view.expansion.bottom());
    }
    key(&mut app, K::End);
    assert!(screen(&mut app, 140, 45).contains("line 29"));
    key(&mut app, K::Esc);
    assert!(expanded(&app).patch.is_none());
    key(&mut app, K::Home);
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 60, 18).contains("+file00 line 0"));
    key(&mut app, K::Esc);
    key(&mut app, K::Esc);
    assert!(matches!(app.mode, Mode::Browse));
}

#[test]
fn literal_paths_rename_delete_and_binary_have_separate_patches() {
    let tmp = repo();
    let dir = tmp.path();
    fs::write(dir.join("舊 名.txt"), "same\n").unwrap();
    fs::write(dir.join("swap"), "removed\n").unwrap();
    fs::write(dir.join("x.txt"), "before\n").unwrap();
    save(dir);
    fs::rename(dir.join("舊 名.txt"), dir.join("新 名.txt")).unwrap();
    fs::remove_file(dir.join("swap")).unwrap();
    fs::create_dir(dir.join("swap")).unwrap();
    fs::write(dir.join("swap/child"), "child\n").unwrap();
    fs::write(dir.join("x.txt"), "after\n").unwrap();
    // Windows 不允許星號、冒號或控制字元。[x] 仍能驗證 Git 沒有把檔名當成萬用字元。
    let (pattern, special) = if cfg!(windows) {
        ("[x].txt", "含 空白.txt")
    } else {
        ("*.txt", ":(exclude)\n\t.txt")
    };
    fs::write(dir.join(pattern), "literal\n").unwrap();
    fs::write(dir.join(special), "special\n").unwrap();
    fs::write(dir.join("data.bin"), [0, 1, 2]).unwrap();
    save(dir);
    let mut app = App::new(Repository::demo(&tmp), 1).unwrap();
    key(&mut app, K::Enter);
    let files = &expanded(&app).files;
    assert_eq!(files.len(), 7);
    let find = |name: &str| files.iter().find(|c| c.name() == name).unwrap();
    let patch = |name: &str| {
        app.repo
            .file_diff(app.current().unwrap(), find(name))
            .unwrap()
            .join("\n")
    };
    assert_eq!(find("x.txt").stat, Some((1, 1)));
    assert_eq!(find("swap").status, "D");
    assert_eq!(find("舊 名.txt → 新 名.txt").status, "R");
    let literal = patch(pattern);
    assert!(literal.contains("+literal"));
    assert!(!literal.contains("+after"));
    assert!(patch(&special.replace(['\n', '\t'], " ")).contains("+special"));
    assert!(patch("swap").contains("-removed"));
    assert!(!patch("swap").contains("+child"));
    assert!(patch("swap/child").contains("+child"));
    assert!(patch("舊 名.txt → 新 名.txt").contains("rename from"));
    assert_eq!(find("data.bin").stat, None);
    assert!(patch("data.bin").contains("二進位檔案"));
}

#[test]
fn empty_commit_and_unborn_worktree_do_not_open_an_unrelated_diff() {
    let tmp = repo();
    let dir = tmp.path();
    fs::write(dir.join("added"), "staged\n").unwrap();
    raw_git(dir, &["add", "added"]);
    fs::write(dir.join("untracked"), "private\n").unwrap();
    let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
    key(&mut app, K::Enter);
    assert_eq!(expanded(&app).files.len(), 2);
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 80, 24).contains("+staged"));
    click_file(&mut app, 1);
    let view = screen(&mut app, 80, 24);
    assert!(view.contains("尚未追蹤") && !view.contains("private"));
    save(dir);
    save(dir);
    key(&mut app, K::Char('r'));
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 80, 24).contains("沒有檔案變更"));
    key(&mut app, K::Enter);
    assert!(expanded(&app).patch.is_none());
}

#[test]
fn rename_diff_excludes_other_renames_under_the_same_paths() {
    let tmp = repo();
    let dir = tmp.path();
    fs::write(dir.join("a"), "first\n").unwrap();
    fs::create_dir(dir.join("b")).unwrap();
    fs::write(dir.join("b/child"), "second\n").unwrap();
    fs::write(dir.join("nested"), "third\n").unwrap();
    save(dir);
    fs::rename(dir.join("a"), dir.join("swap")).unwrap();
    fs::rename(dir.join("b"), dir.join("a")).unwrap();
    fs::rename(dir.join("swap"), dir.join("b")).unwrap();
    fs::rename(dir.join("nested"), dir.join("swap")).unwrap();
    fs::create_dir(dir.join("nested")).unwrap();
    fs::rename(dir.join("swap"), dir.join("nested/new")).unwrap();
    save(dir);

    let mut app = App::new(Repository::demo(&tmp), 10).unwrap();
    key(&mut app, K::Enter);
    let files = &expanded(&app).files;
    assert_eq!(files.len(), 3);
    for file in files {
        let lines = app.repo.file_diff(app.current().unwrap(), file).unwrap();
        assert_eq!(
            lines.iter().filter(|l| l.starts_with("rename to ")).count(),
            1,
            "{lines:?}"
        );
        let destination = file.name().split_once(" → ").unwrap().1.to_owned();
        assert!(lines.contains(&format!("rename to {destination}")));
    }
}

#[test]
fn unborn_branch_diffs_include_edits_after_staging() {
    let tmp = repo();
    let dir = tmp.path();
    fs::write(dir.join("tracked"), "staged\n").unwrap();
    raw_git(dir, &["add", "tracked"]);
    fs::write(dir.join("tracked"), "latest\nsecond\n").unwrap();
    fs::write(dir.join("private"), "untracked contents\n").unwrap();
    let mut app = App::new(Repository::open(dir).unwrap(), 10).unwrap();
    key(&mut app, K::Enter);
    assert_eq!(expanded(&app).files[0].stat, Some((2, 0)));
    key(&mut app, K::Enter);
    assert!(screen(&mut app, 90, 30).contains("+latest"));
    key(&mut app, K::Char('d'));
    let detail = screen(&mut app, 90, 30);
    assert!(detail.contains("+second") && !detail.contains("untracked contents"));
    assert_eq!(raw_git(dir, &["show", ":tracked"]), "staged\n");
}

#[test]
fn nested_views_return_to_the_previous_patch_without_keeping_stale_data() {
    let tmp = demo::create().unwrap();
    let mut app = App::new(Repository::demo(&tmp), 20).unwrap();
    for c in "/合併旁白".chars() {
        key(&mut app, K::Char(c));
    }
    key(&mut app, K::Enter);
    key(&mut app, K::Enter);
    key(&mut app, K::Down);
    key(&mut app, K::Enter);
    key(&mut app, K::Right);
    let original = screen(&mut app, 80, 19);
    assert!(original.contains("差異  voice.toml"));
    for action in ["?", "b", "m", "d", "/main"] {
        for c in action.chars() {
            key(&mut app, K::Char(c));
        }
        screen(&mut app, 80, 19);
        key(&mut app, K::Esc);
        assert_eq!(screen(&mut app, 80, 19), original, "{action}");
    }
    key(&mut app, K::Char('b'));
    key(&mut app, K::Down);
    key(&mut app, K::Char('m'));
    key(&mut app, K::Esc);
    assert!(matches!(app.mode, Mode::Branches(1)));
    key(&mut app, K::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    key(&mut app, K::Char('?'));
    key(&mut app, K::Esc);
    assert!(matches!(app.mode, Mode::Browse));
}
