//! yont programı: komut satırı, terminal hazırlığı ve ana döngü.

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
use yont::{Msg, f, handoff, s, setup, theme};

/// `--help` metni.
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
        (format!("yont {file}"), s!("Dosyayı tek başına açar", "Open just this file")),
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
        (
            "--private".into(),
            s!(
                "Anonim açar: geçmiş, oturum ve düzen bu bilgisayara yazılmaz",
                "Open privately: no history, session or layout is written to this computer"
            ),
        ),
        ("--sessions".into(), s!("Kayıtlı oturumları yazdırır", "List saved sessions")),
        (
            "--setup, --setup-remove".into(),
            s!(
                "Başlat kısayolunu, sağ tık menüsünü ve Tab tamamlamasını ekler / kaldırır",
                "Add / remove the launcher, right-click menu and Tab completion"
            ),
        ),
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

/// Terminali yont açılmadan önceki hâline döndürür.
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

/// Başlat kısayolunu, sağ tık menüsünü ve tamamlamaları ekler ya da kaldırır.
fn desktop(add: bool) -> std::process::ExitCode {
    if !setup::supported() {
        eprintln!("yont: {}", s!("bu sistemde desteklenmiyor", "not supported on this system"));
        return 2.into();
    }
    if add && setup::packaged() {
        println!("{}", s!("Paketle birlikte zaten kurulu", "Already installed with the package"));
        return 0.into();
    }
    match if add { setup::install() } else { setup::remove() } {
        Ok(v) => {
            let head = match (add, v.is_empty()) {
                (true, false) => s!("Eklendi:", "Added:"),
                (true, true) => s!("Hepsi zaten güncel", "Everything is up to date"),
                (false, false) => s!("Kaldırıldı:", "Removed:"),
                (false, true) => s!("Kaldırılacak bir şey yok", "Nothing to remove"),
            };
            println!("{head}");
            v.iter().for_each(|p| println!("  {}", p.display()));
            0.into()
        }
        Err(e) => {
            eprintln!("yont: {}", yont::document::io_text(&e));
            1.into()
        }
    }
}

/// Başka bir yont'un SSH üstünden istediği iş.
fn far(what: &str, dir: &Path) -> std::process::ExitCode {
    if what == "version" {
        println!("{}", yont::remote::greeting());
        return 0.into();
    }
    #[cfg(unix)]
    return match what {
        "attach" => yont::hold::attach(dir),
        "stop" => yont::hold::stop(dir),
        _ => yont::hold::hold(dir),
    }
    .unwrap_or_else(|e| {
        eprintln!("yont: {}", yont::document::io_text(&e));
        1
    })
    .into();
    // Windows sunucularında uzakta yont yoktur.
    #[cfg(not(unix))]
    {
        let _ = dir;
        1.into()
    }
}

/// Komut satırını okur; istenen bilgiyi basar ya da editörü açar.
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    yont::config::migrate();
    yont::lang::set(&State::load().lang.unwrap_or_else(|| Config::load().0.language));
    let known = |n: &str| Sessions::load().find(n).is_some();
    let c = match cli::parse(&args, known) {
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
    yont::config::set_private(c.private);
    if let Some((what, dir)) = &c.far {
        return far(what, Path::new(dir));
    }
    if c.session_names {
        for (n, dirs, _) in Sessions::load().list() {
            println!("{n}\t{dirs}");
        }
        return 0.into();
    }
    if c.setup || c.setup_remove {
        return desktop(c.setup);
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
    // Yeni oturum yalnızca var olan yollarla oluşur; yanlış yazılmış ad sessizce yeni oturum açmaz.
    let missing = |p: &String| !split_pos(p).0.exists();
    if let Some(n) =
        c.session.as_ref().filter(|_| c.paths.is_empty() || c.paths.iter().any(missing))
    {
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
        // Tek dosya penceresi zaten açıksa dosya oraya sekme olarak gider.
        if yont::window::from_desktop() && c.session.is_none() && !c.last && !c.private {
            let files: Option<Vec<_>> = c
                .paths
                .iter()
                .map(|a| split_pos(a))
                .map(|(p, at)| Some((strip_unc(p.canonicalize().ok()?), at)))
                .collect();
            let files = files.unwrap_or_default();
            if handoff::allowed(&files) && handoff::send(&files, Duration::from_millis(1500)) {
                return 0.into();
            }
        }
        if let Some(code) = yont::window::reopen(&args) {
            return (code as u8).into();
        }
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

/// Dosya ve klasörleri ayırır, pencereyi kurar ve ana döngüyü çalıştırır.
fn run(c: Cli) -> std::io::Result<()> {
    let mut files: Vec<(PathBuf, Option<(usize, usize)>)> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for a in &c.paths {
        let (p, at) = split_pos(a);
        if p.is_dir() { roots.push(p) } else { files.push((p, at)) }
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
    yont::remote::sweep();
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
    let front = roots.first().or(files.first().map(|f| &f.0));
    let title = c.session.clone().or(front.map(|r| yont::app::shell::name(r)));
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
    if shell.app().empty {
        // Klasör verilmedi: dosya, yanında proje açılmadan tek başına düzenlenir.
        shell.app().open_alone(files);
    } else {
        for (p, at) in files {
            shell.app().open(&p, at);
        }
    }
    if !c.private && setup::first_run() {
        shell.app().say(
            yont::app::Level::Good,
            s!(
                "Başlat menüsüne ve sağ tık menüsüne eklendi. Kaldırmak için: yont --setup-remove",
                "Added to the app launcher and the right-click menu. To undo: yont --setup-remove"
            ),
        );
    }
    let mail = tx.clone();
    std::thread::spawn(move || {
        while let Ok(e) = crossterm::event::read() {
            if tx.send((0, Msg::Input(e))).is_err() {
                return;
            }
        }
    });

    if setup::supported() {
        shell.mailbox = handoff::Mailbox::new(mail);
    }
    let mut draw = true;
    let mut block = false;
    let mut title = None;
    while !shell.quit {
        if std::mem::take(&mut draw) {
            execute!(stdout(), BeginSynchronizedUpdate)?;
            term.draw(|f| {
                shell.draw(f);
                if !truecolor {
                    yont::app::view::downgrade(f.buffer_mut());
                }
            })?;
            // Vim'in Normal kipinde imleç bloktur.
            if block != shell.app().block_cursor() {
                block = !block;
                let style = if block {
                    cursor::SetCursorStyle::SteadyBlock
                } else {
                    cursor::SetCursorStyle::SteadyBar
                };
                execute!(stdout(), style)?;
            }
            execute!(stdout(), EndSynchronizedUpdate)?;
            shell.advertise();
            // Tek dosya penceresinin başlığı öndeki sekmeyi izler.
            let now = shell.title();
            if now != title {
                if let Some(t) = &now {
                    execute!(stdout(), SetTitle(t))?;
                }
                title = now;
            }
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
    // Bağlı uzak klasörler program kapanmadan çözülür.
    let wipe = shell.wipe;
    drop(shell);
    yont::remote::close();
    if wipe {
        yont::wipe::all()?;
        println!(
            "{}",
            s!("yont'un bütün kayıtları silindi", "Everything Yont had stored was deleted")
        );
    }
    Ok(())
}
