//! SSH ekranları: sunucu listesi, bağlanma yolu, klasör seçimi, kopma ve yeniden bağlanma.

use super::overlay::{Item, Kind, Overlay, Picker};
use super::*;
use crate::remote::{self, Fail, Link, Mode};

/// Terminaldeki oturum açma bitince sürecek iş.
type Then = Box<dyn FnOnce(&mut App) + Send>;

/// Çalışma alanının uzak bağlantısı.
#[derive(Default)]
pub struct Far {
    /// Alanın bağlı olduğu uzak klasör; yerel alanda yoktur.
    pub link: Option<Arc<Link>>,
    /// İzlenmesi en son istenen klasörler ve dosyalar.
    sent: (Vec<PathBuf>, Vec<PathBuf>),
    /// Bağlantı gelince kaydedilecek belgeler.
    unsaved: Vec<u64>,
    /// Kullanıcının soruları yanıtladığı terminal, hata dosyası ve sonraki iş.
    login: Option<(u64, PathBuf, Then)>,
    /// Uzakta çalışan yont'un penceresi.
    pub view: Option<farview::View>,
    /// Oturumdan gelen, sırayla bağlanacak klasörler.
    pub queue: Vec<PathBuf>,
}

impl Far {
    /// Kökü bağlı bir uzak klasörse bağın sahibi olur.
    pub fn of(root: &Path) -> Self {
        Self { link: remote::take(root), ..Default::default() }
    }
}

impl App {
    /// Dosya bağlı uzak klasörde.
    pub fn is_far(&self, p: &Path) -> bool {
        self.far.link.as_ref().is_some_and(|l| p.starts_with(&l.mount))
    }

    /// Silinen dosya geri gelmez: uzakta ve Android'de çöp kutusu yoktur.
    pub fn no_trash(&self, p: &Path) -> bool {
        cfg!(target_os = "android") || self.is_far(p)
    }

    /// Çalıştırma seçeneklerinin arandığı makine: bu bilgisayar ya da uzaktaki.
    pub fn tools_env(&self) -> crate::run::Env {
        match &self.far.link {
            Some(l) => crate::run::Env { far: Some(l.info.tools.clone()), ..Default::default() },
            None => crate::run::Env::system(),
        }
    }

    /// Bağlantı yoksa söyler ve `true` döner.
    pub(super) fn far_down(&mut self, p: &Path) -> bool {
        let down = self.is_far(p) && self.far.link.as_ref().is_some_and(|l| !l.up());
        if down {
            let h = self.far.link.as_ref().map(|l| l.host.clone()).unwrap_or_default();
            self.say(Level::Bad, f!("{h} ile bağlantı yok", "No connection to {h}"; h));
        }
        down
    }

    /// Kopuk bağlantıda kaydetmeyi bağlantı gelene kadar erteler; ertelediyse `true`.
    pub(super) fn save_later(&mut self, id: u64) -> bool {
        let Some(p) = self.doc(id).and_then(|d| d.d.path.clone()) else { return false };
        if !self.far_down(&p) {
            return false;
        }
        if !self.far.unsaved.contains(&id) {
            self.far.unsaved.push(id);
        }
        self.say(
            Level::Bad,
            s!(
                "Bağlantı yok; metin burada duruyor, bağlantı gelince kaydedilecek",
                "No connection; the text is kept here and saved when the connection returns"
            ),
        );
        true
    }

    /// Ağacın ve açık dosyaların izlenecek listesini gerekiyorsa yollar.
    pub(super) fn far_sync(&mut self) {
        if self.far.link.is_none() {
            return;
        }
        let dirs = self.tree.wanted();
        let mut docs: Vec<PathBuf> =
            self.docs.iter().filter_map(|d| d.d.path.clone()).filter(|p| self.is_far(p)).collect();
        docs.sort();
        if dirs != self.far.sent.0 {
            let _ = self.project.send(ProjectCmd::Dirs(dirs.clone()));
            self.far.sent.0 = dirs;
        }
        if docs != self.far.sent.1 {
            let _ = self.project.send(ProjectCmd::Docs(docs.clone()));
            self.far.sent.1 = docs;
        }
    }

    /// Bağlantının kopmasını ve dönmesini işler.
    pub(super) fn far_state(&mut self, s: remote::State) {
        let Some(h) = self.far.link.as_ref().map(|l| l.host.clone()) else { return };
        match s {
            remote::State::Down => self.say(
                Level::Bad,
                f!("{h} ile bağlantı koptu, yeniden deneniyor", "Lost the connection to {h}, retrying"; h),
            ),
            remote::State::Ask => {
                let text = f!(
                    "{h} yeniden oturum açmanı istiyor.",
                    "{h} asks you to sign in again."; h);
                self.confirm(
                    text,
                    vec![
                        (s!("Bağlan", "Connect"), Act::SshLogin(h)),
                        (s!("Sonra", "Later"), Act::None),
                    ],
                );
            }
            remote::State::Up => {
                self.say(Level::Good, f!("{h} ile bağlantı geri geldi", "Connected to {h} again"; h));
                for id in std::mem::take(&mut self.far.unsaved) {
                    if self.doc(id).is_some_and(|d| d.d.is_dirty()) {
                        self.save(id, false);
                    }
                }
                self.refresh_git();
            }
        }
    }

    // ---- bağlanma ----

    /// Sunucu listesi: ayar dosyasındakiler ve daha önce bağlanılanlar; adres de yazılabilir.
    pub fn ssh_menu(&mut self) {
        let mut all = remote::hosts();
        let used: Vec<String> = self.state.ssh.keys().cloned().collect();
        all.extend(used.into_iter().filter(|h| !all.contains(h)).collect::<Vec<_>>());
        let items = all
            .into_iter()
            .map(|h| {
                let how = match self.state.ssh.get(&h) {
                    Some(Mode::Mount) => s!("klasör bağlanır", "mounts the folder"),
                    Some(Mode::Remote) => s!("uzakta yont çalışır", "runs Yont there"),
                    None => "",
                };
                Item::new(h.clone(), how, Act::SshHost(h))
            })
            .collect();
        let mut p = Picker::list(s!("SSH'ye bağlan", "Connect with SSH"), items);
        p.kind = Kind::Hosts;
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Bağlantı hazır olunca `then` çalışır. Soru gerekiyorsa kullanıcı terminalde yanıtlar.
    fn ssh_ready(&mut self, host: String, then: Then) {
        self.say(Level::Info, f!("{host} sunucusuna bağlanılıyor…", "Connecting to {host}…"; host));
        let h = host.clone();
        self.job(
            move || remote::connect(&h),
            move |a, r| match r {
                Ok(_) => {
                    a.toast = None;
                    then(a);
                }
                Err(Fail::Ask) => a.ssh_login(host, then),
                Err(Fail::Other(e)) => {
                    a.say(Level::Bad, format!("{host}: {e}"));
                    a.ssh_next();
                }
            },
        );
    }

    /// Parola ve onay sorularını terminalde sordurur.
    fn ssh_login(&mut self, host: String, then: Then) {
        let (cmd, log) = remote::login(&host);
        let id = self.id();
        let size = (self.term_area.height.max(10), self.term_area.width.max(80));
        let home = crate::config::home();
        let sh = if cfg!(windows) { "cmd.exe" } else { terminal::sh() };
        let flag = if cfg!(windows) { "/C" } else { "-c" };
        match Terminal::spawn(id, sh, &[flag, &cmd], &home, &[], size, self.tx.clone()) {
            Ok(mut t) => {
                t.set_colors(self.theme.fg, self.theme.deep);
                t.fixed = Some(format!("⇄ {host}"));
                let hint = s!(
                    "ssh oturum açmanı istiyor; yazdıkların yont'a değil ona gider.",
                    "ssh asks you to sign in; what you type goes to it, not to Yont."
                );
                t.note(&format!("\x1b[2m{hint}\x1b[0m\r\n"));
                self.terms.push(t);
                self.term = self.terms.len() - 1;
                (self.term_open, self.focus) = (true, Focus::Terminal);
                self.far.login = Some((id, log, then));
                self.toast = None;
            }
            Err(e) => self.say(Level::Bad, e),
        }
    }

    /// Kopan bağlantı için yeniden oturum açar; izleyici bağlantıyı kendisi geri kurar.
    pub fn ssh_again(&mut self, host: String) {
        self.ssh_login(host, Box::new(App::view_login));
    }

    /// Biten terminal oturum açma terminaliyse sonraki işe geçer ya da nedeni söyler.
    pub(super) fn ssh_login_end(&mut self, id: u64, code: u32) {
        let Some((_, log, then)) = self.far.login.take_if(|l| l.0 == id) else { return };
        let err = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        if self.terms.len() <= 1 {
            (self.term_open, self.focus) = (false, Focus::Editor);
        }
        if code == 0 {
            then(self);
        } else {
            self.say(Level::Bad, remote::reason(&err));
            self.ssh_next();
        }
    }

    /// Sunucuya bağlanır; yol seçilmemişse sorar, sonra klasör seçtirir.
    pub fn ssh_host(&mut self, host: String) {
        if !remote::valid(&host) {
            return self.say(Level::Bad, s!("geçersiz adres", "invalid address"));
        }
        let h = host.clone();
        self.ssh_ready(
            host,
            Box::new(move |a| match a.state.ssh.get(&h) {
                Some(_) => a.ssh_browse(h, String::new()),
                None => a.ssh_ask(h),
            }),
        );
    }

    /// Nasıl bağlanılacağını sorar.
    pub fn ssh_ask(&mut self, host: String) {
        let no = remote::no_mount();
        let mount = no
            .clone()
            .unwrap_or_else(|| s!("uzağa bir şey kurulmaz", "nothing is installed there").into());
        let act = match no {
            Some(e) => Act::CopyText(e),
            None => Act::SshMode(host.clone(), Mode::Mount),
        };
        let mut items = vec![
            Item::new(s!("Klasörü bağla", "Mount the folder"), mount, act),
            Item::new(
                s!("Uzakta yont çalıştır", "Run Yont there"),
                s!("tamamlama ve hata ayıklama da orada", "completion and debugging run there too"),
                Act::SshMode(host.clone(), Mode::Remote),
            ),
        ];
        if self.state.ssh.contains_key(&host) {
            let t = s!("Bu sunucunun kaydını sil…", "Forget this server…");
            items.push(Item::new(t, "", Act::SshForget(host.clone(), None)));
        }
        let title =
            f!("{host} sunucusuna nasıl bağlanılsın?", "How should {host} be opened?"; host);
        self.overlay = Some(Overlay::Pick(Picker::list(&title, items)));
    }

    /// Seçilen yolu sunucu için hatırlar.
    pub fn ssh_mode(&mut self, host: String, m: Mode) {
        let h = host.clone();
        self.state.update(|s| {
            s.ssh.insert(h, m);
        });
        let h = host.clone();
        self.ssh_ready(host, Box::new(move |a| a.ssh_browse(h, String::new())));
    }

    /// Sunucunun kaydını siler. `None` önce sorar; `Some(true)` uzağa kopyalanmış yont'u da siler.
    pub fn ssh_forget(&mut self, host: String, how: Option<bool>) {
        let h = host.clone();
        let Some(far) = how else {
            let text = f!(
                "{host} kaydı silinsin mi?\nBağlanma tercihi ve son açılan klasörleri silinir.\n~/.ssh ayarların ve uzaktaki dosyaların kalır.",
                "Forget {host}?\nIts connection choice and recent folders are removed.\nYour ~/.ssh settings and remote files stay."; host);
            return self.confirm(
                text,
                vec![
                    (s!("Vazgeç", "Cancel"), Act::None),
                    (s!("Kaydı sil", "Forget"), Act::SshForget(h.clone(), Some(false))),
                    (
                        s!("Uzaktaki yont'u da sil", "Delete the Yont there too"),
                        Act::SshForget(h, Some(true)),
                    ),
                ],
            );
        };
        if far {
            return self.ssh_ready(
                host,
                Box::new(move |a| {
                    let x = h.clone();
                    a.job(
                        move || remote::uninstall(&x),
                        move |a, r| match r {
                            Ok(()) => a.ssh_forget(h, Some(false)),
                            Err(e) => a.say(Level::Bad, e),
                        },
                    );
                }),
            );
        }
        crate::wipe::ssh(Some(&host));
        self.state = crate::config::State::load();
        self.say(Level::Good, f!("{host} kaydı silindi", "{host} was forgotten"; host));
    }

    /// Uzakta yont çalıştırılamadı: tercih unutulur, klasörü bağlama yolu sunulur.
    pub(super) fn ssh_fallback(&mut self, host: String, dir: String, why: &str) {
        let h = host.clone();
        self.state.update(|s| {
            s.ssh.remove(&h);
        });
        self.toast = None;
        if let Some(no) = remote::no_mount() {
            return self
                .confirm(format!("{host}: {why}\n\n{no}"), vec![(s!("Tamam", "OK"), Act::None)]);
        }
        let text = f!(
            "{host}: {why}\n\nKlasör bağlanarak açılsın mı? Uzağa bir şey kurulmaz.",
            "{host}: {why}\n\nMount the folder instead? Nothing is installed there."; host, why);
        self.confirm(
            text,
            vec![
                (s!("Klasörü bağla", "Mount the folder"), Act::SshMount(host, dir)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Klasörü bağlama yolunu seçip açar.
    pub fn ssh_mount(&mut self, host: String, dir: String) {
        let h = host.clone();
        self.state.update(|s| {
            s.ssh.insert(h, Mode::Mount);
        });
        self.ssh_open(host, dir);
    }

    /// Uzaktaki klasörleri listeler; boş `dir` ev klasörüdür.
    pub fn ssh_browse(&mut self, host: String, dir: String) {
        let (h, d) = (host.clone(), dir);
        self.job(
            // Makine de burada tanınır: arayüz ağı beklemez.
            move || {
                let home = remote::probe(&h).map(|i| i.home).unwrap_or_default();
                remote::folders(&h, &d).map(|(full, v)| (home == full, full, v))
            },
            move |a, r| {
                let (first, full, subs) = match r {
                    Ok(x) => x,
                    Err(e) => return a.say(Level::Bad, e),
                };
                let open = |d: &str| Act::SshOpen(host.clone(), d.to_string());
                let go = |d: String| Act::SshBrowse(host.clone(), d);
                let at = |d: &str| remote::label(&remote::local(&host, d)).unwrap_or_default();
                let mut items = vec![Item::new(
                    f!("✓ Bu klasörü aç: {}", "✓ Open this folder: {}", at(&full)),
                    "",
                    open(&full),
                )];
                // Bağlanma yolu buradan da değişir; kayıtlı tercih kullanıcıyı bir yola kilitlemesin.
                if first {
                    let how = match a.state.ssh.get(&host) {
                        Some(Mode::Remote) => s!("uzakta yont çalışır", "runs Yont there"),
                        _ => s!("klasör bağlanır", "mounts the folder"),
                    };
                    let t = s!("Bağlanma yolunu değiştir…", "Change how to connect…");
                    items.push(Item::new(t, how, Act::SshAsk(host.clone())));
                }
                // Bu sunucuda son açılanlar yalnızca ilk ekranda görünür.
                let recent = a.state.recent.iter().filter_map(|p| remote::parse(p));
                let recent = recent.filter(|r| r.0 == host && r.1 != full).take(5);
                if first {
                    items.extend(
                        recent.map(|r| Item::new(at(&r.1), s!("son açılan", "recent"), open(&r.1))),
                    );
                }
                if full != "/" {
                    let up = full.rsplit_once('/').map_or("", |x| x.0);
                    items.push(Item::new(
                        "..",
                        "",
                        go(if up.is_empty() { "/" } else { up }.into()),
                    ));
                }
                let base = full.trim_end_matches('/');
                items.extend(subs.into_iter().map(|n| {
                    let d = format!("{base}/{n}");
                    Item::new(n, "", go(d))
                }));
                let mut p = Picker::list(&host, items);
                p.kind = Kind::Far;
                a.overlay = Some(Overlay::Pick(p));
            },
        );
    }

    /// Uzak klasörü seçilen yolla açar.
    pub fn ssh_open(&mut self, host: String, dir: String) {
        let root = remote::local(&host, &dir);
        match self.state.ssh.get(&host) {
            Some(Mode::Remote) => self.ssh_run(host, dir),
            _ if remote::at(&root).is_some_and(|l| l.mount == root) => {
                self.request = Some(SpaceReq::Add(root));
            }
            _ => {
                let what = f!("{host} bağlanıyor…", "Mounting {host}…"; host);
                self.say(Level::Info, what);
                self.job(
                    move || remote::mount(&host, &dir),
                    |a, r| match r {
                        Ok(l) => {
                            a.toast = None;
                            a.request = Some(SpaceReq::Add(l.mount.clone()));
                        }
                        Err(e) => a.say(Level::Bad, e),
                    },
                );
            }
        }
    }

    /// Yerel yoluyla bilinen uzak alanı açar; gerekirse önce bağlanır.
    pub fn ssh_reopen(&mut self, p: &Path) {
        let Some((host, dir)) = remote::parse(p) else { return };
        if remote::at(p).is_some_and(|l| l.mount == p) {
            self.request = Some(SpaceReq::Add(p.into()));
            return;
        }
        let h = host.clone();
        self.ssh_ready(host, Box::new(move |a| a.ssh_open(h, dir)));
    }

    /// Oturumdan gelen uzak alanları sırayla açar.
    pub(super) fn ssh_next(&mut self) {
        if self.far.login.is_none() && !self.far.queue.is_empty() {
            let p = self.far.queue.remove(0);
            self.ssh_reopen(&p);
        }
    }
}
