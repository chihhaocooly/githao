mod app;
mod demo;
mod git;
mod graph;
mod ui;
use app::{App, Mode};
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind},
    execute,
};
use git::Repository;
use std::{
    env,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};
const MAX_LIMIT: usize = 100_000;
const DEFAULT_LIMIT: usize = 500;
const TRANSFER_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);
const USAGE: &str = "githao  ·  互動式 Git 分支圖

  githao [路徑]               開啟專案或掃描父資料夾下一層的專案，預設為目前目錄
  githao -C <路徑>            指定另一個工作目錄
  githao --demo               在暫存目錄試玩多分支範例
  githao --color              在互動介面強制使用彩色，覆寫 NO_COLOR
  githao --print              只印出文字圖
  githao -n <筆數>            載入 1 到 100000 筆，預設 500
  githao -V, --version        版本資訊
  githao -h, --help           這份說明

  ↑↓ 選擇  Enter 展開  d 整筆差異  右鍵/m 選單  / 搜尋  p 切換專案  b 分支  r 更新  ? 說明  q 離開";

#[derive(Default)]
struct Options {
    dir: Option<PathBuf>,
    demo: bool,
    print: bool,
    force_color: bool,
    limit: Option<usize>,
}

fn parse() -> io::Result<Option<Options>> {
    let mut args = env::args_os().skip(1);
    let mut opts = Options::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return Ok(None);
            }
            Some("-V" | "--version") => {
                println!("githao {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("--demo") => opts.demo = true,
            Some("--color") => opts.force_color = true,
            Some("--print") => opts.print = true,
            Some("-n" | "--max-count") => {
                let n = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| (1..=MAX_LIMIT).contains(n))
                    .ok_or_else(|| io::Error::other("筆數須為 1 到 100000 的整數"))?;
                opts.limit = Some(n);
            }
            Some("-C") if opts.dir.is_none() => {
                opts.dir = Some(
                    args.next()
                        .ok_or_else(|| io::Error::other("-C 缺少路徑"))?
                        .into(),
                )
            }
            _ if !arg.to_string_lossy().starts_with('-') && opts.dir.is_none() => {
                opts.dir = Some(arg.into())
            }
            _ => return Err(io::Error::other("參數不正確，請用 githao --help 查看用法")),
        }
    }
    if opts.demo && opts.dir.is_some() {
        return Err(io::Error::other("--demo 不可與專案路徑一起使用"));
    }
    Ok(Some(opts))
}

fn plain(app: &App) -> io::Result<()> {
    use std::io::Write;
    let mut out = io::stdout().lock();
    let w = app.graph.width;
    for (commit, row) in app.history.commits.iter().zip(&app.graph.rows) {
        let label = commit
            .labels
            .iter()
            .map(|r| format!("[{}] ", r.name))
            .collect::<String>();
        let glyphs = |line: &Vec<graph::Glyph>| line.iter().map(|g| g.mark).collect::<String>();
        writeln!(
            out,
            "{:<w$} {} {}{}",
            glyphs(&row.node),
            commit.short_id(),
            label,
            commit.summary
        )?;
        writeln!(
            out,
            "{:<w$} {} {}",
            glyphs(&row.link),
            commit.day,
            commit.author
        )?;
    }
    Ok(())
}

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        ratatui::restore();
    }
}

fn interactive(mut app: App) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let _screen = Screen;
    execute!(io::stdout(), EnableMouseCapture)?;
    while !app.quit {
        app.poll_transfer();
        terminal.draw(|f| ui::draw(f, &mut app))?;
        if matches!(app.mode, Mode::Syncing(_)) && !event::poll(TRANSFER_POLL_INTERVAL)? {
            continue;
        }
        let action = match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
            Event::Mouse(mouse) => app.mouse(mouse),
            _ => Ok(()),
        };
        if let Err(error) = action {
            app.notice = error.to_string();
        }
    }
    Ok(())
}

fn run() -> io::Result<()> {
    let Some(opts) = parse()? else { return Ok(()) };
    let demo = opts.demo.then(demo::create).transpose()?;
    let limit = opts.limit.unwrap_or(DEFAULT_LIMIT);
    let app = match &demo {
        Some(dir) => App::new(Repository::demo(dir), limit)?,
        None => App::open(&opts.dir.unwrap_or_else(|| PathBuf::from(".")), limit)?,
    };
    if opts.print || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        plain(&app)
    } else {
        if opts.force_color {
            crossterm::style::force_color_output(true);
        }
        interactive(app)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("githao · {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
