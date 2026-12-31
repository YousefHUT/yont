//! Dil sunucusuyla konuşma: açma, istekler ve gelen olaylar.

use super::overlay::{Item, Overlay, Picker};
use super::*;
use crate::lsp::{Ask as Req2, Event, Pos};
use crate::markdown;
use crate::{f, s};

impl App {
    /// Dosyanın sunucusu: (anahtar, dil, komut, proje kökü).
    pub fn lsp_key(&self, p: &Path) -> Option<(String, String, Vec<String>, PathBuf)> {
        // Kütüphane kaynağında, onu veren sunucuyla gezilir.
        let server = self.lsp.iter().find(|(_, c)| c.name == "jdtls");
        if let Some((k, c)) = server.filter(|_| crate::java::library_uri(p).is_some()) {
            return Some((k.clone(), "java".into(), c.cmd.clone(), c.root.clone()));
        }
        let ext = crate::document::ext_of(p);
        let f = crate::servers::find(&ext, p, &self.root, &self.cfg.servers)?;
        let (lang, cmd) = (f.lang, f.cmd);
        /// Proje kökünü tanıtan dosyalar.
        const MARK: &[&str] = &[
            "Cargo.toml",
            "package.json",
            "tsconfig.json",
            "pyproject.toml",
            "go.mod",
            "compile_commands.json",
            "composer.json",
            "Gemfile",
            "pom.xml",
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ];
        // En üstteki proje işareti alınır; çalışma alanı tek sunucuyla açılır.
        let dir = p
            .ancestors()
            .skip(1)
            .take_while(|a| a.starts_with(&self.root))
            .filter(|a| MARK.iter().any(|m| a.join(m).is_file()))
            .last()
            // Java sunucusu klasördeki bütün projeleri içe aktarır; tek dosyada yalnızca yanına bakar.
            .or_else(|| p.parent().filter(|_| ext == "java"))
            .unwrap_or(&self.root)
            .to_path_buf();
        // Godot tek projeyi açar; iç içe projelerde dosyanınki seçilir.
        let dir = crate::godot::project(p, &self.root).filter(|_| ext == "gd").unwrap_or(dir);
        Some((format!("{}@{}", cmd.join(" "), dir.display()), lang, cmd, dir))
    }

    /// Belgeyi dil sunucusuna bildirir; gerekirse sunucuyu başlatır.
    pub fn lsp_open(&mut self, id: u64) {
        let Some(p) = self
            .doc(id)
            .and_then(|d| d.d.path.clone())
            .filter(|p| !self.empty && !self.asleep && p.starts_with(&self.root))
        else {
            return;
        };
        let Some((key, lang, cmd, dir)) = self.lsp_key(&p) else { return };
        match self.state.trusted.get(&self.root) {
            Some(true) => {}
            Some(false) => return,
            None => {
                // Komut tam yol olabilir; soruda yalnızca programın adı yazar.
                let name = Path::new(&cmd[0]).file_name().unwrap_or_default().to_string_lossy();
                if self.overlay.is_none() {
                    self.confirm(
                        f!("Bu klasöre güveniyor musun?\n{}\n\n{} çalışırsa tamamlama ve hata gösterme açılır, ama\nprojedeki derleme betiklerini çalıştırabilir.", "Do you trust this folder?\n{}\n\n{} adds completion and error checking, but it\ncan run build scripts from the project.", self.root.display(), name),
                        vec![(s!("Güveniyorum", "I trust it"), Act::Trust(true)), (s!("Hayır", "No"), Act::Trust(false)), (s!("Sonra sor", "Ask later"), Act::None)],
                    );
                }
                return;
            }
        }
        if !self.lsp.contains_key(&key) {
            if self.lsp_fails.get(&key).is_some_and(|n| *n >= 3) {
                return;
            }
            let cid = self.id();
            // Buraya yalnızca güvenilen klasörde gelinir.
            let py = self.python_path().filter(|_| lang == "python");
            let ext = crate::document::ext_of(&p);
            let found = crate::servers::find(&ext, &p, &self.root, &self.cfg.servers);
            let godot = found.as_ref().is_some_and(|f| {
                f.place != crate::servers::Place::Config
                    && f.server.is_some_and(|s| s.name == "godot")
            });
            let setup =
                found.and_then(|f| Some(f.server?.setup(self.state.schemas, f.place, &dir)));
            let mut setup = setup.unwrap_or_default();
            if godot {
                let Some(l) = self.godot_link(&dir) else { return };
                setup.link = Some(l);
            }
            match lsp::Client::start(cid, &cmd, &dir, py.as_deref(), setup, self.tx.clone()) {
                Ok(c) => {
                    self.lsp.insert(key.clone(), c);
                }
                Err(e) => {
                    self.lsp_fails.insert(key, 3);
                    return self.say(
                        Level::Bad,
                        f!("{} başlatılamadı: {e}", "Could not start {}: {e}", cmd[0]; e),
                    );
                }
            }
        }
        let Some(d) = self.docs.iter_mut().find(|d| d.d.id == id) else { return };
        d.lsp_at = d.d.buffer.version();
        self.lsp.get_mut(&key).unwrap().open(&p, &lang, &d.d.buffer.text());
    }

    /// Açık belgenin dil sunucusu.
    pub fn client(&mut self) -> Option<&mut lsp::Client> {
        let p = self.current_path()?;
        let k = self.lsp_key(&p)?.0;
        self.lsp.get_mut(&k)
    }

    /// Sunucu hazır ve bu isteği destekliyor.
    pub(super) fn lsp_has(&mut self, a: Req2) -> bool {
        self.client().is_some_and(|c| c.ready && c.supports(a))
    }

    /// Yazma durunca değişen metinleri sunucuya gönderir; `force` beklemez.
    pub fn lsp_flush(&mut self, force: bool) {
        let now = Instant::now();
        let mut v = Vec::new();
        for d in &mut self.docs {
            let ver = d.d.buffer.version();
            if d.lsp_at != 0
                && d.lsp_at != ver
                && (force || d.edited + Duration::from_millis(150) <= now)
            {
                d.lsp_at = ver;
                v.extend(d.d.path.clone().map(|p| (p, d.d.buffer.text())));
            }
        }
        for (p, t) in v {
            if let Some(k) = self.lsp_key(&p)
                && let Some(c) = self.lsp.get_mut(&k.0)
            {
                c.change(&p, &t);
            }
        }
    }

    /// İmlecin yeri için sunucuya istek gönderir; gönderemezse `false`.
    pub(super) fn lsp_ask(&mut self, a: Req2, arg: serde_json::Value) -> bool {
        if !self.lsp_has(a) {
            return false;
        }
        self.lsp_flush(true);
        let Some(d) = self.current_doc() else { return false };
        let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
        let at = Pos { line: l, utf16: lsp::to_utf16(&d.d.buffer.line(l), c) };
        let Some(p) = d.d.path.clone() else { return false };
        if let Some(c) = self.client() {
            c.ask(a, &p, at, arg);
        }
        true
    }

    /// Dil sunucusundan özet ister; sunucu yoksa `false`.
    pub fn ask_symbols(&mut self) -> bool {
        self.lsp_ask(Req2::Symbols, serde_json::Value::Null)
    }

    /// Sunucudan gelen mesajı işler; kapandıysa yeniden başlatmayı dener.
    pub fn lsp_msg(&mut self, id: u64, m: Option<serde_json::Value>) {
        let Some(key) = self.lsp.iter().find(|(_, c)| c.id == id).map(|(k, _)| k.clone()) else {
            return;
        };
        let Some(m) = m else {
            // Sunucu kapandı: en fazla 3 kez yeniden başlatılır.
            let c = self.lsp.remove(&key).unwrap();
            self.lsp_busy = None;
            // Kullanıcı Godot'u kapattı ya da kapıyı başka bir program kullanıyor: çökme sayılmaz.
            if c.link.is_some_and(|l| l.shared) {
                self.godot_other = !c.ready;
                drop(c);
                return self.lsp_reopen();
            }
            if !c.ready {
                // Hiç açılamayan sunucuyu yeniden denemek sonucu değiştirmez.
                self.lsp_fails.insert(key, 3);
                // Hata çıktısı ayrı akıştan gelir; son satırın okunması beklenir.
                std::thread::sleep(Duration::from_millis(20));
                let m = c.failure();
                self.lsp_error = Some(m.clone());
                return self.say(Level::Bad, m);
            }
            let n = self.lsp_fails.entry(key).or_default();
            *n += 1;
            let n = *n;
            if n >= 3 {
                return self.say(
                    Level::Bad,
                    f!(
                        "{} 3 kez kapandı, yeniden başlatılmayacak",
                        "{} stopped 3 times and will not be restarted",
                        c.name
                    ),
                );
            }
            return self.lsp_reopen();
        };
        let shared = self.lsp[&key].link.is_some_and(|l| l.shared);
        for e in self.lsp.get_mut(&key).unwrap().handle(m) {
            if matches!(e, Event::Elsewhere) {
                if shared {
                    self.godot_other = true;
                    self.lsp.remove(&key);
                    return self.lsp_reopen();
                }
                continue;
            }
            self.lsp_event(e);
        }
    }

    /// Açık dosyaları yeniden sunucularına bildirir; kapalı sunucular başlar.
    pub fn lsp_reopen(&mut self) {
        for id in self.docs.iter().map(|d| d.d.id).collect::<Vec<_>>() {
            self.lsp_open(id);
        }
    }

    /// Sunucu olayını arayüze uygular.
    fn lsp_event(&mut self, e: Event) {
        match e {
            // Özet, artık sunucudan alınabilir.
            Event::Ready => self.docs.iter_mut().for_each(|d| d.outline_at = u64::MAX),
            Event::Symbols(p, v) => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(&p))
                    && !v.is_empty()
                {
                    d.outline = v;
                }
            }
            Event::Busy(s) => self.lsp_busy = s,
            // Bağlantıyı yöneten yer zaten ilgilendi.
            Event::Elsewhere => {}
            Event::Loaded => self.java_loaded(),
            Event::Trouble(m) => {
                let first = m.lines().next().unwrap_or("").chars().take(200).collect::<String>();
                self.say(Level::Bad, first);
            }
            Event::DebugPort(p) => self.java_attach(p),
            Event::Diagnostics(p, v) => {
                if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(&p)) {
                    d.diags = v.clone();
                }
                if v.is_empty() {
                    self.problems.remove(&p);
                } else {
                    self.problems.insert(p, v);
                }
            }
            Event::Completion(v) => self.show_completion(v),
            Event::Hover(s) => {
                let s = s.trim();
                if s.is_empty() {
                    self.say(Level::Info, s!("Burada açıklama yok", "No info here"));
                } else {
                    self.hover = Some(
                        s.lines()
                            .filter(|l| markdown::fence(l).is_none())
                            .map(String::from)
                            .collect(),
                    );
                }
            }
            Event::Locations(Req2::Definition, v) => match v.as_slice() {
                [] => self.guess_definition(),
                [l, ..] => {
                    self.debug_library(&l.path.clone());
                    self.remember();
                    self.open_at(&l.path.clone(), l.start);
                }
            },
            Event::Locations(_, v) => {
                if v.is_empty() {
                    return self.say(Level::Info, s!("Kullanım bulunamadı", "No uses found"));
                }
                let mut cache: HashMap<PathBuf, Vec<String>> = HashMap::new();
                let items = v
                    .into_iter()
                    .map(|l| {
                        let lines = cache.entry(l.path.clone()).or_insert_with(|| {
                            std::fs::read(&l.path)
                                .map(|b| {
                                    String::from_utf8_lossy(&b).lines().map(String::from).collect()
                                })
                                .unwrap_or_default()
                        });
                        let text = lines.get(l.start.line).cloned().unwrap_or_default();
                        let c = lsp::from_utf16(&text, l.start.utf16);
                        Item::new(
                            format!("{}:{}", self.rel(&l.path), l.start.line + 1),
                            text.trim().to_string(),
                            Act::Open(l.path, Some((l.start.line, c))),
                        )
                    })
                    .collect();
                self.overlay =
                    Some(Overlay::Pick(Picker::list(s!("Kullanımlar", "Usages"), items)));
            }
            Event::Edits(a, files) => {
                let (mut n, mut failed) = (0, 0);
                let k = files.len();
                for (p, v) in files {
                    match self.apply_edits(&p, &v) {
                        true => n += v.len(),
                        false => failed += 1,
                    }
                }
                self.edited();
                match a {
                    _ if failed > 0 => self.say(
                        Level::Bad,
                        f!("{failed} dosya değiştirilemedi", "{failed} files could not be changed"; failed),
                    ),
                    Req2::Format => self.say(
                        Level::Good,
                        if n > 0 {
                            s!("Yapı düzeltildi", "Structure fixed")
                        } else {
                            s!("Yapı zaten düzgün", "Structure is already tidy")
                        },
                    ),
                    _ => self.say(
                        Level::Good,
                        f!("{k} dosyada {n} yer değişti", "{n} changes in {k} files"; n, k),
                    ),
                }
            }
            Event::Failed(Req2::Completion | Req2::Hover | Req2::Init | Req2::Symbols, _) => {}
            Event::Failed(_, m) => self.say(Level::Bad, m),
        }
    }

    /// Dosyayı açıp sunucunun verdiği konuma gider.
    fn open_at(&mut self, p: &Path, at: Pos) {
        if self.open(p, None)
            && let Some(d) = self.current_doc()
        {
            // Kütüphanenin kaynağı yalnızca okunur.
            d.d.read_only |= p.starts_with(crate::java::library_dir());
            let l = at.line.min(d.d.buffer.len_lines() - 1);
            let c = lsp::from_utf16(&d.d.buffer.line(l), at.utf16);
            let pos = d.d.buffer.pos_at(l, c);
            d.d.buffer.set_caret(pos, false);
        }
    }

    /// Sunucunun düzenlemelerini açık belgeye ya da diske uygular.
    fn apply_edits(&mut self, p: &Path, v: &[lsp::TextEdit]) -> bool {
        let apply = |b: &mut Buffer| {
            let edits = v.iter().map(|e| (lsp_range(b, e.start, e.end), e.text.clone())).collect();
            b.replace_many(edits);
        };
        if let Some(d) = self.docs.iter_mut().find(|d| d.d.path.as_deref() == Some(p)) {
            apply(&mut d.d.buffer);
            return true;
        }
        let Ok(mut d) = Document::open(0, p, &self.cfg) else { return false };
        apply(&mut d.buffer);
        self.mark_own(p);
        d.save(false).is_ok()
    }
}

/// Sunucunun UTF-16 konumlarını metindeki aralığa çevirir.
pub(super) fn lsp_range(b: &Buffer, s: Pos, e: Pos) -> Range<usize> {
    let at = |p: Pos| {
        if p.line >= b.len_lines() {
            return b.rope().len_chars();
        }
        b.pos_at(p.line, lsp::from_utf16(&b.line(p.line), p.utf16))
    };
    let s = at(s);
    s..at(e).max(s)
}
