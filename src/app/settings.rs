//! Ayarlar penceresi: solda bölümler, sağda ayarlar; değişiklik hemen uygulanır ve ayar dosyasına yazılır.

use super::overlay::{Ask, Overlay};
use super::view::{frame_box, put};
use super::*;
use crate::config::{self, State};
use crate::keymap::Key;
use crate::lang;
use crate::wipe::{self, Part};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer as Cells;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Açık ayarlar penceresi.
#[derive(Default)]
pub struct View {
    /// Seçili bölüm.
    group: usize,
    /// Görünen satırlardaki seçim.
    pub sel: usize,
    /// Üstteki satır.
    top: usize,
    /// Aranan metin; doluyken bütün bölümlerde aranır.
    query: String,
    /// Yeni tuşu beklenen komut.
    wait: Option<Command>,
}

/// Ayarın değeri ve nasıl değiştiği.
#[derive(Clone, PartialEq)]
enum Value {
    /// Açık ya da kapalı.
    Flag(bool),
    /// Sayı: (değer, adım, en az, en çok, birim).
    Number(u64, u64, u64, u64, &'static str),
    /// Sıralı seçeneklerden biri.
    Choice(String),
    /// Serbest yazı.
    Text(String),
    /// Komutun tuşu.
    Bind(Command),
    /// Başka bir pencere açar.
    Open(Command),
    /// Saklanan veriyi siler; yanında ne kadar olduğu yazar.
    Wipe(Part, String),
}

/// Bir ayar satırı.
struct Setting {
    /// Ayar dosyasındaki adı ve eski adları.
    names: &'static [&'static str],
    /// Bölümü.
    group: usize,
    /// Görünen adı.
    name: String,
    /// Ne işe yaradığı.
    about: &'static str,
    /// Şimdiki değeri.
    value: Value,
    /// Varsayılandan farklı.
    changed: bool,
}

/// Bölümlerin adları.
fn groups() -> [&'static str; 6] {
    [
        s!("Görünüm", "View"),
        s!("Düzenleme", "Editing"),
        s!("Arka plan", "Background"),
        s!("Kısayollar", "Shortcuts"),
        s!("Dosyalar", "Files"),
        s!("Gizlilik", "Privacy"),
    ]
}

impl App {
    /// Bütün ayarlar, bölüm sırasıyla.
    fn settings(&self) -> Vec<Setting> {
        let (c, d) = (&self.cfg, Config::default());
        let mut v = Vec::new();
        let mut add = |group, names, name: &str, about, value, changed| {
            v.push(Setting { names, group, name: name.into(), about, value, changed });
        };
        let lang = self.state.lang.clone().unwrap_or_else(|| c.language.clone());
        let lang_name = lang::ALL.iter().find(|l| l.0 == lang).map(|l| l.1);
        let auto = s!("Sistem dili", "System language");
        add(
            0,
            &["theme", "tema"],
            s!("Tema", "Theme"),
            s!("← → ile gez, renkler hemen değişir", "Browse with ← →; colors change at once"),
            Value::Choice(self.theme.name.into()),
            self.theme.id != theme::DARK.id,
        );
        add(
            0,
            &["language", "dil"],
            s!("Dil", "Language"),
            s!("Arayüzün dili", "Interface language"),
            Value::Choice(lang_name.unwrap_or(auto).into()),
            lang_name.is_some(),
        );
        for (names, name, about, on, or) in [
            (
                &["line_numbers", "satir_no"][..],
                s!("Satır numaraları", "Line numbers"),
                s!("Metnin solunda satır numarası yazar", "Numbers to the left of the text"),
                c.line_numbers,
                d.line_numbers,
            ),
            (
                &["minimap"],
                "Minimap",
                s!("Sağda dosyanın küçük görünümü", "A small view of the file on the right"),
                self.minimap,
                d.minimap,
            ),
            (
                &["indent_guides", "girinti_cizgileri"],
                s!("Girinti çizgileri", "Indent guides"),
                s!("İç içe bloklarda dikey çizgiler", "Vertical lines in nested blocks"),
                c.indent_guides,
                d.indent_guides,
            ),
            (
                &["full_screen_menu", "tam_ekran_menu"],
                s!("Tam ekran menü", "Full-screen menu"),
                s!(
                    "Dikey pencerede paneller alttan değil tam ekran açılır",
                    "In a tall window panels open full screen instead of at the bottom"
                ),
                self.full_menu(),
                d.full_screen_menu,
            ),
        ] {
            add(0, names, name, about, Value::Flag(on), on != or);
        }
        for (names, name, about, on, or) in [
            (
                &["auto_pair", "otomatik_parantez"][..],
                s!("Parantez ve tırnağı kapat", "Close brackets and quotes"),
                s!("Açınca kapananı da yazar", "Typing the opening one adds the closing one"),
                c.auto_pair,
                d.auto_pair,
            ),
            (
                &["format_on_save", "kaydederken_duzenle"],
                s!("Kaydederken yapıyı düzelt", "Fix structure on save"),
                s!("Girintiyi ve süslü parantezleri düzeltir", "Repairs indentation and braces"),
                c.format_on_save,
                d.format_on_save,
            ),
            (
                &["vim"],
                s!("Vim tuşları", "Vim keys"),
                s!("Normal, Insert ve Visual kipleri", "Normal, Insert and Visual modes"),
                self.vim_on(),
                d.vim,
            ),
            (
                &["legacy_backspace", "eski_backspace"],
                s!("Eski Backspace", "Legacy Backspace"),
                s!(
                    "Backspace bütün sözcüğü siliyorsa aç",
                    "Turn on if Backspace deletes whole words"
                ),
                c.legacy_backspace,
                d.legacy_backspace,
            ),
        ] {
            add(1, names, name, about, Value::Flag(on), on != or);
        }
        add(
            2,
            &["shell", "kabuk"],
            s!("Kabuk", "Shell"),
            s!("Terminal panelinde çalışan program", "Program that runs in the terminal panel"),
            Value::Text(c.shell.clone().unwrap_or_default()),
            c.shell.is_some(),
        );
        add(
            2,
            &["server_sleep"],
            s!("Sunucuların uykusu", "Server sleep"),
            s!(
                "Bu kadar dakika dokunmazsan tamamlama sunucuları kapanır; 0 kapatmaz",
                "Completion servers stop after this many idle minutes; 0 keeps them"
            ),
            Value::Number(c.server_sleep, 5, 0, 240, s!("dk", "min")),
            c.server_sleep != d.server_sleep,
        );
        add(
            2,
            &["context_limit", "baglam_siniri"],
            s!("AI bağlamının sınırı", "AI context limit"),
            s!("Kopyalanan bağlamın yaklaşık büyüklüğü", "Approximate size of the copied context"),
            Value::Number(c.context_limit as u64, 1000, 1000, 64_000, "token"),
            c.context_limit != d.context_limit,
        );
        for &k in Command::ALL {
            let changed = self.keys.key(k) != k.defaults().next();
            add(
                3,
                &[],
                &k.text(),
                s!(
                    "Enter'a bas, sonra yeni tuşa; Delete varsayılana döner",
                    "Press Enter, then the new key; Delete restores the default"
                ),
                Value::Bind(k),
                changed,
            );
        }
        for (k, about) in [
            (
                Command::OpenConfig,
                s!(
                    "Bu penceredeki her şey orada yazar; dile göre girinti de orada seçilir",
                    "Everything here is stored there; indentation by language is set there too"
                ),
            ),
            (
                Command::Manage,
                s!(
                    "Kendi temaların, dil paketlerin ve notların",
                    "Your own themes, language packs and notes"
                ),
            ),
            (Command::Tools, s!("Yont'un indirdiği sunucular", "Servers downloaded by Yont")),
        ] {
            add(4, &[], k.parts().1, about, Value::Open(k), false);
        }
        let private = config::private();
        add(
            5,
            &["private"],
            s!("Anonim kullanım", "Private mode"),
            s!(
                "Açıkken geçmiş, oturum ve kurtarma kopyaları bu bilgisayara yazılmaz",
                "While on, history, sessions and recovery copies are not written here"
            ),
            Value::Flag(private),
            private,
        );
        let size = self.cache_size.map_or("…".into(), super::servers::size);
        let n = self.state.ssh.len();
        for (part, name, about, much) in [
            (
                Part::Cache,
                s!("Önbelleği sil…", "Delete the cache…"),
                s!(
                    "İndirilen araçlar, graf ve derleme dosyaları",
                    "Downloaded tools, graph and build files"
                ),
                size,
            ),
            (
                Part::History,
                s!("Geçmişi sil…", "Delete the history…"),
                s!(
                    "Son açılanlar, sekme düzenleri, hatırlanan komutlar",
                    "Recent folders, tab layouts, remembered commands"
                ),
                self.state.recent.len().to_string(),
            ),
            (
                Part::Ssh,
                s!("SSH kayıtlarını sil…", "Forget SSH servers…"),
                s!(
                    "Sunuculara nasıl bağlanıldığı; ~/.ssh kalır",
                    "How each server is opened; ~/.ssh stays"
                ),
                n.to_string(),
            ),
            (
                Part::Settings,
                s!("Ayarları sıfırla…", "Reset the settings…"),
                s!(
                    "Ayar dosyası ve kısayollar; temaların ve notların kalır",
                    "Settings file and shortcuts; your themes and notes stay"
                ),
                String::new(),
            ),
            (
                Part::All,
                s!("Her şeyi sil…", "Delete everything…"),
                s!(
                    "yont ilk açılıştaki hâline döner; proje dosyaları kalır",
                    "Yont starts like new; project files stay"
                ),
                String::new(),
            ),
        ] {
            add(5, &[], name, about, Value::Wipe(part, much), false);
        }
        v
    }

    /// Pencerede görünen ayarlar: seçili bölüm ya da aramaya uyanlar.
    fn shown(&self, v: &View) -> Vec<Setting> {
        let words: Vec<String> = v.query.split_whitespace().map(str::to_lowercase).collect();
        let hit = |s: &Setting| {
            if words.is_empty() {
                return s.group == v.group;
            }
            let t = format!("{} {} {}", s.name, s.about, s.names.join(" ")).to_lowercase();
            // Kısayol satırlarının ortak açıklaması aranmaz.
            let t = if s.group == 3 { s.name.to_lowercase() } else { t };
            words.iter().all(|w| t.contains(w.as_str()))
        };
        self.settings().into_iter().filter(hit).collect()
    }

    /// Ayarlar penceresini açar.
    pub fn settings_open(&mut self) {
        self.overlay = Some(Overlay::Settings(View::default()));
        self.job(wipe::cache_size, |a, n| a.cache_size = Some(n));
    }

    /// Anonim kullanımı açar ya da kapatır.
    pub fn private_toggle(&mut self) {
        let on = !config::private();
        config::set_private(on);
        if on {
            // Önceden yazılmış kurtarma kopyaları da kalmasın.
            self.docs.iter().for_each(|d| d.d.remove_recovery());
        } else {
            self.state = State::load();
        }
        self.say(
            Level::Info,
            if on {
                s!(
                    "Anonim kullanım açık: geçmiş ve oturum yazılmıyor",
                    "Private mode is on: history and sessions are not written"
                )
            } else {
                s!("Anonim kullanım kapandı", "Private mode is off")
            },
        );
    }

    /// Neyin silineceğini yazıp sorar.
    pub fn wipe_ask(&mut self, p: Part) {
        let text = match p {
            Part::Cache => s!(
                "Önbellek silinsin mi?\nİndirilen dil sunucuları ve araçlar gerekince yeniden indirilir.",
                "Delete the cache?\nDownloaded language servers and tools are downloaded again when needed."
            )
            .into(),
            Part::History => s!(
                "Geçmiş silinsin mi?\nSon açılanlar, son pencere, sekme düzenleri ve hatırlanan komutlar silinir.\nAdlı oturumların kalır. Şu an açık klasörler çıkarken yeniden yazılır.",
                "Delete the history?\nRecent folders, the last window, tab layouts and remembered commands are removed.\nNamed sessions stay. Folders open now are recorded again on exit."
            )
            .into(),
            Part::Ssh => s!(
                "Bütün SSH kayıtları silinsin mi?\nBağlanma tercihleri ve son açılan uzak klasörler silinir.\n~/.ssh ayarların kalır.",
                "Forget all SSH servers?\nConnection choices and recent remote folders are removed.\nYour ~/.ssh settings stay."
            )
            .into(),
            Part::Settings => s!(
                "Ayarlar sıfırlansın mı?\nAyar dosyan ve kendi kısayolların silinir, geri alınamaz.\nTemaların, dil paketlerin ve notların kalır.",
                "Reset the settings?\nYour settings file and shortcuts are deleted and cannot be recovered.\nYour themes, language packs and notes stay."
            )
            .into(),
            Part::All => {
                let n = wipe::named();
                f!(
                    "yont'un sakladığı her şey silinsin mi? Geri alınamaz.\n• ayarlar, kısayollar, temaların, dil paketlerin, notların\n• {n} adlı oturum, geçmiş, SSH kayıtları, kurtarma kopyaları\n• indirilen araçlar ve önbellek\nProje dosyalarına dokunulmaz. yont kapanır.",
                    "Delete everything Yont has stored? This cannot be undone.\n• settings, shortcuts, your themes, language packs and notes\n• {n} named sessions, history, SSH servers, recovery copies\n• downloaded tools and the cache\nProject files are not touched. Yont closes."; n)
            }
        };
        let yes = if p == Part::Settings { s!("Sıfırla", "Reset") } else { s!("Sil", "Delete") };
        self.confirm(text, vec![(s!("Vazgeç", "Cancel"), Act::None), (yes, Act::Wipe(p))]);
    }

    /// Onaylanan bölümü siler.
    pub fn wipe(&mut self, p: Part) {
        let done = |a: &mut App, r: std::io::Result<()>| match r {
            Ok(()) => a.say(Level::Good, s!("Silindi", "Deleted")),
            Err(e) => a.say(Level::Bad, crate::document::io_text(&e)),
        };
        match p {
            Part::Cache => {
                if self.debugging() {
                    let m = s!("Önce hata ayıklamayı durdur", "Stop debugging first");
                    return self.say(Level::Info, m);
                }
                // Önbellekten çalışan sunucular önce kapanır.
                let dir = config::cache_dir();
                self.lsp.retain(|_, c| !c.cmd.iter().any(|p| Path::new(p).starts_with(&dir)));
                self.job(wipe::cache, done);
            }
            Part::History => {
                let r = wipe::history();
                self.state = State::load();
                done(self, r);
            }
            Part::Ssh => {
                wipe::ssh(None);
                self.state = State::load();
                done(self, Ok(()));
            }
            Part::Settings => {
                // Açık ve değişmiş ayar dosyası üstüne yazılmaz; `config_edit` bunu söyler.
                let p = config::config_path();
                let own = |d: &&Doc| d.d.path.as_deref().is_some_and(|x| config::same(x, &p));
                if self.docs.iter().find(own).is_some_and(|d| d.d.is_dirty()) {
                    return self.config_edit(|t| t.into());
                }
                let r = wipe::settings();
                self.state = State::load();
                self.load_config();
                let t = self.cfg.theme.clone();
                self.apply_theme(&t);
                lang::set(&self.cfg.language);
                self.minimap = self.cfg.minimap;
                self.cfg_rev += 1;
                done(self, r);
            }
            Part::All if crate::handoff::others() => {
                let t =
                    s!("Önce öteki yont pencerelerini kapat", "Close the other Yont windows first");
                self.say(Level::Bad, t);
            }
            Part::All => self.request = Some(SpaceReq::Wipe),
        }
    }

    /// Pencereyi adı verilen ayar seçili olarak yeniden açar.
    pub(super) fn settings_at(&mut self, name: &str) {
        let all = self.settings();
        let is = |s: &&Setting| s.names.first() == Some(&name);
        let group = all.iter().find(is).map_or(0, |s| s.group);
        let sel = all.iter().filter(|s| s.group == group).position(|s| is(&s)).unwrap_or(0);
        self.overlay = Some(Overlay::Settings(View { group, sel, ..Default::default() }));
    }

    /// Ayarı dosyaya yazar ve uygular; `None` varsayılana döndürür.
    pub(super) fn setting_write(&mut self, names: &[&str], value: Option<&str>) {
        self.config_edit(|t| config::set_key(t, names, value));
    }

    /// Ayar dosyasını değiştirir. Dosya editörde kaydedilmemişse ona dokunmaz.
    fn config_edit(&mut self, f: impl FnOnce(&str) -> String) {
        let p = config::config_path();
        let own = |d: &&Doc| d.d.path.as_deref().is_some_and(|x| config::same(x, &p));
        if self.docs.iter().find(own).is_some_and(|d| d.d.is_dirty()) {
            return self.say(
                Level::Bad,
                s!(
                    "Ayar dosyası açık ve kaydedilmemiş; önce onu kaydet",
                    "The settings file is open and not saved; save it first"
                ),
            );
        }
        match config::edit(f) {
            Ok(()) => {
                if let Some(w) = self.load_config() {
                    self.say(Level::Bad, w);
                }
                self.cfg_rev += 1;
            }
            Err(e) => self.say(Level::Bad, e),
        }
    }

    /// Seçili ayarı değiştirir: `by` yönü, 0 ise `Enter` ya da tıklama.
    fn setting_change(&mut self, s: &Setting, by: i32) {
        let name = s.names.first().copied().unwrap_or_default();
        match &s.value {
            Value::Flag(on) => {
                if by != 0 && *on == (by > 0) {
                    return;
                }
                match name {
                    // Bunların menüdeki seçimi ayar dosyasının önündedir; aynı yoldan değişir.
                    "minimap" => self.run(Command::Minimap),
                    "vim" => self.run(Command::VimMode),
                    "full_screen_menu" => self.run(Command::FullMenu),
                    "private" => self.run(Command::Private),
                    _ => self.setting_write(s.names, Some(if *on { "false" } else { "true" })),
                }
            }
            Value::Number(n, step, min, max, _) => {
                let n = match by {
                    b if b < 0 => n.saturating_sub(*step).max(*min),
                    _ if n >= max && by == 0 => *min,
                    _ => (n / step * step + step).min(*max),
                };
                self.setting_write(s.names, Some(&n.to_string()));
            }
            Value::Choice(_) if name == "theme" => {
                let all = theme::all();
                let i = all.iter().position(|t| t.id == self.theme.id).unwrap_or(0) as i32;
                let i = (i + if by < 0 { -1 } else { 1 }).rem_euclid(all.len() as i32);
                self.act(Act::Theme(all[i as usize].id));
            }
            Value::Choice(_) => {
                let all: Vec<&'static str> =
                    lang::ALL.iter().map(|l| l.0).chain(["auto"]).collect();
                let cur = self.state.lang.clone().unwrap_or_else(|| self.cfg.language.clone());
                let i = all.iter().position(|l| *l == cur).unwrap_or(all.len() - 1) as i32;
                let i = (i + if by < 0 { -1 } else { 1 }).rem_euclid(all.len() as i32);
                self.act(Act::Lang(all[i as usize]));
            }
            Value::Text(t) if by == 0 => {
                let (title, t) = (s.name.clone(), t.clone());
                self.prompt(
                    &title,
                    &t,
                    Ask::Setting(name),
                    s!(
                        "Boş bırakırsan sistemin kabuğu kullanılır",
                        "Leave empty to use the system shell"
                    ),
                );
            }
            Value::Wipe(p, _) if by == 0 => self.act(Act::AskWipe(*p)),
            Value::Open(c) if by == 0 => {
                self.overlay = None;
                self.run(*c);
            }
            _ => {}
        }
    }

    /// Ayarı varsayılanına döndürür.
    fn setting_reset(&mut self, s: &Setting) {
        if let Value::Bind(c) = s.value {
            return self.bind_reset(c);
        }
        let clear: fn(&mut State) = match s.names.first().copied().unwrap_or_default() {
            "" | "private" => return,
            "theme" => |s| s.theme = None,
            "language" => |s| s.lang = None,
            "minimap" => |s| s.minimap = None,
            "vim" => |s| s.vim = None,
            "full_screen_menu" => |s| s.full_menu = None,
            _ => |_| {},
        };
        self.setting_write(s.names, None);
        self.state.update(clear);
        let t = self.cfg.theme.clone();
        if self.state.theme.is_none() {
            self.apply_theme(&t);
        }
        if self.state.lang.is_none() {
            lang::set(&self.cfg.language);
        }
        self.minimap = self.state.minimap.unwrap_or(self.cfg.minimap);
    }

    /// Komutun gösterilen tuşunu değiştirir; yeni tuşu kullanan komut tuşsuz kalır.
    fn bind(&mut self, c: Command, k: Key) {
        let before = self.keys.get(k).filter(|o| *o != c);
        let mut v = vec![(k.name(), Some(c.name()))];
        if let Some(old) = self.keys.key(c).filter(|o| *o != k) {
            // Elle atanmış tuş silinir, hazır gelen boşa çıkarılır.
            v.push((old.name(), c.defaults().any(|d| d == old).then(|| "none".into())));
        }
        self.config_edit(|t| config::set_binds(t, &v));
        if let Some(o) = before {
            let (k, o) = (k.label(), o.text());
            self.say(
                Level::Info,
                f!("{k} artık şunu yapmıyor: {o}", "{k} no longer does: {o}"; k, o),
            );
        }
    }

    /// Komutun varsayılan tuşlarını geri getirir.
    fn bind_reset(&mut self, c: Command) {
        let own = |k: &Key| c.defaults().any(|d| d == *k);
        let v: Vec<(String, Option<String>)> = self
            .cfg
            .keys
            .iter()
            .filter(|(k, v)| **v == c.name() || Key::parse(k).is_some_and(|k| own(&k)))
            .map(|(k, _)| (k.to_lowercase(), None))
            .collect();
        if !v.is_empty() {
            self.config_edit(|t| config::set_binds(t, &v));
        }
    }

    /// Ayarlar penceresinin tuşları.
    pub fn settings_key(&mut self, k: KeyEvent, cmd: Option<Command>) {
        let Some(Overlay::Settings(mut v)) = self.overlay.take() else { return };
        // Yeni tuş bekleniyor: basılan şey komut olarak çalışmaz.
        if let Some(c) = v.wait.take() {
            let key = Key::from_event(&k);
            if k.code != KeyCode::Esc {
                if key.assignable() {
                    self.bind(c, key);
                } else {
                    v.wait = Some(c);
                    self.say(
                        Level::Bad,
                        s!(
                            "Ctrl ya da Alt ile birlikte bir tuş ya da F tuşu seç",
                            "Choose a key with Ctrl or Alt, or an F key"
                        ),
                    );
                }
            }
            self.overlay = Some(Overlay::Settings(v));
            return;
        }
        let rows = self.shown(&v);
        let last = rows.len().saturating_sub(1);
        v.sel = v.sel.min(last);
        let plain = !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let n = groups().len();
        let turn = |v: &mut View, by: usize| {
            *v = View { group: (v.group + by) % n, ..Default::default() };
        };
        let mut by = None;
        match k.code {
            KeyCode::Esc if !v.query.is_empty() => {
                v.query.clear();
                v.sel = 0;
            }
            KeyCode::Esc => return,
            _ if cmd == Some(Command::Settings) => return,
            KeyCode::Up => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down => v.sel = (v.sel + 1).min(last),
            KeyCode::PageUp => v.sel = v.sel.saturating_sub(10),
            KeyCode::PageDown => v.sel = (v.sel + 10).min(last),
            KeyCode::Home => v.sel = 0,
            KeyCode::End => v.sel = last,
            KeyCode::Tab => turn(&mut v, 1),
            KeyCode::BackTab => turn(&mut v, n - 1),
            KeyCode::Left => by = Some(-1),
            KeyCode::Right => by = Some(1),
            KeyCode::Enter => by = Some(0),
            KeyCode::Char(' ') if v.query.is_empty() => by = Some(0),
            KeyCode::Delete => {
                if let Some(s) = rows.get(v.sel) {
                    self.setting_reset(s);
                }
            }
            KeyCode::Backspace => {
                v.query.pop();
                v.sel = 0;
            }
            KeyCode::Char(c) if plain => {
                v.query.push(c);
                v.sel = 0;
            }
            _ => {}
        }
        self.overlay = Some(Overlay::Settings(v));
        if let (Some(by), Some(s)) = (by, rows.get(self.settings_sel())) {
            self.setting_pick(s, by);
        }
    }

    /// Penceredeki seçim.
    fn settings_sel(&self) -> usize {
        if let Some(Overlay::Settings(v)) = &self.overlay { v.sel } else { 0 }
    }

    /// Satırın işini yapar; tuş satırında yeni tuşu bekler.
    fn setting_pick(&mut self, s: &Setting, by: i32) {
        match (&s.value, &mut self.overlay) {
            (Value::Bind(c), Some(Overlay::Settings(v))) => {
                v.wait = (by == 0).then_some(*c);
            }
            _ => self.setting_change(s, by),
        }
    }

    /// Fareyle bölüm seçer.
    pub fn settings_group(&mut self, i: usize) {
        if let Some(Overlay::Settings(v)) = &mut self.overlay {
            *v = View { group: i, ..Default::default() };
        }
    }

    /// Fareyle satırı seçip değiştirir.
    pub fn settings_row(&mut self, i: usize, by: i32) {
        let Some(Overlay::Settings(v)) = &mut self.overlay else { return };
        (v.sel, v.wait) = (i, None);
        let Some(Overlay::Settings(v)) = &self.overlay else { return };
        let rows = self.shown(v);
        if let Some(s) = rows.get(i) {
            self.setting_pick(s, by);
        }
    }

    /// Tekerlekle listeyi kaydırır.
    pub fn settings_wheel(&mut self, down: bool) {
        if let Some(Overlay::Settings(v)) = &mut self.overlay {
            v.sel = if down { v.sel + 3 } else { v.sel.saturating_sub(3) };
        }
    }

    /// Ayarlar penceresini çizer.
    pub fn draw_settings(&mut self, c: &mut Cells, area: Rect, v: &mut View) {
        let t = self.theme;
        let (w, h) = (area.width.saturating_sub(2).min(92), area.height.saturating_sub(2).min(22));
        if w < 30 || h < 8 {
            return;
        }
        let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + 1, width: w, height: h };
        self.hits.push((r, Hit::Overlay));
        frame_box(c, r, s!("Ayarlar", "Settings"), &t);
        let st = Style::new().bg(t.panel);
        // Arama satırı.
        put(c, r.x + 2, r.y + 1, 2, "⌕", st.fg(t.accent));
        let (text, col) = match v.query.as_str() {
            "" => (s!("Aramak için yaz", "Type to search").to_string(), t.faint),
            q => (format!("{q}▏"), t.fg),
        };
        put(c, r.x + 4, r.y + 1, w - 6, &text, st.fg(col));
        // Dar pencerede bölümler üstte tek satırda durur.
        let wide = w >= 64;
        let mut body = Rect { x: r.x + 1, y: r.y + 3, width: w - 2, height: h - 7 };
        let (mut x, mut y) = (r.x + 2, r.y + 3);
        for (i, g) in groups().into_iter().enumerate() {
            let on = v.query.is_empty() && i == v.group;
            let s = if on {
                Style::new().bg(t.raised).fg(t.accent).add_modifier(Modifier::BOLD)
            } else {
                st.fg(t.sub)
            };
            if wide {
                let b = Rect { x: r.x + 1, y, width: 17, height: 1 };
                put(c, b.x, y, 17, &format!(" {g:<16}"), s);
                self.hits.push((b, Hit::Act(Act::SettingsGroup(i))));
                y += 1;
            } else {
                let n = put(c, x, r.y + 2, r.right().saturating_sub(x + 1), &format!(" {g} "), s);
                let b = Rect { x, y: r.y + 2, width: n, height: 1 };
                self.hits.push((b, Hit::Act(Act::SettingsGroup(i))));
                x += n;
            }
        }
        if wide {
            for y in body.y..body.bottom() {
                put(c, r.x + 19, y, 1, "│", st.fg(t.raised));
            }
            (body.x, body.width) = (r.x + 21, w - 23);
        }
        let rows = self.shown(v);
        v.sel = v.sel.min(rows.len().saturating_sub(1));
        let n = body.height as usize;
        v.top = v.top.clamp((v.sel + 1).saturating_sub(n), v.sel);
        if rows.is_empty() {
            put(c, body.x, body.y, body.width, s!("Eşleşme yok", "No matches"), st.fg(t.dim));
        }
        for (i, s) in rows.iter().enumerate().skip(v.top).take(n) {
            let line = Rect { y: body.y + (i - v.top) as u16, height: 1, ..body };
            let on = i == v.sel;
            let bg = Style::new().bg(if on { t.raised } else { t.panel });
            c.set_style(line, bg);
            self.hits.push((line, Hit::Act(Act::SettingsRow(i, 0))));
            let mark = if s.changed { "•" } else { " " };
            put(c, line.x, line.y, 1, mark, bg.fg(t.accent));
            let (text, col) = match &s.value {
                Value::Flag(true) => (s!("● açık", "● on").into(), t.green),
                Value::Flag(false) => (s!("○ kapalı", "○ off").into(), t.dim),
                Value::Number(n, .., unit) => (format!("‹ {n} {unit} ›"), t.orange),
                Value::Choice(x) => (format!("‹ {x} ›"), t.accent),
                Value::Text(x) if x.is_empty() => (s!("sistem", "system").into(), t.dim),
                Value::Text(x) => (x.clone(), t.accent),
                Value::Bind(k) if v.wait == Some(*k) => {
                    (s!("tuşa bas…", "press a key…").into(), t.yellow)
                }
                Value::Bind(k) => (self.keys.label(*k).into(), t.blue),
                Value::Open(_) => ("›".into(), t.sub),
                Value::Wipe(_, n) => (format!("{n} ›"), t.sub),
            };
            let k = (text.width() as u16).min(line.width / 2);
            let at = line.right() - k - 1;
            put(c, at, line.y, k, &text, bg.fg(col));
            if matches!(s.value, Value::Number(..) | Value::Choice(_)) {
                // Okların iki yanı ayrı düğmedir.
                let b = Rect { x: at, width: 2, ..line };
                self.hits.push((b, Hit::Act(Act::SettingsRow(i, -1))));
                let b = Rect { x: at + k - 2, width: 2, ..line };
                self.hits.push((b, Hit::Act(Act::SettingsRow(i, 1))));
            }
            let st = if on { bg.fg(t.fg).add_modifier(Modifier::BOLD) } else { bg.fg(t.fg) };
            put(c, line.x + 2, line.y, at.saturating_sub(line.x + 3), &s.name, st);
        }
        // Seçili ayarın açıklaması ve tuşlar.
        let about = rows.get(v.sel).map_or("", |s| s.about);
        put(c, r.x + 2, r.bottom() - 3, w - 4, about, st.fg(t.sub));
        let keys = s!(
            "Enter değiştirir · ← → ayarlar · Tab bölüm · Delete varsayılan",
            "Enter changes · ← → adjusts · Tab section · Delete default"
        );
        put(c, r.x + 2, r.bottom() - 2, w - 4, keys, st.fg(t.faint));
    }

    // ---- metin araçları ----

    /// Araçların uygulanacağı metin: seçim, yoksa dosyanın tamamı.
    fn tool_text(&mut self) -> Option<String> {
        let d = self.current_doc()?;
        Some(d.d.buffer.selected_text().unwrap_or_else(|| d.d.buffer.text()))
    }

    /// Metin araçlarını sonuçlarının başıyla listeler.
    pub fn text_tools(&mut self) {
        let Some(text) = self.tool_text() else {
            return self.say(Level::Info, s!("Önce bir dosya aç", "Open a file first"));
        };
        // Önizleme için büyük metnin tamamı işlenmez.
        let small = text.len() < 64 << 10;
        let items = crate::textools::all()
            .into_iter()
            .map(|t| {
                let r = if small { (t.run)(&text) } else { Ok(String::new()) };
                let detail = match &r {
                    Ok(x) => x.split_whitespace().collect::<Vec<_>>().join(" "),
                    Err(_) => "–".into(),
                };
                let short: String = detail.chars().take(34).collect();
                let more = if detail.chars().count() > 34 { "…" } else { "" };
                overlay::Item::new(t.name, short + more, Act::TextTool(t.id))
            })
            .collect();
        let sel = self.current_doc().is_some_and(|d| d.d.buffer.selected_text().is_some());
        let title = if sel {
            s!("Metin araçları · seçim", "Text tools · selection")
        } else {
            s!("Metin araçları · bütün dosya", "Text tools · whole file")
        };
        self.overlay = Some(Overlay::Pick(overlay::Picker::list(title, items)));
    }

    /// Aracı seçime uygular; seçim yoksa bütün dosyaya. Tek adımda geri alınır.
    pub fn text_tool(&mut self, id: &str) {
        let Some(t) = crate::textools::all().into_iter().find(|t| t.id == id) else { return };
        let Some(text) = self.tool_text() else { return };
        match (t.run)(&text) {
            Ok(new) if new == text => {
                self.say(Level::Info, s!("Değişecek bir şey yok", "Nothing to change"));
            }
            Ok(new) => {
                let Some(d) = self.editable() else { return };
                let b = &mut d.d.buffer;
                let r = b.primary().range();
                let r = if r.is_empty() { 0..b.rope().len_chars() } else { r };
                let (at, n) = (r.start, new.chars().count());
                b.replace_many(vec![(r, new)]);
                b.select(at..at + n);
                self.after_edit();
            }
            Err(e) => self.say(Level::Bad, e),
        }
    }
}
