//! Belgeleri kaydetme, kapatma, silme ve yeniden adlandırma.

use super::overlay::Ask;
use super::*;
use crate::document::{SaveError, io_text};
use crate::text::indent;
use crate::{f, s};

impl App {
    /// Belgeyi kaydeder; yolu yoksa ya da diskte değiştiyse sorar.
    pub fn save(&mut self, id: u64, force: bool) -> bool {
        if self.save_later(id) {
            return false;
        }
        let auto = self.cfg.format_on_save;
        let Some(d) = self.doc_mut(id) else { return false };
        if auto {
            let ext = d.d.ext();
            if indent::brace_language(&ext) {
                let keep = d.d.buffer.carets().to_vec();
                d.d.buffer.single_caret();
                let (l, c) = d.d.buffer.line_col(d.d.buffer.primary().head);
                if d.d.buffer.restructure(true) {
                    let p = d.d.buffer.pos_at(l, c);
                    d.d.buffer.set_caret(p, false);
                } else {
                    d.d.buffer.set_carets(keep);
                }
            }
        }
        match d.d.save(force) {
            Ok(()) => {
                self.saved(id);
                true
            }
            Err(e) => {
                self.save_failed(id, e);
                false
            }
        }
    }

    /// `Ctrl+S`: uzak dosyayı arka planda yazar, ekran ağı beklemez. Ötekiler hemen kaydedilir.
    pub fn save_soon(&mut self, id: u64) {
        let far = self.doc(id).and_then(|d| d.d.path.as_ref()).is_some_and(|p| self.is_far(p));
        if !far || self.cfg.format_on_save {
            self.save(id, false);
            return;
        }
        if self.save_later(id) {
            return;
        }
        let Some(d) = self.doc(id) else { return };
        let w = match d.d.save_begin() {
            Ok(w) => w,
            Err(e) => return self.save_failed(id, e),
        };
        let name = d.d.name();
        self.say(Level::Info, f!("{name} kaydediliyor…", "Saving {name}…"; name));
        self.job(
            move || (w.write(), w),
            move |a, (r, w)| match r {
                Ok(()) => {
                    if let Some(d) = a.doc_mut(id) {
                        d.d.save_end(&w);
                        a.saved(id);
                    }
                }
                Err(SaveError::Conflict) => {
                    if let Some(d) = a.doc_mut(id) {
                        d.d.conflict = true;
                    }
                    a.save_failed(id, SaveError::Conflict);
                }
                // Yazarken bağlantı koptuysa metin bekletilir.
                Err(e) => {
                    if !a.save_later(id) {
                        a.save_failed(id, e);
                    }
                }
            },
        );
    }

    /// Kaydedilen dosyayı Git'e, sunuculara ve ayarlara yansıtır.
    fn saved(&mut self, id: u64) {
        let Some(d) = self.doc_mut(id) else { return };
        d.d.marks.clear();
        let (name, path, text) = (d.d.name(), d.d.path.clone(), d.d.buffer.text());
        if let Some(p) = path {
            self.mark_own(&p);
            self.breakpoints_saved(&p);
            self.hot_saved(&p);
            for c in self.lsp.values_mut() {
                c.saved(&p, &text);
            }
            if App::is_config(&p) {
                self.reload_config();
            } else {
                self.say(Level::Good, f!("{name} kaydedildi", "{name} saved"; name));
            }
        }
        self.after_edit();
        self.refresh_git();
    }

    /// Kaydedilemeyen belge için nedeni söyler ya da sorar.
    fn save_failed(&mut self, id: u64, e: SaveError) {
        let name = self.doc(id).map(|d| d.d.name()).unwrap_or_default();
        match e {
            SaveError::NoPath => self.ask_save_as(id, false),
            SaveError::Conflict => self.say(Level::Bad, f!("{name} bu sırada dışarıdan değişti. Üstteki çubuktan seç.", "{name} changed on disk meanwhile. Choose from the bar above."; name)),
            SaveError::Unmappable(e) => self.confirm(
                f!("{name} içinde {e} ile yazılamayan karakter var.\nDosya UTF-8 olarak kaydedilsin mi?", "{name} has characters that {e} cannot store.\nSave the file as UTF-8?"; name, e),
                vec![(s!("UTF-8 kaydet", "Save as UTF-8"), Act::SaveUtf8(id)), (s!("Vazgeç", "Cancel"), Act::None)],
            ),
            SaveError::ReadOnly => self.say(Level::Bad, f!("{name}: kodlama tam çözülemediği için kaydedilmedi. \"Farklı kaydet\" kullanılabilir.", "{name}: not saved because its encoding could not be read exactly. Use \"Save as\" instead."; name)),
            SaveError::Io(e) => self.say(Level::Bad, f!("{name} kaydedilemedi: {}", "Could not save {name}: {}", io_text(&e); name)),
        }
    }

    /// Kaydedilecek yolu sorar; `close` ise kaydettikten sonra belge kapanır.
    pub(super) fn ask_save_as(&mut self, id: u64, close: bool) {
        let v =
            self.doc(id).and_then(|d| d.d.path.as_ref()).map(|p| self.rel(p)).unwrap_or_default();
        self.prompt(
            s!("Farklı kaydet", "Save as"),
            &v,
            Ask::SaveAs(id, close),
            s!("Proje köküne göre veya tam yol", "Relative to the project or a full path"),
        );
    }

    /// Sekmeyi kapatır; kaydedilmemiş değişiklik varsa sorar.
    pub fn close_tab(&mut self, pane: usize, i: usize) {
        let Some(t) = self.panes.get(pane).and_then(|p| p.tabs.get(i)) else { return };
        if let Tab::Hex(h) = t
            && h.f.dirty() > 0
        {
            let name = shell::name(&h.f.path);
            (self.pane, self.panes[pane].active) = (pane, i);
            return self.confirm(
                f!("{name} kaydedilmedi.", "{name} is not saved."; name),
                vec![
                    (s!("Kaydet", "Save"), Act::HexClose(true)),
                    (s!("Kaydetmeden kapat", "Close without saving"), Act::HexClose(false)),
                    (s!("Vazgeç", "Cancel"), Act::None),
                ],
            );
        }
        if let Tab::Doc { id, .. } = t {
            let id = *id;
            let others = self
                .panes
                .iter()
                .flat_map(|p| &p.tabs)
                .filter(|t| matches!(t, Tab::Doc { id: i, .. } if *i == id))
                .count()
                > 1;
            if !others {
                let Some(d) = self.doc(id) else { return };
                if d.d.is_dirty() {
                    let name = d.d.name();
                    self.confirm(
                        f!("{name} kaydedilmedi.", "{name} is not saved."; name),
                        vec![
                            (s!("Kaydet", "Save"), Act::SaveThenClose(id)),
                            (
                                s!("Kaydetmeden kapat", "Close without saving"),
                                Act::CloseDocs(vec![id]),
                            ),
                            (s!("Vazgeç", "Cancel"), Act::None),
                        ],
                    );
                    return;
                }
                return self.remove_doc(id);
            }
        }
        let p = &mut self.panes[pane];
        p.tabs.remove(i);
        if p.active > i || p.active >= p.tabs.len() {
            p.active = p.active.saturating_sub(1);
        }
        self.tidy_panes();
    }

    /// Kaydedilmemiş dosya ya da çalışan süreç varsa sorarak çıkar.
    pub fn ask_quit(&mut self) {
        let mut v = self.dirty_names();
        v.extend(self.other_dirty.iter().cloned());
        let runs = usize::from(self.is_running()) + self.other_runs;
        if v.is_empty() && runs == 0 {
            self.quit = true;
            return;
        }
        if v.is_empty() {
            return self.confirm(
                s!(
                    "▶ ile başlatılan program hâlâ çalışıyor. Çıkarsan o da kapanır.",
                    "The program started with ▶ is still running. Quitting closes it too."
                ),
                vec![
                    (s!("Vazgeç", "Cancel"), Act::None),
                    (s!("Kapat ve çık", "Close it and quit"), Act::ForceQuit),
                ],
            );
        }
        self.confirm(
            f!(
                "Kaydedilmemiş {} dosya var:\n{}",
                "{} unsaved files:\n{}",
                v.len(),
                v.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
            ),
            vec![
                (s!("Kaydet ve çık", "Save and quit"), Act::SaveAllQuit),
                (s!("Kaydetmeden çık", "Quit without saving"), Act::ForceQuit),
                (s!("Vazgeç", "Cancel"), Act::None),
            ],
        );
    }

    /// Belgeyi yeni yola kaydeder.
    pub fn save_as(&mut self, id: u64, p: PathBuf, close: bool) {
        let Some(i) = self.docs.iter().position(|d| d.d.id == id) else { return };
        let d = &mut self.docs[i];
        d.d.remove_recovery();
        let old = d.d.path.clone();
        d.d.path = Some(p.clone());
        let ro = std::mem::take(&mut d.d.read_only);
        if ro {
            // Çözülemeyen kodlama yeni dosyada UTF-8 olur; asıl dosyaya dokunulmaz.
            d.d.encoding = crate::document::Encoding::Utf8 { bom: false };
        }
        if self.save(id, true) {
            if let Some(i) = self.docs.iter().position(|d| d.d.id == id) {
                self.set_path(i, p);
            }
            self.tree.refresh();
            let _ = self.project.send(ProjectCmd::Rescan);
            if close {
                self.remove_doc(id);
            }
        } else if let Some(d) = self.doc_mut(id) {
            d.d.path = old;
            d.d.read_only = ro;
        }
    }

    /// Belgenin yolunu değiştirir ve bağlı kayıtları yeniler.
    pub(super) fn set_path(&mut self, i: usize, p: PathBuf) {
        let d = &mut self.docs[i];
        if let Some(o) = &d.d.path {
            for c in self.lsp.values_mut() {
                c.close(o);
            }
        }
        d.d.path = Some(p);
        d.lsp_at = 0;
        let id = d.d.id;
        self.refresh_syntax(id);
        self.load_base(id);
        self.lsp_open(id);
    }

    /// Dosyayı çöp kutusuna taşır; açıksa sekmesini kapatır.
    pub(super) fn delete(&mut self, p: &Path) {
        self.mark_own(p);
        let config = App::is_config(p);
        let note = crate::notes::replaces(p);
        let r = if self.no_trash(p) {
            let dir = p.symlink_metadata().is_ok_and(|m| m.is_dir());
            if dir { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
                .map_err(|e| io_text(&e))
        } else {
            filer::to_trash(p)
        };
        match r {
            Ok(()) => {
                self.say(Level::Good, f!("{} silindi", "{} deleted", self.rel(p)));
                // Kaydedilmemiş metni olan sekme açık kalır.
                let ids: Vec<u64> = self
                    .docs
                    .iter()
                    .filter(|d| {
                        d.d.path.as_ref().is_some_and(|x| x.starts_with(p)) && !d.d.is_dirty()
                    })
                    .map(|d| d.d.id)
                    .collect();
                ids.into_iter().for_each(|i| self.remove_doc(i));
                if config {
                    self.reload_config();
                }
                // Geri gelen not gösterilir.
                if let Some(id) = p.file_stem().filter(|_| note) {
                    self.note_open(&id.to_string_lossy());
                }
            }
            Err(e) => self.say(Level::Bad, f!("Silinemedi: {e}", "Could not delete: {e}"; e)),
        }
        self.tree.refresh();
        let _ = self.project.send(ProjectCmd::Rescan);
        self.refresh_git();
    }

    /// Sözdizimini yoldan yeniden bulur ve belgeyi baştan renklendirir.
    pub fn refresh_syntax(&mut self, id: u64) {
        let Some(d) = self.docs.iter_mut().find(|d| d.d.id == id) else { return };
        if d.d.buffer.rope().len_bytes() > syntax::MAX_BYTES {
            return;
        }
        let text = d.d.buffer.text();
        d.syntax = syntax::syntax_of(d.d.path.as_deref(), &text).map(|s| s.name.as_str());
        if let Some(s) = d.syntax {
            let view = 0..d.hl_view.end.max(80);
            self.high.send(Req::Update {
                doc: id,
                version: d.d.buffer.version(),
                rope: d.d.buffer.rope().clone(),
                syntax: s,
                from: 0,
                view,
            });
        }
    }
}
