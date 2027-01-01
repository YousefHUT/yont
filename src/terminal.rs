//! Terminal paneli: PTY, ekran modeli, tuş ve fare iletimi.

use crate::{Msg, Tx};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

/// Terminalin sakladığı eski satır sayısı.
pub const SCROLLBACK: usize = 5000;
/// Ana döngü yetişemezse okuma bekler; bellek şişmez.
const IN_FLIGHT: usize = 1 << 20;

/// Terminaldeki programın yont'tan istedikleri.
#[derive(Default)]
struct Events {
    /// Programa gönderilecek yanıtlar.
    reply: Vec<u8>,
    /// Programın verdiği başlık.
    title: Option<String>,
    /// Programın kopyaladığı veri.
    clipboard: Option<Vec<u8>>,
    /// Temanın yazı ve zemin rengi; program koyu/açık seçimini buna göre yapar.
    colors: [(u8, u8, u8); 2],
}

impl vt100::Callbacks for Events {
    /// Program sekme başlığını değiştirdi.
    fn set_window_title(&mut self, _: &mut vt100::Screen, t: &[u8]) {
        self.title = Some(String::from_utf8_lossy(t).into_owned());
    }
    /// Program panoya kopyaladı.
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _: &[u8], data: &[u8]) {
        self.clipboard = unbase64(data);
    }
    /// Kabukların ve TUI'lerin beklediği sorgular yanıtlanır; yoksa açılışta takılırlar.
    fn unhandled_csi(
        &mut self,
        s: &mut vt100::Screen,
        i1: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let p = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (i1, c, p) {
            (None, 'c', 0) => self.reply.extend(b"\x1b[?62;22c"),
            (Some(b'>'), 'c', 0) => self.reply.extend(b"\x1b[>0;10;1c"),
            (None, 'n', 5) => self.reply.extend(b"\x1b[0n"),
            (None, 'n', 6) => {
                let (r, c) = s.cursor_position();
                self.reply.extend(format!("\x1b[{};{}R", r + 1, c + 1).bytes());
            }
            (Some(b'>'), 'q', 0) => self.reply.extend(b"\x1bP>|yont\x1b\\"),
            (Some(b'?'), 'u', _) => self.reply.extend(b"\x1b[?0u"),
            _ => {}
        }
    }
    /// Programın renk sorularını yanıtlar.
    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        // Arka plan rengi sorusu: koyu/açık tema seçimi için.
        if params.len() == 2 && params[1] == b"?" {
            let i = match params[0] {
                b"10" => 0,
                b"11" => 1,
                _ => return,
            };
            let (r, g, b) = self.colors[i];
            self.reply.extend(
                format!("\x1b]{};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\", 10 + i)
                    .bytes(),
            );
        }
    }
}

/// Base64 çözer; bozuksa `None`.
pub fn unbase64(d: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut n) = (Vec::with_capacity(d.len() * 3 / 4), 0u32, 0);
    for &b in d.iter().filter(|b| **b != b'=' && !b.is_ascii_whitespace()) {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    Some(out)
}

/// Base64'e çevirir.
pub fn base64(d: &[u8]) -> String {
    /// Base64 harfleri.
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let v = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// Gömülü terminal.
pub struct Terminal {
    /// Terminalin kimliği.
    pub id: u64,
    /// Ekran içeriğini tutan çözümleyici.
    parser: vt100::Parser<Events>,
    /// Programa yazan iş parçacığının kuyruğu.
    input: Sender<Vec<u8>>,
    /// Sözde terminalin yont'taki ucu.
    master: Box<dyn MasterPty + Send>,
    /// Süreci kapatır.
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Okunup henüz işlenmemiş bayt; çok birikirse okuma bekler.
    pending: Arc<AtomicUsize>,
    /// (satır, sütun) boyutu.
    size: (u16, u16),
    /// Sekmede görünen başlık.
    pub title: String,
    /// Süreç bitti.
    pub exited: bool,
    /// Programın değiştiremediği sekme adı.
    pub fixed: Option<String>,
    /// Fareyle seçim: (satır, sütun) uçları, ekran koordinatında.
    pub selection: Option<((u16, u16), (u16, u16))>,
}

/// Sıfır olamayan boyut.
fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap()
}

/// Kullanıcının kabuğu.
pub fn default_shell() -> String {
    if cfg!(windows) {
        return "powershell.exe".into();
    }
    std::env::var("SHELL").ok().filter(|s| Path::new(s).exists()).unwrap_or_else(|| sh().into())
}

/// Betik çalıştıran kabuk. Her Android'de `/bin/sh` yoktur; Termux'unki kendi klasöründedir.
pub fn sh() -> &'static str {
    if cfg!(target_os = "android") { "sh" } else { "/bin/sh" }
}

impl Terminal {
    /// Programı yeni bir terminalde başlatır; `env` ek ortam değişkenleridir.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: u64,
        program: &str,
        args: &[&str],
        cwd: &Path,
        env: &[(String, std::ffi::OsString)],
        (rows, cols): (u16, u16),
        out: Tx,
    ) -> Result<Self, String> {
        let size =
            PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size).map_err(|e| e.to_string())?;
        // Uzak alanda kabuk ve komut orada çalışır; yerel ortam değişkenleri oraya uymaz.
        let link = crate::remote::at(cwd);
        let far = link.as_ref().map(|l| {
            let cmd = args.iter().position(|a| *a == "-c").and_then(|i| args.get(i + 1));
            l.shell(cwd, cmd.copied())
        });
        let mut cmd = CommandBuilder::new(if far.is_some() { "ssh" } else { program });
        match &far {
            Some(v) => cmd.args(v),
            None => cmd.args(args),
        }
        cmd.cwd(if far.is_some() { crate::config::home() } else { cwd.into() });
        let env = if far.is_some() { &[] } else { env };
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "yont");
        env.iter().for_each(|(k, v)| cmd.env(k, v));
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        let pending = Arc::new(AtomicUsize::new(0));
        let p2 = pending.clone();
        // Windows'ta sözde terminal, program bitse de kapanmaz ve okuma hiç sonlanmaz; süreç ayrıca beklenir.
        #[cfg(windows)]
        {
            let out = out.clone();
            std::thread::spawn(move || {
                let code = child.wait().map_or(1, |s| s.exit_code());
                std::thread::sleep(Duration::from_millis(150));
                let _ = out.send(Msg::TermExit { id, code });
            });
        }
        std::thread::spawn(move || {
            let mut b = vec![0; 32 << 10];
            while let Ok(n) = reader.read(&mut b) {
                if n == 0 {
                    break;
                }
                while p2.load(Ordering::Relaxed) > IN_FLIGHT {
                    std::thread::sleep(Duration::from_millis(1));
                }
                p2.fetch_add(n, Ordering::Relaxed);
                if out.send(Msg::Term { id, data: b[..n].to_vec() }).is_err() {
                    break;
                }
            }
            #[cfg(not(windows))]
            {
                let code = child.wait().map_or(1, |s| s.exit_code());
                let _ = out.send(Msg::TermExit { id, code });
            }
        });
        let (input, rx) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for b in rx {
                if writer.write_all(&b).and_then(|()| writer.flush()).is_err() {
                    return;
                }
            }
        });
        let title = match &link {
            Some(l) => format!("⇄ {}", l.host),
            None => Path::new(program).file_stem().unwrap_or_default().to_string_lossy().into(),
        };
        Ok(Self {
            id,
            parser: vt100::Parser::new_with_callbacks(
                nz(rows),
                nz(cols),
                SCROLLBACK,
                Events::default(),
            ),
            input,
            master: pair.master,
            killer,
            pending,
            size: (rows, cols),
            title,
            exited: false,
            fixed: None,
            selection: None,
        })
    }

    /// Programın çıktısını işler; içeriden panoya kopyalama istenmişse metni döndürür.
    pub fn feed(&mut self, data: &[u8]) -> Option<String> {
        self.parser.process(data);
        self.pending.fetch_sub(data.len(), Ordering::Relaxed);
        self.selection = None;
        let e = self.parser.callbacks_mut();
        let reply = std::mem::take(&mut e.reply);
        if let Some(t) = e.title.take()
            && !t.trim().is_empty()
        {
            self.title = t;
        }
        let clip = e.clipboard.take();
        if !reply.is_empty() {
            self.write(reply);
        }
        clip.map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// yont'un kendi satırını ekrana yazar; programa gitmez.
    pub fn note(&mut self, s: &str) {
        self.parser.process(s.as_bytes());
    }

    /// Ön plandaki süreçleri de kapsayarak zorla kapatır.
    pub fn force_kill(&mut self) {
        #[cfg(unix)]
        if let Some(g) = self.master.process_group_leader().filter(|g| *g > 1) {
            // SAFETY: yalnızca bu terminalin ön plan grubuna sinyal gönderir.
            unsafe {
                libc::killpg(g, libc::SIGKILL);
            }
        }
        let _ = self.killer.kill();
    }

    /// Programın soracağı yazı ve zemin rengini ayarlar.
    pub fn set_colors(&mut self, fg: ratatui::style::Color, bg: ratatui::style::Color) {
        let c = |c| if let ratatui::style::Color::Rgb(r, g, b) = c { (r, g, b) } else { (0, 0, 0) };
        self.parser.callbacks_mut().colors = [c(fg), c(bg)];
    }

    /// Terminalin aygıt yolu, ör. `/dev/pts/3`; Windows'ta yoktur.
    pub fn tty(&self) -> Option<std::path::PathBuf> {
        #[cfg(unix)]
        return self.master.tty_name();
        #[cfg(not(unix))]
        None
    }

    /// Ekranın içeriği.
    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Programa bayt gönderir.
    pub fn write(&self, b: Vec<u8>) {
        let _ = self.input.send(b);
    }

    /// Tuşu programa gönderir.
    pub fn key(&mut self, k: &KeyEvent) {
        self.parser.screen_mut().set_scrollback(0);
        self.selection = None;
        let b = encode_key(k, self.screen().application_cursor());
        if !b.is_empty() {
            self.write(b);
        }
    }

    /// Yapıştırma. Satır sonu programa `Enter` gibi gitmesin diye köşeli yapıştırma kullanılır.
    pub fn paste(&mut self, s: &str) {
        self.parser.screen_mut().set_scrollback(0);
        // Metnin içindeki kaçış dizisi yapıştırma kipini erken kapatamaz.
        let s = s.replace("\r\n", "\n").replace('\x1b', "");
        if self.screen().bracketed_paste() {
            self.write(format!("\x1b[200~{}\x1b[201~", s.replace('\n', "\r")).into_bytes());
        } else {
            self.write(s.replace('\n', "\r").into_bytes());
        }
    }

    /// Program çok satırlı yapıştırmayı tek parça kabul ediyor.
    pub fn accepts_multiline(&self) -> bool {
        self.screen().bracketed_paste()
    }

    /// Boyutu değiştirir ve programa bildirir.
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let (rows, cols) = (rows.max(1), cols.max(1));
        if self.size != (rows, cols) {
            self.size = (rows, cols);
            self.selection = None;
            self.parser.set_size(nz(rows), nz(cols));
            let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }

    /// Eski satırlarda gezinir.
    pub fn scroll(&mut self, up: bool, n: usize) {
        let s = self.parser.screen_mut();
        let cur = s.scrollback();
        s.set_scrollback(if up { cur + n } else { cur.saturating_sub(n) });
        self.selection = None;
    }

    /// Fare olayını programa iletir. Program fare istemiyorsa `false` döner.
    pub fn mouse(&mut self, kind: MouseEventKind, row: u16, col: u16, mods: KeyModifiers) -> bool {
        use vt100::{MouseProtocolEncoding as E, MouseProtocolMode as M};
        let s = self.screen();
        let mode = s.mouse_protocol_mode();
        let wheel = matches!(kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown);
        if mode == M::None {
            // Tam ekran programlarda (less, man) tekerlek ok tuşu olur.
            if wheel && s.alternate_screen() {
                let k = KeyEvent::from(if kind == MouseEventKind::ScrollUp {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                });
                let b = encode_key(&k, s.application_cursor()).repeat(3);
                self.write(b);
                return true;
            }
            return false;
        }
        let btn = |b| match b {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
        };
        let (mut code, up) = match kind {
            MouseEventKind::Down(b) => (btn(b), false),
            MouseEventKind::Up(b) if mode != M::Press => (btn(b), true),
            MouseEventKind::Drag(b) if matches!(mode, M::ButtonMotion | M::AnyMotion) => {
                (btn(b) + 32, false)
            }
            MouseEventKind::Moved if mode == M::AnyMotion => (35, false),
            MouseEventKind::ScrollUp => (64, false),
            MouseEventKind::ScrollDown => (65, false),
            _ => return true,
        };
        for (m, v) in
            [(KeyModifiers::SHIFT, 4), (KeyModifiers::ALT, 8), (KeyModifiers::CONTROL, 16)]
        {
            if mods.contains(m) {
                code += v;
            }
        }
        let b = if s.mouse_protocol_encoding() == E::Sgr {
            format!("\x1b[<{code};{};{}{}", col + 1, row + 1, if up { 'm' } else { 'M' })
                .into_bytes()
        } else {
            let c = if up { 3 } else { code };
            vec![
                0x1b,
                b'[',
                b'M',
                c as u8 + 32,
                (col + 33).min(255) as u8,
                (row + 33).min(255) as u8,
            ]
        };
        self.write(b);
        true
    }

    /// Fareyle seçilmiş metin.
    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let s = self.screen().contents_between(a.0, a.1, b.0, b.1 + 1);
        let s = s.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
        (!s.is_empty()).then_some(s)
    }
}

impl Drop for Terminal {
    /// Süreci kapatır.
    fn drop(&mut self) {
        let _ = self.killer.kill();
    }
}

/// Tuşu terminal dizisine çevirir; `app` uygulama imleç kipidir.
pub fn encode_key(k: &KeyEvent, app: bool) -> Vec<u8> {
    let m = k.modifiers;
    let (ctrl, alt, shift) = (
        m.contains(KeyModifiers::CONTROL),
        m.contains(KeyModifiers::ALT),
        m.contains(KeyModifiers::SHIFT),
    );
    let md = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    let csi = |c: char| {
        if md > 1 {
            format!("\x1b[1;{md}{c}")
        } else if app {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        }
    };
    let tilde = |n: u8| if md > 1 { format!("\x1b[{n};{md}~") } else { format!("\x1b[{n}~") };
    let esc = |s: &str| if alt { format!("\x1b{s}") } else { s.to_string() };
    let s = match k.code {
        KeyCode::Char(c) if ctrl => {
            let b = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                ' ' | '2' | '@' => 0,
                '[' | '3' => 27,
                '\\' | '4' => 28,
                ']' | '5' => 29,
                '^' | '6' => 30,
                '_' | '/' | '7' => 31,
                '8' => 127,
                _ => return c.to_string().into_bytes(),
            };
            esc(&(b as char).to_string())
        }
        KeyCode::Char(c) => esc(&c.to_string()),
        // Shift+Enter: AI araçlarında yeni satır anlamına gelir.
        KeyCode::Enter if shift || alt => "\x1b\r".into(),
        KeyCode::Enter => "\r".into(),
        KeyCode::Backspace if ctrl => "\x17".into(),
        KeyCode::Backspace => esc("\x7f"),
        KeyCode::Tab if shift => "\x1b[Z".into(),
        KeyCode::BackTab => "\x1b[Z".into(),
        KeyCode::Tab => esc("\t"),
        KeyCode::Esc => esc("\x1b"),
        KeyCode::Up => csi('A'),
        KeyCode::Down => csi('B'),
        KeyCode::Right => csi('C'),
        KeyCode::Left => csi('D'),
        KeyCode::Home => csi('H'),
        KeyCode::End => csi('F'),
        KeyCode::Insert => tilde(2),
        KeyCode::Delete => tilde(3),
        KeyCode::PageUp => tilde(5),
        KeyCode::PageDown => tilde(6),
        KeyCode::F(n @ 1..=4) => {
            let c = (b'P' + n - 1) as char;
            if md > 1 { format!("\x1b[1;{md}{c}") } else { format!("\x1bO{c}") }
        }
        KeyCode::F(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5]),
        _ => String::new(),
    };
    s.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Instant;

    /// Koşul sağlanana kadar çıktıyı işler.
    #[cfg(unix)]
    fn until(t: &mut Terminal, rx: &crate::TestRx, f: impl Fn(&Terminal) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Msg::Term { data, .. }) => {
                    t.feed(&data);
                }
                Ok(Msg::TermExit { .. }) => t.exited = true,
                _ => {}
            }
            if f(t) {
                return true;
            }
        }
        eprintln!("{}", t.screen().contents());
        false
    }

    /// Program çalışır, terminal sorularına yanıt alır.
    #[cfg(unix)]
    #[test]
    fn runs_and_answers_queries() {
        let (tx, rx) = crate::test_channel();
        let script = r#"printf 'merhaba ğ'; stty raw -echo; printf '\033[6n\033[c'; a=$(dd bs=1 count=16 2>/dev/null | tr '\033' E); stty sane; echo; echo "yanit:$a"; read x; echo "girdi:$x""#;
        let mut t =
            Terminal::spawn(1, "/bin/sh", &["-c", script], Path::new("/"), &[], (10, 60), tx)
                .unwrap();
        assert!(until(&mut t, &rx, |t| t.screen().contents().contains("yanit:E[1;10RE[?62;22c")));
        t.paste("şey\n");
        assert!(until(&mut t, &rx, |t| t.screen().contents().contains("girdi:şey") && t.exited));
        t.selection = Some(((0, 0), (0, 6)));
        assert_eq!(t.selected_text().unwrap(), "merhaba");
        t.resize(5, 20);
    }

    /// Tuşlar doğru terminal dizisine çevrilir.
    #[test]
    fn key_encoding() {
        let k = |c, m| encode_key(&KeyEvent::new(c, m), false);
        assert_eq!(k(KeyCode::Char('c'), KeyModifiers::CONTROL), [3]);
        assert_eq!(k(KeyCode::Left, KeyModifiers::CONTROL), b"\x1b[1;5D");
        assert_eq!(encode_key(&KeyEvent::from(KeyCode::Up), true), b"\x1bOA");
        assert_eq!(k(KeyCode::Char('ğ'), KeyModifiers::ALT), "\x1bğ".as_bytes());
        assert_eq!(k(KeyCode::F(5), KeyModifiers::NONE), b"\x1b[15~");
    }

    /// Base64'e çevrilen veri aynen geri gelir.
    #[test]
    fn base64_round_trip() {
        for s in ["", "a", "ab", "abc", "ığdır 🙂"] {
            assert_eq!(unbase64(base64(s.as_bytes()).as_bytes()).unwrap(), s.as_bytes());
        }
        assert_eq!(base64(b"ab"), "YWI=");
    }
}
