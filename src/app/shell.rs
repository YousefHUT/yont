//! Açık çalışma alanlarını tutar. Her alanın kendi sekmeleri, terminalleri, Git ve graf durumu vardır;
//! arka plandaki alan mesajlarını işlemeyi sürdürür.

use super::{App, SpaceReq};
use crate::{Msg, Tx};
use ratatui::Frame;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Instant;

pub struct Shell {
    pub apps: Vec<(u64, App)>,
    pub active: usize,
    pub quit: bool,
    tx: Sender<(u64, Msg)>,
    next: u64,
}

impl Shell {
    pub fn new(tx: Sender<(u64, Msg)>) -> Self {
        Self { apps: Vec::new(), active: 0, quit: false, tx, next: 1 }
    }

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
        let blank = self.apps.iter().position(|(_, a)| {
            a.empty && a.docs.iter().all(|d| !d.d.is_dirty()) && a.terms.is_empty()
        });
        self.apps.push((id, a));
        let last = self.apps.len() - 1;
        if self.apps.len() > 1 {
            self.switch(last);
        }
        if let Some(i) = blank {
            self.apps.remove(i);
            self.active = self.apps.len() - 1;
        }
        self.sync();
        self.app()
    }

    fn switch(&mut self, i: usize) {
        if i == self.active || i >= self.apps.len() {
            return;
        }
        let (clip, size, mouse) = {
            let a = &mut self.apps[self.active].1;
            (std::mem::replace(&mut a.clip, super::Clip::Memory(String::new())), a.size, a.mouse)
        };
        self.active = i;
        let a = &mut self.apps[i].1;
        (a.clip, a.size, a.mouse) = (clip, size, mouse);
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
            .map(|(i, a)| (*i, name(&a.root), a.root.clone()))
            .collect();
        let dirty: Vec<(u64, Vec<String>)> =
            self.apps.iter().map(|(i, a)| (*i, a.dirty_names())).collect();
        let (theme, rev) = (self.apps[self.active].1.theme.id, self.apps[self.active].1.cfg_rev);
        for (i, a) in &mut self.apps {
            a.spaces.clone_from(&spaces);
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

    fn settle(&mut self) -> bool {
        let mut changed = false;
        if let Some(r) = self.app().request.take() {
            changed = true;
            let size = self.app().size;
            match r {
                SpaceReq::Add(p) => {
                    self.add(Some(p), size).restore_session();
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
            for (_, a) in &mut self.apps {
                a.save_session();
                if !save {
                    a.docs.iter().for_each(|d| d.d.remove_recovery());
                }
            }
            self.quit = true;
        }
        self.sync();
        changed
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.apps.iter().filter_map(|(_, a)| a.deadline()).min()
    }

    pub fn tick(&mut self) {
        self.apps.iter_mut().for_each(|(_, a)| a.tick());
    }

    pub fn draw(&mut self, f: &mut Frame) {
        self.app().draw(f);
    }
}

pub fn name(p: &Path) -> String {
    p.file_name()
        .map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}
