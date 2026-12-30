use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::style::Print;
use crossterm::terminal::{
    BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate, EnterAlternateScreen,
    LeaveAlternateScreen, SetTitle, disable_raw_mode, enable_raw_mode,
};
use crossterm::{cursor, execute};
use std::io::{IsTerminal, stdout};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use yont::app::{shell::Shell, strip_unc};
use yont::config::{Config, State};
use yont::{Msg, f, s, theme};

fn help() -> String {
    let (folder, file) =
        (s!("KLASÖR", "FOLDER"), s!("DOSYA[:SATIR[:SÜTUN]]", "FILE[:LINE[:COLUMN]]"));
    let mut t = format!(
        "{}\n\n{}\n",
        s!("yont: terminal kod editörü", "yont: terminal code editor"),
        s!("Kullanım:", "Usage:")
    );
    let rows = [
        ("yont".to_string(), s!("Bulunduğun klasörü açar", "Open the current folder")),
        (
            format!("yont {folder}…"),
            s!("Klasörleri çalışma alanı olarak açar", "Open folders as workspaces"),
        ),
        (format!("yont {file}"), s!("Dosyayı açar", "Open a file")),
        ("-h, --help".into(), s!("Bu yardımı gösterir", "Show this help")),
        ("-V, --version".into(), s!("Sürümü gösterir", "Show the version")),
    ];
    for (k, d) in rows {
        t += &format!("  {k}\n      {d}\n");
    }
    t + "\n"
        + s!(
            "Programın içinde F1 bütün kısayolları listeler.",
            "Inside the program, F1 lists every shortcut."
        )
}

fn restore() {
    let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    let _ = execute!(
        stdout(),
        DisableBracketedPaste,
        DisableMouseCapture,
        cursor::SetCursorStyle::DefaultUserShape,
        cursor::Show,
        LeaveAlternateScreen
    );
    let _ = disable_raw_mode();
}

/// `dosya:12:3` biçimini ayırır. Adında iki nokta olan gerçek dosya önceliklidir.
fn split_pos(s: &str) -> (PathBuf, Option<(usize, usize)>) {
    if Path::new(s).exists() {
        return (s.into(), None);
    }
    let mut v: Vec<&str> = s.rsplitn(3, ':').collect();
    v.reverse();
    let n = |x: &str| x.parse::<usize>().ok();
    match v.as_slice() {
        [f, l, c] if n(l).is_some() && n(c).is_some() => {
            (f.into(), Some((n(l).unwrap().max(1) - 1, n(c).unwrap().max(1) - 1)))
        }
        [f, l, c] if n(c).is_some() => {
            (format!("{f}:{l}").into(), Some((n(c).unwrap().max(1) - 1, 0)))
        }
        [f, l] if n(l).is_some() => (f.into(), Some((n(l).unwrap().max(1) - 1, 0))),
        _ => (s.into(), None),
    }
}

/// Dosyanın projesi: üstteki Git deposu, yoksa kendi klasörü.
fn root_of(file: &Path) -> PathBuf {
    let dir = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = dir.canonicalize().map(strip_unc).unwrap_or_else(|_| dir.into());
    let cwd =
        std::env::current_dir().and_then(|c| c.canonicalize()).map(strip_unc).unwrap_or_default();
    let git = dir.ancestors().find(|a| a.join(".git").exists()).map(Path::to_path_buf);
    git.unwrap_or_else(
        || if dir.starts_with(&cwd) && !yont::app::shallow(&cwd) { cwd } else { dir },
    )
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    yont::lang::set(&State::load().lang.unwrap_or_else(|| Config::load().0.dil));
    let help = help();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{help}");
        return 0.into();
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("yont {}", env!("CARGO_PKG_VERSION"));
        return 0.into();
    }
    if let Some(a) = args.iter().find(|a| a.starts_with('-') && !Path::new(a).exists()) {
        eprintln!(
            "{}",
            f!("yont: bilinmeyen seçenek: {a}\n\n{help}", "yont: unknown option: {a}\n\n{help}"; a, help)
        );
        return 2.into();
    }
    if !stdout().is_terminal() {
        eprintln!(
            "{}",
            s!("yont bir terminal penceresinde çalışmalı", "yont must run in a terminal window")
        );
        return 2.into();
    }
    match run(&args) {
        Ok(()) => 0.into(),
        Err(e) => {
            restore();
            eprintln!("yont: {e}");
            1.into()
        }
    }
}

fn run(args: &[String]) -> std::io::Result<()> {
    let mut files: Vec<(PathBuf, Option<(usize, usize)>)> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for a in args {
        let (p, at) = split_pos(a);
        if p.is_dir() { roots.push(p) } else { files.push((p, at)) }
    }
    if roots.is_empty() {
        roots.push(match files.first() {
            Some((f, _)) => root_of(f),
            None => std::env::current_dir()?,
        });
    }
    let roots = roots
        .into_iter()
        .map(|r| r.canonicalize().map(strip_unc))
        .collect::<Result<Vec<_>, _>>()?;

    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        // Arka plan işi çökerse arayüz çalışmayı sürdürür; ekran bozulmamalı.
        if std::thread::current().name() != Some("main") || yont::preview::GUARDED.get() {
            return;
        }
        restore();
        eprintln!(
            "{}",
            s!(
                "yont beklenmedik biçimde kapandı. Kaydedilmemiş metin bir sonraki açılışta geri yüklenebilir.",
                "yont closed unexpectedly. Unsaved text can be restored the next time you open it."
            )
        );
        hook(i);
    }));
    enable_raw_mode()?;
    execute!(
        stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        cursor::SetCursorStyle::SteadyBar
    )?;
    // Destekleyen terminalde Ctrl+Backspace gibi tuşlar ayırt edilir; desteklemeyen bunu yok sayar.
    let _ = execute!(
        stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );
    let _ = execute!(stdout(), SetTitle(format!("yont · {}", yont::app::shell::name(&roots[0]))));
    let mut term = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(
        std::io::BufWriter::with_capacity(64 << 10, stdout()),
    ))?;
    // `Terminal::clear` imleç konumu sorar; yanıt vermeyen terminalde açılış takılır.
    execute!(stdout(), Clear(ClearType::All))?;
    let truecolor = theme::truecolor();

    let (tx, rx) = channel::<(u64, Msg)>();
    let size = term.size()?;
    let mut shell = Shell::new(tx.clone());
    // İlk verilen klasör önde kalır.
    for r in roots.into_iter().rev() {
        let app = shell.add(Some(r), (size.width, size.height));
        if files.is_empty() {
            app.restore_session();
        }
    }
    for (p, at) in files {
        shell.app().open(&p, at);
    }
    std::thread::spawn(move || {
        while let Ok(e) = crossterm::event::read() {
            if tx.send((0, Msg::Input(e))).is_err() {
                return;
            }
        }
    });

    let mut draw = true;
    while !shell.quit {
        if std::mem::take(&mut draw) {
            execute!(stdout(), BeginSynchronizedUpdate)?;
            term.draw(|f| {
                shell.draw(f);
                if !truecolor {
                    yont::app::view::downgrade(f.buffer_mut());
                }
            })?;
            execute!(stdout(), EndSynchronizedUpdate)?;
        }
        if let Some(s) = shell.app().raw_out.take() {
            execute!(stdout(), Print(s))?;
        }
        let first = match shell.deadline() {
            Some(d) => rx.recv_timeout(d.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match first {
            Ok((i, m)) => draw |= shell.handle(i, m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Birikenler tek çizimde toplanır; yoğun terminal çıktısı arayüzü boğmaz.
        let start = Instant::now();
        while !shell.quit && start.elapsed() < Duration::from_millis(8) {
            match rx.try_recv() {
                Ok((i, m)) => draw |= shell.handle(i, m),
                Err(_) => break,
            }
        }
        if shell.deadline().is_some_and(|d| d <= Instant::now()) {
            shell.tick();
            draw = true;
        }
    }
    restore();
    Ok(())
}
