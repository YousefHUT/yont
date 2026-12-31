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
use yont::cli::{self, Cli};
use yont::config::{Config, State};
use yont::sessions::Sessions;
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
        (
            "yont".to_string(),
            s!(
                "Başlangıç ekranını açar: oturumlar ve son klasörler",
                "Open the start screen: sessions and recent folders"
            ),
        ),
        ("yont .".into(), s!("Bulunduğun klasörü açar", "Open the current folder")),
        (
            format!("yont {folder}…"),
            s!("Klasörleri çalışma alanı olarak açar", "Open folders as workspaces"),
        ),
        (format!("yont {file}"), s!("Dosyayı açar", "Open a file")),
        (
            "-c, --continue".into(),
            s!("Son pencereyi kaldığı yerden açar", "Reopen the last window where you left off"),
        ),
        (
            f!("-s, --session AD [KLASÖR…]", "-s, --session NAME [FOLDER…]"),
            s!(
                "Adlı oturumu açar; yoksa verilen klasörlerle oluşturur",
                "Open a named session, or create it from the given folders"
            ),
        ),
        ("--sessions".into(), s!("Kayıtlı oturumları yazdırır", "List saved sessions")),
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
    let c = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("yont: {e}\n\n{}", help());
            return 2.into();
        }
    };
    if c.help {
        println!("{}", help());
        return 0.into();
    }
    if c.version {
        println!("yont {}", env!("CARGO_PKG_VERSION"));
        return 0.into();
    }
    let list = |s: &Sessions| {
        s.list().iter().map(|(n, d, _)| format!("  {n}\n      {d}\n")).collect::<String>()
    };
    if c.sessions {
        let l = list(&Sessions::load());
        print!(
            "{}",
            if l.is_empty() {
                s!("Kayıtlı oturum yok\n", "No saved sessions\n").into()
            } else {
                l
            }
        );
        return 0.into();
    }
    if let Some(n) = c.session.as_ref().filter(|_| c.paths.is_empty()) {
        let all = Sessions::load();
        if all.find(n).is_none() {
            eprintln!(
                "yont: {}\n\n{}",
                f!("{n} adında oturum yok", "There is no session named {n}"; n),
                list(&all)
            );
            return 2.into();
        }
    }
    if !stdout().is_terminal() {
        eprintln!(
            "{}",
            s!("yont bir terminal penceresinde çalışmalı", "yont must run in a terminal window")
        );
        return 2.into();
    }
    match run(c) {
        Ok(()) => 0.into(),
        Err(e) => {
            restore();
            eprintln!("yont: {e}");
            1.into()
        }
    }
}

fn run(c: Cli) -> std::io::Result<()> {
    let mut files: Vec<(PathBuf, Option<(usize, usize)>)> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for a in &c.paths {
        let (p, at) = split_pos(a);
        if p.is_dir() { roots.push(p) } else { files.push((p, at)) }
    }
    // Dosya tek başına verilince projesi açılır; oturum açılıyorsa onun içinde açılır.
    if roots.is_empty()
        && !c.last
        && c.session.as_ref().is_none_or(|n| Sessions::load().find(n).is_none())
        && let Some((f, _)) = files.first()
    {
        roots.push(root_of(f));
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
    let title = c.session.clone().or(roots.first().map(|r| yont::app::shell::name(r)));
    let _ = execute!(stdout(), SetTitle(title.map_or("yont".into(), |t| format!("yont · {t}"))));
    let mut term = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(
        std::io::BufWriter::with_capacity(64 << 10, stdout()),
    ))?;
    // `Terminal::clear` imleç konumu sorar; yanıt vermeyen terminalde açılış takılır.
    execute!(stdout(), Clear(ClearType::All))?;
    let truecolor = theme::truecolor();

    let (tx, rx) = channel::<(u64, Msg)>();
    let size = term.size()?;
    let mut shell = Shell::new(tx.clone());
    let size = (size.width, size.height);
    let mut all = Sessions::load();
    if c.last {
        if let Some((name, v)) = all.last.take() {
            let v = name.as_ref().and_then(|n| all.named.remove(n)).unwrap_or(v);
            shell.open_saved(name, v, size);
        }
    } else if let Some(n) = c.session {
        match all.find(&n).map(String::from) {
            Some(n) => {
                let v = all.named.remove(&n).unwrap_or_default();
                shell.open_saved(Some(n), v, size);
            }
            None => shell.session = Some(n),
        }
    }
    // Klasörler yazıldığı sırada açılır; son adım ilkini yeniden öne getirir.
    let first = roots.first().cloned();
    for r in roots.into_iter().chain(first) {
        if files.is_empty() {
            shell.add_restored(r, size);
        } else {
            shell.add(Some(r), size);
        }
    }
    if shell.apps.is_empty() {
        shell.add(None, size);
        if c.last {
            shell
                .app()
                .say(yont::app::Level::Info, s!("Kayıtlı pencere yok", "There is no saved window"));
        }
    }
    if shell.session.is_some() {
        shell.persist();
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
