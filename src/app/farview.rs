//! Uzakta çalışan yont'un alanı: üstte alanlar çubuğu, altında uzaktaki ekran. Tuşlar ve fare oraya gider.

use super::view::{fill, put};
use super::*;
use crate::remote::{self, Fail, Ready};
use crossterm::event::{Event, KeyEventKind, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer as Cells;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Uzaktaki yont'un penceresi.
pub struct View {
    /// Sunucu.
    host: String,
    /// Uzaktaki klasör.
    dir: String,
    /// Uzaktaki programın yolu.
    bin: String,
    /// Ekranı taşıyan `ssh` süreci; bağlantı yokken `None`.
    term: Option<Terminal>,
    /// Bağlantı yokken yazılan açıklama.
    note: String,
    /// Oturum açma bir kez soruldu.
    asked: bool,
}

impl App {
    /// Uzaktaki yont hazır değilse neyin nereye kopyalanacağını sorar, sonra alanı açar.
    pub(super) fn ssh_run(&mut self, host: String, dir: String) {
        let h = host.clone();
        self.say(Level::Info, f!("{host} denetleniyor…", "Checking {host}…"; host));
        self.job(
            move || remote::ready(&h),
            move |a, r| {
                let how = match r {
                    Ok(Ready::Yes(bin)) => return a.ssh_view(host, dir, bin),
                    Ok(how) => how,
                    Err(e) => return a.ssh_fallback(host, dir, &e),
                };
                a.ssh_ask_copy(host, dir, how, "");
            },
        );
    }

    /// Neyin nereye kopyalanacağını sorar; `why` önceki denemenin neden olmadığıdır.
    fn ssh_ask_copy(&mut self, host: String, dir: String, how: Ready, why: &str) {
        let what = match &how {
            Ready::Download(n) => {
                f!("GitHub yayınından indirilir: {n}", "Downloaded from the GitHub release: {n}"; n)
            }
            Ready::Copy(mb) => {
                f!("Bu bilgisayardaki yont kopyalanır ({mb} MB).", "The Yont on this computer is copied ({mb} MB)."; mb)
            }
            Ready::Yes(_) => String::new(),
        };
        let text = f!(
            "{host} üzerine yont kopyalansın mı?\n~/.cache/yont/bin\n{what}",
            "Copy Yont to {host}?\n~/.cache/yont/bin\n{what}"; host, what);
        let text = if why.is_empty() { text } else { format!("{why}\n\n{text}") };
        self.toast = None;
        self.confirm(
            text,
            vec![
                (s!("Kopyala", "Copy"), Act::SshInstall(host, dir, how)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// yont'u uzağa kopyalar; orada ayar yoksa buradakini de götürür.
    pub fn ssh_install(&mut self, host: String, dir: String, how: Ready) {
        let (h, mine) = (host.clone(), matches!(how, Ready::Copy(_)));
        self.say(
            Level::Info,
            f!("yont {host} üzerine kopyalanıyor…", "Copying Yont to {host}…"; host),
        );
        let text = self.settings_text();
        self.job(
            move || {
                let r = remote::install(&h, &how);
                if r.is_ok() {
                    remote::send_settings(&h, &text);
                }
                r
            },
            move |a, r| match r {
                Ok(bin) => a.ssh_view(host, dir, bin),
                // Burada derlenen yont eski bir sistemde açılmayabilir; yayındaki her dağıtımda çalışır.
                Err(e) => match remote::published(&host).filter(|_| mine) {
                    Some(how) => a.ssh_ask_copy(host, dir, how, &e),
                    None => a.ssh_fallback(host, dir, &e),
                },
            },
        );
    }

    /// Menüden seçilen tema ve dil de içinde olan ayar metni. Kabuğun yolu uzakta geçerli olmayabilir.
    fn settings_text(&self) -> String {
        use crate::config::{TEMPLATE, TEMPLATE_EN, set_key};
        let own = std::fs::read_to_string(crate::config::config_path());
        let t = own
            .unwrap_or_else(|_| if crate::lang::en() { TEMPLATE_EN } else { TEMPLATE }.to_string());
        let q = |s: &str| toml::Value::String(s.into()).to_string();
        let lang = self.state.lang.clone().unwrap_or_else(|| self.cfg.language.clone());
        let lang =
            if lang == "auto" { crate::lang::ALL[crate::lang::get()].0.into() } else { lang };
        let t = set_key(&t, &["theme", "tema"], Some(&q(self.theme.id)));
        let t = set_key(&t, &["language", "dil"], Some(&q(&lang)));
        let t = set_key(&t, &["minimap"], Some(&self.minimap.to_string()));
        let t = set_key(&t, &["vim"], Some(&self.vim_on().to_string()));
        set_key(&t, &["shell", "kabuk"], None)
    }

    /// Uzaktaki yont için çalışma alanı ister.
    fn ssh_view(&mut self, host: String, dir: String, bin: String) {
        self.toast = None;
        self.request = Some(SpaceReq::View(host, dir, bin));
    }

    /// Yeni açılan alanı uzaktaki yont'un penceresi yapar.
    pub(super) fn view_open(&mut self, host: String, dir: String, bin: String) {
        if self.far.view.is_none() {
            let (term, note) = (None, String::new());
            self.far.view = Some(View { host, dir, bin, term, note, asked: false });
            self.view_start();
        }
    }

    /// Uzaktaki ekrana bağlanır.
    fn view_start(&mut self) {
        let id = self.id();
        let (w, h) = self.size;
        let size = (h.saturating_sub(1).max(1), w.max(1));
        let (theme, tx, home) = (self.theme, self.tx.clone(), crate::config::home());
        let Some(v) = &mut self.far.view else { return };
        let args = remote::view(&v.host, &v.bin, &v.dir);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        v.note.clear();
        match Terminal::spawn(id, "ssh", &args, &home, &[], size, tx) {
            Ok(mut t) => {
                t.set_colors(theme.fg, theme.bg);
                v.term = Some(t);
            }
            Err(e) => v.note = e,
        }
    }

    /// Uzaktaki ekranın verisi; bu alana ait değilse `false`.
    pub(super) fn view_feed(&mut self, id: u64, data: &[u8]) -> bool {
        let Some(t) = self.far.view.as_mut().and_then(|v| v.term.as_mut()).filter(|t| t.id == id)
        else {
            return false;
        };
        if let Some(c) = t.feed(data) {
            self.copy(&c);
        }
        true
    }

    /// `ssh` bitti: yont kapandıysa alan da kapanır, bağlantı koptuysa yeniden denenir.
    pub(super) fn view_exit(&mut self, id: u64, code: u32) -> bool {
        let Some(v) =
            self.far.view.as_mut().filter(|v| v.term.as_ref().is_some_and(|t| t.id == id))
        else {
            return false;
        };
        v.term = None;
        match code {
            0 => self.close = true,
            // 255, `ssh`'ın kendi hatasıdır; ötekiler uzaktaki programındır.
            255 => {
                v.note = s!(
                    "Bağlantı koptu. Uzaktaki yont açık; bağlantı gelince aynı yerden sürecek.",
                    "Connection lost. The remote Yont is still open and continues when it returns."
                )
                .into();
                self.view_retry(false);
            }
            c => {
                v.note = f!("Uzaktaki yont başlatılamadı ({c})", "Could not start the remote Yont ({c})"; c);
            }
        }
        true
    }

    /// Bağlantıyı arka planda yeniden dener; kurulunca ekran geri gelir.
    fn view_retry(&mut self, soon: bool) {
        let Some(h) = self.far.view.as_ref().filter(|v| v.term.is_none()).map(|v| v.host.clone())
        else {
            return;
        };
        self.job(
            move || {
                std::thread::sleep(Duration::from_secs(if soon { 0 } else { 3 }));
                remote::connect(&h)
            },
            |a, r| {
                let Some(v) = a.far.view.as_mut().filter(|v| v.term.is_none()) else { return };
                let h = v.host.clone();
                match r {
                    Ok(_) => {
                        v.asked = false;
                        a.view_start();
                    }
                    Err(Fail::Ask) if !v.asked => {
                        v.asked = true;
                        let text = f!("{h} yeniden oturum açmanı istiyor.", "{h} asks you to sign in again."; h);
                        a.confirm(
                            text,
                            vec![
                                (s!("Bağlan", "Connect"), Act::SshLogin(h)),
                                (s!("Sonra", "Later"), Act::None),
                            ],
                        );
                    }
                    // Yanıtlanmamış soru varken yeniden denemek yalnızca yeni hata üretir.
                    Err(Fail::Ask) => {}
                    Err(_) => a.view_retry(false),
                }
            },
        );
    }

    /// Oturum açıldı; uzaktaki ekrana dönülür.
    pub(super) fn view_login(&mut self) {
        if let Some(v) = &mut self.far.view {
            v.asked = false;
        }
        self.view_retry(true);
    }

    /// Alan kapatılırken uzaktaki yont'a ne olacağını sorar.
    pub(super) fn view_ask_close(&mut self) -> bool {
        let Some(v) = &self.far.view else { return false };
        let h = v.host.clone();
        let text = f!(
            "{h} üzerindeki yont kapatılsın mı?\nAçık kalırsa sonra aynı yerden sürdürürsün.",
            "Close the Yont on {h} too?\nIf it stays open you can continue from the same place."; h);
        self.confirm(
            text,
            vec![
                (s!("Açık kalsın", "Keep it open"), Act::ViewClose(false)),
                (s!("Onu da kapat", "Close it too"), Act::ViewClose(true)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
        true
    }

    /// Alanı kapatır; `stop` ise uzaktaki yont da kapanır.
    pub fn view_close(&mut self, stop: bool) {
        if let Some(v) = self.far.view.take()
            && stop
        {
            std::thread::spawn(move || remote::stop(&v.host, &v.bin, &v.dir));
        }
        self.close = true;
    }

    /// Klavye, fare ve yapıştırma uzaktaki ekrana gider. Üst çubuk ve açık kutu bu bilgisayarındır.
    pub(super) fn view_input(&mut self, e: &Event) -> bool {
        // Oturum açma terminali ve kutular olağan yoldan işlenir.
        if self.far.view.is_none() || self.overlay.is_some() || !self.terms.is_empty() {
            return false;
        }
        let many = self.spaces.len() > 1;
        let next = |k: &_, a: &App| many && a.keys.lookup(k) == Some(Command::NextWorkspace);
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if next(k, self) {
                    self.run(Command::NextWorkspace);
                } else if let Some(t) = self.view_term() {
                    t.key(k);
                } else if k.code == crossterm::event::KeyCode::Enter {
                    self.view_retry(true);
                }
            }
            Event::Paste(s) => {
                if let Some(t) = self.view_term() {
                    t.paste(s);
                }
            }
            Event::Mouse(m) => return self.view_mouse(*m),
            _ => return false,
        }
        true
    }

    /// Uzaktaki ekranın terminali.
    fn view_term(&mut self) -> Option<&mut Terminal> {
        self.far.view.as_mut()?.term.as_mut()
    }

    /// Fareyi uzağa iletir; üst çubuktaysa `false`.
    fn view_mouse(&mut self, m: MouseEvent) -> bool {
        self.mouse = Some((m.column, m.row));
        if m.row == 0 {
            // Sürükleme ve bırakma çubukta bitse de uzaktaki yont düğmenin kalktığını bilmeli.
            if !matches!(m.kind, MouseEventKind::Up(_) | MouseEventKind::Drag(_)) {
                return false;
            }
        }
        let row = m.row.saturating_sub(1);
        if let Some(t) = self.view_term() {
            t.mouse(m.kind, row, m.column, m.modifiers);
        }
        // Yalnızca fare gezdi; ekran uzaktan veri gelince çizilir.
        self.redraw = !matches!(m.kind, MouseEventKind::Moved);
        true
    }

    /// Alanı çizer; imlecin yerini döndürür.
    pub(super) fn draw_view(&mut self, c: &mut Cells, area: Rect) -> Option<(u16, u16)> {
        let t = self.theme;
        let bar = Rect { height: 1, ..area };
        fill(c, bar, Style::new().bg(t.deep));
        let mut x = area.x;
        for (id, name, _) in self.spaces.clone() {
            let on = id == self.space;
            let st = if on {
                Style::new().bg(t.raised).fg(t.accent).add_modifier(Modifier::BOLD)
            } else {
                Style::new().bg(t.deep).fg(t.sub)
            };
            let w = put(c, x, 0, area.right().saturating_sub(x + 4), &format!(" {name} "), st);
            if w > 0 && !on {
                self.hits.push((Rect { x, width: w, ..bar }, Hit::Act(Act::SwitchSpace(id))));
            }
            x += w;
            if on {
                let b = Rect { x, width: 3, ..bar }.intersection(bar);
                put(c, x, 0, b.width, " × ", st.fg(t.dim).remove_modifier(Modifier::BOLD));
                self.hits.push((b, Hit::Act(Act::CloseSpace(id))));
                x += b.width;
            }
        }
        if self.spaces.len() > 1 {
            let k = self.keys.label(Command::NextWorkspace);
            let hint = f!(" {k} sonraki alan ", " {k} next workspace "; k);
            let w = hint.width() as u16;
            if x + w < area.right() {
                put(c, area.right() - w, 0, w, &hint, Style::new().bg(t.deep).fg(t.faint));
            }
        }
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        let v = self.far.view.as_mut()?;
        if let Some(term) = &mut v.term {
            term.resize(body.height, body.width);
            return super::view::draw_screen(c, body, term, &t, t.bg);
        }
        fill(c, body, Style::new().bg(t.bg));
        let y = body.y + body.height / 2;
        for (i, (s, col)) in
            [(v.note.as_str(), t.yellow), (s!("Enter yeniden dener", "Enter tries again"), t.dim)]
                .into_iter()
                .enumerate()
        {
            let w = (s.width() as u16).min(body.width);
            let x = body.x + (body.width - w) / 2;
            put(c, x, y + i as u16, w, s, Style::new().bg(t.bg).fg(col));
        }
        None
    }
}
