//! Gezinme: tanıma gitme, bağlantılar, bağlam grafı.

use super::overlay::{Item, Overlay, Picker};
use super::*;
use crate::lsp::Ask as Req2;
use crate::markdown::{self, Target};
use crate::text::words;
use crate::{f, s};

impl App {
    /// Grafın merkezindeki dosya; seçilmemişse açık dosya.
    pub fn graph_file(&self) -> Option<String> {
        self.graph_center.clone().or_else(|| {
            self.current_path().filter(|p| p.starts_with(&self.root)).map(|p| self.rel(&p))
        })
    }

    /// Dosyanın AI bağlamını hazırlar; `send` ise terminale yapıştırır, değilse kopyalar.
    pub(super) fn context(&mut self, file: &str, send: bool) {
        let again = file.to_string();
        if !self.need_graph(move |a| a.context(&again, send)) {
            return;
        }
        let s = self.graph.context(file, self.cfg.context_limit);
        let n = graph::tokens(&s);
        if !send {
            self.copy(&s);
            return self.say(
                Level::Good,
                f!(
                    "Bağlam kopyalandı: {file}, yaklaşık {n} token",
                    "Context copied: {file}, about {n} tokens"; file, n),
            );
        }
        if self.terms.is_empty() {
            self.copy(&s);
            self.open_terminal();
            return self.say(Level::Info, f!("Terminal açıldı. AI aracını başlat, sonra yeniden gönder. Bağlam panoda (~{n} token).", "Terminal opened. Start your AI tool, then send again. Context is on the clipboard (~{n} tokens)."; n));
        }
        let t = &mut self.terms[self.term];
        if !t.accepts_multiline() {
            self.copy(&s);
            return self.say(Level::Info, f!("Terminaldeki program toplu yapıştırmayı desteklemiyor. Bağlam panoda (~{n} token).", "The terminal program does not support bracketed paste. Context is on the clipboard (~{n} tokens)."; n));
        }
        t.paste(&s);
        self.term_open = true;
        self.focus = Focus::Terminal;
        self.say(
            Level::Good,
            f!(
                "Bağlam yapıştırıldı: {file}, yaklaşık {n} token",
                "Context pasted: {file}, about {n} tokens"; file, n),
        );
    }

    /// İmlecin altındaki sözcük.
    pub fn word(&mut self) -> Option<String> {
        let d = self.current_doc()?;
        let (a, b) = words::word_at(d.d.buffer.rope(), d.d.buffer.primary().head);
        (a != b).then(|| d.d.buffer.rope().slice(a..b).to_string())
    }

    /// Bulunulan yeri "geri dön" için saklar.
    pub fn remember(&mut self) {
        if let Some(d) = self.current_doc()
            && let Some(p) = d.d.path.clone()
        {
            let h = d.d.buffer.primary().head;
            self.back.push((p, h));
            if self.back.len() > 100 {
                self.back.remove(0);
            }
        }
    }

    /// Tanıma gider: önce bağlantı, sonra dil sunucusu, yoksa tahmin.
    pub fn goto_definition(&mut self) {
        let Some(d) = self.current_doc() else { return };
        let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
        if matches!(d.d.ext().as_str(), "md" | "markdown")
            && let Some(t) = markdown::link_at(&d.d.buffer.line(l), c)
        {
            return self.follow_link(&t);
        }
        if self.mod_definition(l, c) || self.lsp_ask(Req2::Definition, serde_json::Value::Null) {
            return;
        }
        self.guess_definition();
    }

    /// Mod ayarındaki sınıf ya da dosya adına gider: giriş noktası, mixin, erişim açma satırı.
    fn mod_definition(&mut self, line: usize, col: usize) -> bool {
        let Some(p) = self.current_path().filter(|p| crate::mods::is_config(p)) else {
            return false;
        };
        let Some(d) = self.current_doc() else { return false };
        let (text, row) = (d.d.buffer.text(), d.d.buffer.line(line));
        let class = match crate::mods::target(&p, &text, &row, col) {
            Some(crate::mods::Target::File(f)) => {
                self.remember();
                self.open(&f, None);
                return true;
            }
            Some(crate::mods::Target::Class(c)) => c,
            None => return false,
        };
        let root = crate::mods::root(&p, &self.root).unwrap_or_else(|| self.root.clone());
        if let Some(f) = crate::mods::class_file(&root, &class) {
            self.remember();
            self.open(&f, None);
            return true;
        }
        // Minecraft'ın ve kütüphanelerin sınıflarını Java sunucusu bilir.
        let near = |c: &&mut lsp::Client| c.name == "jdtls" && c.loaded && p.starts_with(&c.root);
        match self.lsp.values_mut().find(near) {
            Some(c) => c.ask_class(&class),
            None => self.say(
                Level::Info,
                f!("{class} bu projede yok; kütüphanede aramak için önce bir Java dosyası aç", "{class} is not in this project; open a Java file first to search the libraries"; class),
            ),
        }
        true
    }

    /// Sunucu yoksa graftaki tanımlardan bulur.
    pub(super) fn guess_definition(&mut self) {
        let Some(w) = self.word() else { return };
        if !self.need_graph(App::guess_definition) {
            return;
        }
        let v: Vec<(String, usize, String)> = self
            .graph
            .facts
            .iter()
            .flat_map(|(f, x)| {
                x.symbols
                    .iter()
                    .filter(|s| *s.name == *w)
                    .map(move |s| (f.clone(), s.line as usize, s.sig.to_string()))
            })
            .collect();
        match v.as_slice() {
            [] => self.say(
                Level::Info,
                f!("\"{w}\" için tanım bulunamadı", "No definition found for \"{w}\""; w),
            ),
            [(f, l, _)] => {
                self.remember();
                let p = self.root.join(f);
                self.open(&p, Some((*l, 0)));
            }
            many => {
                let items = many
                    .iter()
                    .map(|(f, l, s)| {
                        Item::new(
                            format!("{f}:{}", l + 1),
                            s.clone(),
                            Act::Open(self.root.join(f), Some((*l, 0))),
                        )
                    })
                    .collect();
                self.overlay = Some(Overlay::Pick(Picker::list(
                    &f!("{w} tanımları", "Definitions of {w}"; w),
                    items,
                )));
            }
        }
    }

    /// Bağlantının gösterdiği dosyayı, başlığı ya da adresi açar.
    pub fn follow_link(&mut self, t: &Target) {
        if let Target::Url(u) = t {
            return self.open_url(u);
        }
        let from = self.current_path().map(|p| self.rel(&p)).unwrap_or_default();
        let (file, heading) = match t {
            Target::Wiki { file, heading } | Target::Path { file, heading } => (file, heading),
            Target::Url(_) => return,
        };
        let hit = markdown::resolve(t, &from, &self.files)
            .map(|f| self.root.join(f))
            .or_else(|| if file.is_empty() { self.current_path() } else { None })
            // Açılışta dosya listesi daha gelmemiş olabilir; var olan dosya yok sayılmaz.
            .or_else(|| {
                let p = self.root.join(&from).parent()?.join(file);
                p.is_file().then_some(p)
            });
        match hit {
            Some(p) => {
                self.remember();
                // Önizlemeden açılan dosya da aynı kipte görünür.
                let mode = self.tab().map_or(PeekMode::Off, Tab::peek);
                let opened = self.open(&p, None);
                let id = self.current().filter(|_| opened);
                let keep = mode != PeekMode::Off
                    && id.and_then(|i| self.doc(i)).is_some_and(Doc::previews);
                let pane = &mut self.panes[self.pane];
                if keep && let Some(Tab::Doc { peek, .. }) = pane.tabs.get_mut(pane.active) {
                    peek.mode = mode;
                }
                if let Some(id) = id
                    && let Some(h) = heading
                    && let Some(d) = self.doc_mut(id)
                {
                    let text = d.d.buffer.text();
                    let anchor =
                        [format!("id=\"{h}\""), format!("id='{h}'"), format!("name=\"{h}\"")];
                    match markdown::heading_line(&text, h)
                        .or_else(|| text.lines().position(|l| anchor.iter().any(|a| l.contains(a))))
                    {
                        Some(l) => {
                            let at = d.d.buffer.pos_at(l, 0);
                            d.d.buffer.set_caret(at, false);
                            let pane = &mut self.panes[self.pane];
                            if let Some(Tab::Doc { peek, .. }) = pane.tabs.get_mut(pane.active) {
                                peek.want = Some(l);
                            }
                        }
                        None => self.say(
                            Level::Info,
                            f!("\"{h}\" başlığı bulunamadı", "Heading \"{h}\" not found"; h),
                        ),
                    }
                }
            }
            None => {
                // Olmayan not, bağlantının bulunduğu klasörde oluşturulur.
                let name = if file.rsplit('/').next().is_some_and(|n| n.contains('.')) {
                    file.clone()
                } else {
                    format!("{file}.md")
                };
                let dir =
                    self.root.join(&from).parent().map_or(self.root.clone(), Path::to_path_buf);
                self.confirm(
                    f!("{name} yok. Oluşturulsun mu?", "{name} does not exist. Create it?"; name),
                    vec![
                        (s!("Oluştur", "Create"), Act::Open(dir.join(name), None)),
                        (s!("Vazgeç", "Cancel"), Act::None),
                    ],
                );
            }
        }
    }

    /// Adresi tarayıcıda açar; yalnızca bilinen türlere izin verir.
    pub fn open_url(&mut self, u: &str) {
        if !u.starts_with("http://") && !u.starts_with("https://") && !u.starts_with("mailto:") {
            return self.say(
                Level::Info,
                f!("Bu adres türü açılmıyor: {u}", "This kind of address cannot be opened: {u}"; u),
            );
        }
        let r = launch(std::ffi::OsStr::new(u));
        match r {
            Ok(()) => {
                self.say(
                    Level::Info,
                    f!("Tarayıcıda açılıyor: {u}", "Opening in the browser: {u}"; u),
                );
            }
            Err(_) => {
                self.copy(u);
                self.say(
                    Level::Info,
                    f!(
                        "Tarayıcı açılamadı, adres kopyalandı: {u}",
                        "Could not open a browser, address copied: {u}"; u),
                );
            }
        }
    }

    /// Satır ve sütuna gider; ikisi de birden başlar.
    pub fn goto_line(&mut self, l: usize, c: usize) {
        self.remember();
        if let Some(d) = self.current_doc() {
            let p = d.d.buffer.pos_at(l.saturating_sub(1), c.saturating_sub(1));
            d.d.buffer.set_caret(p, false);
            self.panes[self.pane].follow = true;
            self.focus = Focus::Editor;
        }
    }
}

/// Adresi veya dosyayı sistemin varsayılan programında açar.
pub fn launch(what: &std::ffi::OsStr) -> std::io::Result<()> {
    // Testler gerçek masaüstünde tarayıcı ya da program açmaz.
    if cfg!(test) {
        return Ok(());
    }
    let cmd = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "android") {
        "termux-open"
    } else {
        "xdg-open"
    };
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(cmd)
        .arg(what)
        .stdin(null())
        .stdout(null())
        .stderr(null())
        .spawn()?;
    std::thread::spawn(move || c.wait());
    Ok(())
}
