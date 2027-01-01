//! Açık çalışma alanlarını tutar. Her alanın kendi sekmeleri, terminalleri, Git ve graf durumu vardır;
//! arka plandaki alan mesajlarını işlemeyi sürdürür.

use super::{Act, App, Level, SpaceReq};
use crate::config::Session;
use crate::sessions::{self, Saved, Sessions};
use crate::{Msg, Tx, f, s};
use ratatui::Frame;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Pencere: açık çalışma alanları ve oturum.
pub struct Shell {
    /// Açık alanlar ve kimlikleri.
    pub apps: Vec<(u64, App)>,
    /// Öndeki alanın sırası.
    pub active: usize,
    /// Program kapanacak.
    pub quit: bool,
    /// Ana döngüye giden kanal.
    tx: Sender<(u64, Msg)>,
    /// Sıradaki alan kimliği.
    next: u64,
    /// Pencerenin ait olduğu adlı oturum.
    pub session: Option<String>,
    /// Oturumda olup şu an bulunamayan klasörler; kayıttan düşmezler.
    missing: Vec<(PathBuf, Session)>,
    /// Klasörsüz penceredeki dosyalar; açılan ilk klasöre taşınır.
    carry: Vec<(PathBuf, (usize, usize))>,
    /// Son yazılan düzenin özeti ve bekleyen kaydın zamanı.
    shape: u64,
    /// Tek dosya penceresine dışarıdan dosya getiren kutu.
    pub mailbox: Option<crate::handoff::Mailbox>,
    /// Oturumun yazılacağı an.
    save_due: Option<Instant>,
    /// Kapanınca yont'un sakladığı her şey silinecek.
    pub wipe: bool,
}

impl Shell {
    /// Klasörsüz pencereyse dışarıdan gelen dosyaları kabul eder.
    pub fn advertise(&mut self) {
        let open = !self.quit
            && !crate::config::private()
            && self.apps.get(self.active).is_some_and(|a| a.1.empty);
        if let Some(m) = &mut self.mailbox {
            m.advertise(open);
        }
    }

    /// Pencerenin başlığı; klasörsüz pencerede öndeki dosyanın adı.
    pub fn title(&self) -> Option<String> {
        let a = &self.apps.get(self.active)?.1;
        let p = a.panes.get(a.pane)?;
        let name = (a.empty && !p.tabs.is_empty()).then(|| a.tab_title(a.pane, p.active))?;
        Some(format!("yont · {name}"))
    }

    /// Henüz alanı olmayan pencere.
    pub fn new(tx: Sender<(u64, Msg)>) -> Self {
        Self {
            apps: Vec::new(),
            active: 0,
            quit: false,
            tx,
            next: 1,
            session: None,
            missing: Vec::new(),
            carry: Vec::new(),
            shape: 0,
            mailbox: None,
            save_due: None,
            wipe: false,
        }
    }

    /// Öndeki çalışma alanı.
    pub fn app(&mut self) -> &mut App {
        &mut self.apps[self.active].1
    }

    /// Klasörü çalışma alanı olarak açar; zaten açıksa ona geçer. `None`: klasörsüz başlangıç ekranı.
    pub fn add(&mut self, root: Option<PathBuf>, size: (u16, u16)) -> &mut App {
        if let Some(i) =
            root.as_ref().and_then(|r| self.apps.iter().position(|(_, a)| !a.empty && a.root == *r))
        {
            self.switch(i);
            return self.app();
        }
        let id = self.next;
        self.next += 1;
        let mut a = App::new(root.clone(), Tx::new(id, self.tx.clone()));
        a.space = id;
        a.size = size;
        if let Some(r) = root {
            a.state.update(|s| {
                s.recent.retain(|p| *p != r);
                s.recent.insert(0, r);
                s.recent.truncate(12);
            });
        }
        // Dokunulmamış başlangıç ekranının yerini yeni alan alır.
        let blank = self
            .apps
            .iter()
            .position(|(_, a)| a.empty && a.dirty_names().is_empty() && a.terms.is_empty());
        self.apps.push((id, a));
        let last = self.apps.len() - 1;
        if self.apps.len() > 1 {
            self.switch(last);
        }
        if let Some(i) = blank {
            let old = self.apps.remove(i).1;
            self.carry = old
                .docs
                .iter()
                .filter_map(|d| {
                    let b = &d.d.buffer;
                    Some((d.d.path.clone()?, b.line_col(b.primary().head)))
                })
                .collect();
            self.active = self.apps.len() - 1;
        }
        self.sync();
        self.app()
    }

    /// Öne başka alanı getirir; panel ve terminal görünümü korunur.
    fn switch(&mut self, i: usize) {
        if i == self.active || i >= self.apps.len() {
            return;
        }
        let (panel, drawer) = (self.app().focus == super::Focus::Sidebar, self.app().drawer);
        let (clip, size, mouse) = {
            let a = &mut self.apps[self.active].1;
            (std::mem::replace(&mut a.clip, super::Clip::Memory(String::new())), a.size, a.mouse)
        };
        self.active = i;
        let a = &mut self.apps[i].1;
        (a.clip, a.size, a.mouse) = (clip, size, mouse);
        // Dikeyde panelden başka alana geçince panel açık kalır.
        if a.vertical() && drawer && panel {
            (a.drawer, a.focus) = (true, super::Focus::Sidebar);
        }
        // Panel boyu, alt çubuk ve minimap diğer alanda değişmiş olabilir.
        a.state = crate::config::State::load();
        a.minimap = a.state.minimap.unwrap_or(a.cfg.minimap);
        a.redraw = true;
    }

    /// Alan listesini, temayı ve ayarları bütün alanlarda aynı tutar.
    fn sync(&mut self) {
        let spaces: Vec<(u64, String, PathBuf)> = self
            .apps
            .iter()
            .filter(|(_, a)| !a.empty)
            .map(|(i, a)| (*i, space_name(&a.root), a.root.clone()))
            .collect();
        let dirty: Vec<(u64, Vec<String>)> =
            self.apps.iter().map(|(i, a)| (*i, a.dirty_names())).collect();
        let runs = self.apps.iter().filter(|x| x.1.is_running()).count();
        let (theme, rev) = (self.apps[self.active].1.theme.id, self.apps[self.active].1.cfg_rev);
        let front = self.apps[self.active].0;
        for (i, a) in &mut self.apps {
            a.front = *i == front;
            a.spaces.clone_from(&spaces);
            a.session.clone_from(&self.session);
            a.other_runs = runs - usize::from(a.is_running());
            a.other_dirty =
                dirty.iter().filter(|(k, _)| k != i).flat_map(|(_, v)| v.clone()).collect();
            if a.theme.id != theme {
                a.apply_theme(theme);
            }
            if a.cfg_rev < rev {
                a.load_config();
                a.cfg_rev = rev;
            }
        }
    }

    /// Mesajı ilgili alana verir; ekranın yenilenmesi gerekiyorsa `true` döner.
    pub fn handle(&mut self, space: u64, m: Msg) -> bool {
        let i = match m {
            // Klavye ve fare hep önde duran alana gider.
            Msg::Input(_) => self.active,
            _ => match self.apps.iter().position(|a| a.0 == space) {
                Some(i) => i,
                // Pencerenin kendisine gelen mesaj; alan kimlikleri 1'den başlar.
                None if space == 0 => self.active,
                None => return false,
            },
        };
        let a = &mut self.apps[i].1;
        a.redraw = true;
        a.handle(m);
        let mut draw = std::mem::replace(&mut a.redraw, true) && i == self.active;
        draw |= self.settle();
        draw
    }

    /// Alanın istediği işleri yapar; ekran değiştiyse `true`.
    fn settle(&mut self) -> bool {
        let mut changed = false;
        if let Some(r) = self.app().request.take() {
            changed = true;
            let size = self.app().size;
            match r {
                SpaceReq::SaveSession(..)
                | SpaceReq::NewSession(..)
                | SpaceReq::RenameSession(..)
                    if crate::config::private() =>
                {
                    let t = s!(
                        "Anonim kullanımda oturum kaydedilmez",
                        "Sessions are not saved in private mode"
                    );
                    self.app().say(Level::Info, t);
                }
                SpaceReq::Wipe => {
                    if self.apps.iter().any(|a| !a.1.dirty_names().is_empty()) {
                        let t = s!(
                            "Önce kaydedilmemiş dosyaları kaydet",
                            "Save the unsaved files first"
                        );
                        self.app().say(Level::Bad, t);
                    } else {
                        // Kapanırken düzen yeniden yazılmasın.
                        crate::config::set_private(true);
                        (self.wipe, self.app().quit) = (true, true);
                    }
                }
                SpaceReq::Add(p) => {
                    self.add_restored(p, size);
                }
                SpaceReq::View(host, dir, bin) => {
                    self.add_restored(crate::remote::local(&host, &dir), size);
                    self.app().view_open(host, dir, bin);
                }
                SpaceReq::OpenSession(n, how) => self.switch_session(&n, how),
                SpaceReq::SaveSession(n, over) => self.name_session(n, over),
                SpaceReq::NewSession(n, keep) => self.new_session(n, keep),
                SpaceReq::BlankSession(how) => self.blank_session(how),
                SpaceReq::RenameSession(old, new) => self.rename_session(old, new),
                SpaceReq::DeleteSession(n) => {
                    if self.session.as_ref() == Some(&n) {
                        self.session = None;
                    }
                    let r = Sessions::update(|s| {
                        s.named.remove(&n);
                        if let Some((name, _)) = &mut s.last {
                            name.take_if(|x| *x == n);
                        }
                    });
                    self.report(r);
                    self.app().saved = Sessions::load().list();
                }
                SpaceReq::Next => self.switch((self.active + 1) % self.apps.len()),
                SpaceReq::Switch(id) | SpaceReq::Close(id) => {
                    if let Some(i) = self.apps.iter().position(|a| a.0 == id) {
                        self.switch(i);
                        if matches!(r, SpaceReq::Close(_)) {
                            self.app().ask_close();
                        }
                    }
                }
            }
        }
        if self.app().close {
            changed = true;
            let size = self.app().size;
            let clip = std::mem::replace(&mut self.app().clip, super::Clip::Memory(String::new()));
            self.apps.remove(self.active);
            self.active = self.active.saturating_sub(1);
            if self.apps.is_empty() {
                self.add(None, size);
            }
            self.app().clip = clip;
            self.app().size = size;
        }
        if self.app().quit {
            let save = std::mem::take(&mut self.app().save_others);
            let mut failed = None;
            for (i, (_, a)) in self.apps.iter_mut().enumerate() {
                if save && i != self.active && !a.save_dirty() {
                    failed.get_or_insert(i);
                }
            }
            if let Some(i) = failed {
                // Kaydedilemeyen dosya varsa çıkılmaz, sorunun olduğu alan öne gelir.
                self.app().quit = false;
                self.switch(i);
                return true;
            }
            self.persist();
            for (_, a) in &mut self.apps {
                a.save_session();
                if !save {
                    a.docs.iter().for_each(|d| d.d.remove_recovery());
                }
            }
            self.quit = true;
        }
        self.sync();
        // Düzen değiştiyse kısa süre sonra yazılır; çökmede sekmeler kaybolmaz.
        if !self.quit && self.save_due.is_none() && self.look() != self.shape {
            self.save_due = Some(Instant::now() + Duration::from_secs(2));
        }
        changed
    }

    /// Alanları, bölmeleri ve sekmeleri özetler; imleç hareketi özeti değiştirmez.
    fn look(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        (self.active, &self.session).hash(&mut h);
        for (_, a) in self.apps.iter().filter(|x| !x.1.empty) {
            (&a.root, a.pane, a.panel, a.sidebar).hash(&mut h);
            for p in &a.panes {
                (p.active, p.tabs.len()).hash(&mut h);
                for t in &p.tabs {
                    std::mem::discriminant(t).hash(&mut h);
                    match t {
                        super::Tab::Doc { id, peek, .. } => {
                            peek.mode.hash(&mut h);
                            a.doc(*id).and_then(|d| d.d.path.as_ref()).hash(&mut h)
                        }
                        super::Tab::Image(p, _) => p.hash(&mut h),
                        super::Tab::Hex(x) => x.f.path.hash(&mut h),
                        _ => {}
                    }
                }
            }
        }
        h.finish()
    }

    /// Pencerenin düzenini son pencere olarak, adlıysa oturumuna da yazar.
    pub fn persist(&mut self) {
        (self.shape, self.save_due) = (self.look(), None);
        if crate::config::private() {
            return;
        }
        let mut spaces: Vec<(PathBuf, Session)> = self
            .apps
            .iter()
            .filter(|(_, a)| !a.empty)
            .map(|(_, a)| (a.root.clone(), a.session()))
            .collect();
        // Bütün alanları kapatmak oturumu boşaltmaz.
        if spaces.is_empty() {
            return;
        }
        // Sonradan bulunup açılan klasör iki kez yazılmaz.
        self.missing.retain(|m| spaces.iter().all(|s| s.0 != m.0));
        spaces.extend(self.missing.iter().cloned());
        let v = Saved { spaces, active: self.active, used: sessions::now() };
        let name = self.session.clone();
        let r = Sessions::update(|s| {
            if let Some(n) = &name {
                s.named.insert(n.clone(), v.clone());
            }
            s.last = Some((name, v));
        });
        self.report(r);
    }

    /// Oturum yazma hatasını bildirir.
    fn report(&mut self, r: std::io::Result<()>) {
        if let Err(e) = r {
            self.app().say(
                Level::Bad,
                f!(
                    "Oturum kaydedilemedi: {}",
                    "Could not save the session: {}",
                    crate::document::io_text(&e)
                ),
            );
        }
    }

    /// Klasörü son bırakıldığı sekmelerle açar; zaten açıksa yalnızca ona geçer.
    pub fn add_restored(&mut self, root: PathBuf, size: (u16, u16)) {
        let new = !self.apps.iter().any(|(_, a)| !a.empty && a.root == root);
        // Oturumda sonradan bağlanan uzak alan kendi düzeniyle açılır.
        let saved = self.missing.iter().position(|m| m.0 == root).map(|i| self.missing.remove(i).1);
        let front = self.apps.get_mut(self.active);
        let queue = front.map(|a| std::mem::take(&mut a.1.far.queue)).unwrap_or_default();
        let a = self.add(Some(root), size);
        match saved.filter(|_| new) {
            Some(s) => a.restore(&s),
            None if new => a.restore_session(),
            None => {}
        }
        a.far.queue = queue;
        a.ssh_next();
        for (p, at) in std::mem::take(&mut self.carry) {
            self.app().open(&p, Some(at));
        }
    }

    /// Kaydedilmiş düzeni açar. Bulunamayan klasörler bildirilir, kayıtta kalır.
    pub fn open_saved(&mut self, name: Option<String>, v: Saved, size: (u16, u16)) {
        let front = v.spaces.get(v.active).map(|s| s.0.clone());
        self.session = name;
        self.missing.clear();
        let mut queue = Vec::new();
        for (root, s) in v.spaces {
            // Uzak alan bağlandıktan sonra açılır; o zamana kadar kayıtta durur.
            if crate::remote::parse(&root).is_some() && crate::remote::at(&root).is_none() {
                queue.push(root.clone());
                self.missing.push((root, s));
            } else if root.is_dir() {
                let new = !self.apps.iter().any(|(_, a)| !a.empty && a.root == root);
                let a = self.add(Some(root), size);
                if new {
                    a.restore(&s);
                }
            } else {
                self.missing.push((root, s));
            }
        }
        if self.apps.is_empty() {
            self.add(None, size);
        }
        if let Some(i) = self.apps.iter().position(|(_, a)| Some(&a.root) == front.as_ref()) {
            self.switch(i);
        }
        let gone = |m: &&(PathBuf, Session)| !queue.contains(&m.0);
        if self.missing.iter().any(|m| gone(&m)) {
            let v: Vec<String> =
                self.missing.iter().filter(gone).map(|m| super::menus::short(&m.0)).collect();
            self.app()
                .say(Level::Bad, f!("Klasör bulunamadı: {}", "Folder not found: {}", v.join(", ")));
        }
        self.app().far.queue = queue;
        self.app().ssh_next();
        self.sync();
    }

    /// Başka oturuma geçer; `how` şimdiki değişikliklere ne yapılacağını söyler.
    fn switch_session(&mut self, name: &str, how: Option<bool>) {
        let all = Sessions::load();
        let Some(name) = all.find(name).map(String::from) else {
            let n = name;
            return self
                .app()
                .say(Level::Bad, f!("{n} adında oturum yok", "There is no session named {n}"; n));
        };
        if self.session.as_ref() == Some(&name) {
            return self
                .app()
                .say(Level::Info, f!("{name} zaten açık", "{name} is already open"; name));
        }
        let t = f!("{name} oturumuna geçilsin mi?", "Switch to the session {name}?"; name);
        if self.leave(t, how, false, |save| Act::OpenSession(name.clone(), Some(save))) {
            let v = all.named[&name].clone();
            self.replace(Some(name), v);
        }
    }

    /// Açık oturumdan ayrılıp adsız, boş pencereye geçer. Adlı oturum son hâliyle kayıtlı kalır.
    fn blank_session(&mut self, how: Option<bool>) {
        let open = self.apps.iter().any(|(_, a)| !a.empty || !a.docs.is_empty());
        if !open && self.session.is_none() {
            let t = s!("Pencere zaten boş", "The window is already empty");
            return self.app().say(Level::Info, t);
        }
        // Adsız pencerenin düzeni bir oturumda durmaz; kapatmadan önce kaydetme yolu sunulur.
        let unnamed = self.session.is_none() && !crate::config::private();
        let t = match &self.session {
            Some(n) => {
                f!("{n} oturumundan ayrılıp boş oturuma geçilsin mi?", "Leave the session {n} for an empty one?"; n)
            }
            None => s!(
                "Boş oturuma geçilsin mi?\nAçık klasörler bir oturuma kaydedilmemiş.",
                "Switch to an empty session?\nThe open folders are not saved in a session."
            )
            .into(),
        };
        if self.leave(t, how, unnamed, |save| Act::BlankSession(Some(save))) {
            self.replace(None, Saved::default());
        }
    }

    /// Penceredeki her şeyin kapanmasına izin var mı. Kaydedilmemiş dosya ya da terminal varsa (`ask` ise
    /// her zaman) sorar ve `false` döner; yanıt `act` işiyle geri gelir.
    fn leave(
        &mut self,
        mut t: String,
        how: Option<bool>,
        ask: bool,
        act: impl Fn(bool) -> Act,
    ) -> bool {
        let dirty: Vec<String> = self.apps.iter().flat_map(|(_, a)| a.dirty_names()).collect();
        let terms: usize = self.apps.iter().map(|(_, a)| a.terms.len()).sum();
        if how.is_none() && (ask || !dirty.is_empty() || terms > 0) {
            if terms > 0 {
                t += &f!(
                    "\n{} terminal ve içinde çalışanlar da kapanır.",
                    "\n{} terminals and what runs in them will close too.",
                    terms
                );
            }
            let mut v = vec![(s!("Vazgeç", "Cancel"), Act::None)];
            if ask {
                let save = Act::Cmd(crate::keymap::Command::SaveSession);
                v.insert(0, (s!("Oturumu kaydet…", "Save session…"), save));
            }
            if dirty.is_empty() {
                v.insert(0, (s!("Geç", "Switch"), act(false)));
            } else {
                t += &f!("\nKaydedilmemiş: {}", "\nUnsaved: {}", dirty.join(", "));
                v.insert(0, (s!("Kaydetmeden geç", "Switch without saving"), act(false)));
                v.insert(0, (s!("Kaydet ve geç", "Save and switch"), act(true)));
            }
            self.app().confirm(t, v);
            return false;
        }
        if how == Some(true)
            && let Some(i) = (0..self.apps.len()).find(|i| !self.apps[*i].1.save_dirty())
        {
            // Kaydedilemeyen dosya varsa geçilmez, sorunun olduğu alan öne gelir.
            self.switch(i);
            return false;
        }
        true
    }

    /// Açık düzeni kaydedip kapatır, yerine `v` penceresini açar.
    fn replace(&mut self, name: Option<String>, v: Saved) {
        self.persist();
        for (_, a) in &mut self.apps {
            a.save_session();
            a.docs.iter().for_each(|d| d.d.remove_recovery());
        }
        let size = self.app().size;
        let clip = std::mem::replace(&mut self.app().clip, super::Clip::Memory(String::new()));
        let old = std::mem::take(&mut self.apps);
        self.active = 0;
        self.carry.clear();
        self.open_saved(name, v, size);
        self.app().clip = clip;
        self.persist();
        drop(old);
    }

    /// Adı verilen oturumu oluşturup geçer; açık klasör varsa taşınıp taşınmayacağını sorar.
    fn new_session(&mut self, name: String, keep: Option<bool>) {
        if Sessions::load().find(&name).is_some() {
            return self.taken(&name);
        }
        let open = self.apps.iter().any(|(_, a)| !a.empty);
        if keep.is_none() && open {
            let act = |k| Act::NewSession(name.clone(), Some(k));
            return self.app().confirm(
                f!("{name} neyle başlasın?", "What should {name} start with?"; name),
                vec![
                    (s!("Açık klasörlerle", "Open folders"), act(true)),
                    (s!("Boş", "Empty"), act(false)),
                    (s!("Vazgeç", "Cancel"), Act::None),
                ],
            );
        }
        if keep == Some(true) {
            self.persist();
            return self.name_session(name, false);
        }
        let v = Saved { used: sessions::now(), ..Default::default() };
        let r = Sessions::update(|s| {
            s.named.insert(name.clone(), v);
        });
        self.report(r);
        self.switch_session(&name, None);
    }

    /// Ad başka bir oturumda kullanılıyor.
    fn taken(&mut self, n: &str) {
        let t = f!("{n} adında oturum var.", "There is already a session named {n}."; n);
        self.app().say(Level::Bad, t);
    }

    /// Oturumun adını değiştirir; içeriği aynı kalır.
    fn rename_session(&mut self, old: String, new: String) {
        let all = Sessions::load();
        // Yalnızca harf büyüklüğü değişebilir.
        if all.find(&new).is_some_and(|n| n != old) {
            return self.taken(&new);
        }
        if new == old {
            return;
        }
        let r = Sessions::update(|s| {
            if let Some(v) = s.named.remove(&old) {
                s.named.insert(new.clone(), v);
            }
            if let Some((Some(n), _)) = &mut s.last
                && *n == old
            {
                n.clone_from(&new);
            }
        });
        self.report(r);
        if self.session.as_ref() == Some(&old) {
            self.session = Some(new.clone());
        }
        self.app().saved = Sessions::load().list();
        self.app().say(Level::Good, f!("Oturum: {new}", "Session: {new}"; new));
    }

    /// Oturuma ad verir; ad kullanılıyorsa üzerine yazmayı sorar.
    fn name_session(&mut self, name: String, over: bool) {
        if !over
            && self.session.as_ref() != Some(&name)
            && Sessions::load().named.contains_key(&name)
        {
            let act = Act::SaveSession(name.clone(), true);
            return self.app().confirm(
                f!("{name} adında oturum var.", "There is already a session named {name}."; name),
                vec![(s!("Vazgeç", "Cancel"), Act::None), (s!("Üzerine yaz", "Overwrite"), act)],
            );
        }
        self.app().say(Level::Good, f!("Oturum: {name}", "Session: {name}"; name));
        self.session = Some(name);
        self.persist();
    }

    /// Bütün alanların en yakın zamanlayıcısı.
    pub fn deadline(&self) -> Option<Instant> {
        self.apps.iter().filter_map(|(_, a)| a.deadline()).chain(self.save_due).min()
    }

    /// Zamanı gelen işleri yapar ve oturumu saklar.
    pub fn tick(&mut self) {
        self.apps.iter_mut().for_each(|(_, a)| a.tick());
        if self.save_due.is_some_and(|t| t <= Instant::now()) {
            self.persist();
        }
    }

    /// Öndeki alanı çizer.
    pub fn draw(&mut self, f: &mut Frame) {
        self.app().draw(f);
    }
}

/// Çalışma alanının listede görünen adı; uzak alanda sunucusu da yazar.
fn space_name(root: &Path) -> String {
    match crate::remote::parse(root) {
        Some((h, d)) if d == "/" => format!("⇄ {h}"),
        Some((h, _)) => format!("⇄ {} · {h}", name(root)),
        None => name(root),
    }
}

/// Yolun son parçası.
pub fn name(p: &Path) -> String {
    p.file_name()
        .map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}
