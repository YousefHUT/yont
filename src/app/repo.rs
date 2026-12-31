//! Git işleri: commit, dal, değişiklik görünümü.

use super::overlay::{Item, Kind, Overlay, Picker};
use super::viewer::{Source, Viewer};
use super::*;
use crate::document::{SaveError, io_text};
use crate::{f, s};

impl App {
    /// Git işini arka planda yapar, bitince sonucu bildirir.
    pub(super) fn git_op(
        &mut self,
        busy: &'static str,
        ok: impl Fn(&str) -> String + Send + 'static,
        f: impl FnOnce(&Path, &Status) -> Result<String, String> + Send + 'static,
    ) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        if self.git_busy.is_some() {
            return self.say(
                Level::Info,
                s!("Önceki Git işlemi sürüyor", "The previous Git action is still running"),
            );
        }
        self.git_busy = Some(busy);
        self.job(
            move || f(&g.top, &g),
            move |a, r| {
                a.git_busy = None;
                match r {
                    Ok(s) => {
                        let m = ok(&s);
                        if !m.is_empty() {
                            a.say(Level::Good, m);
                        }
                    }
                    Err(e) => a.say(Level::Bad, format!("Git: {e}")),
                }
                a.refresh_git();
                a.refresh_viewers();
            },
        );
    }

    /// Fetch, pull ya da push çalıştırır.
    pub(super) fn remote(&mut self, op: &'static str) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        if self.git_busy.is_some() {
            return;
        }
        self.git_busy = Some(op);
        self.mark_quiet();
        self.job(
            move || git::remote(&g.top, op, &g),
            move |a, r| {
                a.git_busy = None;
                a.mark_quiet();
                match r {
                    Ok(_) => a.say(Level::Good, f!("{op} tamamlandı", "{op} finished"; op)),
                    Err(e) if git::needs_auth(&e) => a.confirm(
                        f!("git {op} kimlik bilgisi istiyor.\nKomut terminalde çalıştırılsın mı? Parolayı orada sen yazarsın.", "git {op} asks for credentials.\nRun it in the terminal? You type the password there."; op),
                        vec![(s!("Terminalde çalıştır", "Run in terminal"), Act::RunInTerminal(format!("git {op}"))), (s!("Vazgeç", "Cancel"), Act::None)],
                    ),
                    Err(e) => a.say(Level::Bad, format!("git {op}: {e}")),
                }
                a.refresh_git();
            },
        );
    }

    /// Paneldeki mesajla commit atar; mesaj boşsa alana odaklanır.
    pub fn commit_now(&mut self) {
        let m = self.commit.text();
        if m.trim().is_empty() {
            self.commit_focus = true;
            return self
                .say(Level::Info, s!("Önce commit mesajı yaz", "Write a commit message first"));
        }
        let Some(g) = &self.git else { return };
        if !g.entries.iter().any(|e| e.staged()) {
            return self.say(
                Level::Info,
                s!(
                    "Hazırlanan dosya yok. Değişenlerin yanındaki + ile ekle.",
                    "Nothing staged. Use the + next to a changed file."
                ),
            );
        }
        self.git_busy = Some("commit");
        let top = g.top.clone();
        self.job(
            move || git::commit(&top, &m),
            |a, r| {
                a.git_busy = None;
                match r {
                    Ok(s) => {
                        a.commit = Buffer::from_text("");
                        a.commit_focus = false;
                        a.say(Level::Good, format!("Commit: {s}"));
                    }
                    // Mesaj kutuda kalır; kanca hatasından sonra yeniden yazılmaz.
                    Err(e) => a.say(Level::Bad, f!("Commit olmadı: {e}", "Commit failed: {e}"; e)),
                }
                a.refresh_git();
            },
        );
    }

    /// Dal değiştirme ve oluşturma listesi.
    pub(super) fn branch_menu(&mut self) {
        let Some(g) = self.git.clone() else {
            return self.say(
                Level::Bad,
                s!("Burası bir Git deposu değil", "This is not a Git repository"),
            );
        };
        self.job(
            move || (git::branches(&g.top), g.branch),
            |a, (r, cur)| match r {
                Ok(v) => {
                    let items = v
                        .into_iter()
                        .map(|b| {
                            Item::new(
                                b.clone(),
                                if b == cur { s!("şu anki", "current") } else { "" },
                                Act::Branch(b, false),
                            )
                        })
                        .collect();
                    let mut p = Picker::list(
                        s!("Dal seç veya yeni ad yaz", "Pick a branch or type a new name"),
                        items,
                    );
                    p.kind = Kind::Branches;
                    a.overlay = Some(Overlay::Pick(p));
                    a.refilter();
                }
                Err(e) => a.say(Level::Bad, e),
            },
        );
    }

    /// Görünümü sekmede açar; aynı dosyanın farkı açıksa onu yeniler.
    pub(super) fn show_viewer(&mut self, v: Viewer) {
        self.drawer = false;
        for (k, p) in self.panes.iter_mut().enumerate() {
            for (i, t) in p.tabs.iter_mut().enumerate() {
                let same = |o: &Viewer| match (&o.commit, &v.commit) {
                    (Some(a), Some(b)) => a.0.id == b.0.id,
                    (None, None) => o.title == v.title,
                    _ => false,
                };
                if let Tab::View(o) = t
                    && same(o)
                {
                    let (scroll, sel) = (o.scroll, o.sel.min(v.lines.len() - 1));
                    **o = v;
                    if o.commit.is_none() {
                        (o.scroll, o.sel) = (scroll, sel);
                    }
                    p.active = i;
                    self.pane = k;
                    return;
                }
            }
        }
        self.push_tab(Tab::View(Box::new(v)));
        self.focus = Focus::Editor;
    }

    /// Dosyanın farkını hesaplayıp gösterir.
    pub(super) fn open_diff(&mut self, path: PathBuf, source: Source, show: bool) {
        let top = self.git.as_ref().map(|g| g.top.clone());
        let r = top.as_ref().map(|t| project::rel(t, &path)).unwrap_or_default();
        let snap = self.snaps.get(&path).cloned();
        let mine = self
            .docs
            .iter()
            .find(|d| d.d.path.as_deref() == Some(&path))
            .map(|d| d.d.buffer.text());
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let title = match source {
            Source::Staged => f!("{name} (hazır)", "{name} (staged)"; name),
            Source::Change => f!("{name} (değişim)", "{name} (changes)"; name),
            Source::Disk => format!("{name} (disk)"),
            _ => f!("{name} (fark)", "{name} (diff)"; name),
        };
        let (t, src, p) = (self.theme, source.clone(), path.clone());
        self.job(
            move || {
                let disk = || {
                    Document::open(0, &p, &Config::default())
                        .map(|d| d.buffer.text())
                        .unwrap_or_default()
                };
                let norm =
                    |s: Option<String>| Arc::new(s.unwrap_or_default().replace("\r\n", "\n"));
                let top = top.as_deref();
                let (old, new) = match src {
                    Source::Staged => (
                        norm(top.and_then(|t| git::head_text(t, &r))),
                        norm(top.and_then(|t| git::index_text(t, &r))),
                    ),
                    Source::Change => (
                        snap.unwrap_or_else(|| norm(top.and_then(|t| git::head_text(t, &r)))),
                        Arc::new(disk()),
                    ),
                    Source::Disk => (Arc::new(mine.unwrap_or_default()), Arc::new(disk())),
                    _ => (norm(top.and_then(|t| git::index_text(t, &r))), Arc::new(disk())),
                };
                Viewer::diff(title, p, src, old, new, &t)
            },
            move |a, v| {
                let open = a
                    .panes
                    .iter()
                    .flat_map(|p| &p.tabs)
                    .any(|t| matches!(t, Tab::View(o) if o.title == v.title));
                if show || open {
                    a.show_viewer(v);
                }
            },
        );
    }

    /// Commit sayfasında dosyanın farkını aynı sekmede açar ya da listeye döner.
    pub(super) fn commit_file(&mut self, i: Option<usize>) {
        let t = self.theme;
        let p = &mut self.panes[self.pane];
        let Some(Tab::View(v)) = p.tabs.get_mut(p.active) else { return };
        let Some((c, open)) = v.commit.clone() else { return };
        let back = if open.is_none() { (v.scroll, v.sel) } else { v.back };
        let Some(i) = i else {
            let mut n = Viewer::commit(c, &t);
            (n.scroll, n.sel) = back;
            **v = n;
            return;
        };
        let (Some(f), Some(top)) =
            (c.files.get(i).cloned(), self.git.as_ref().map(|g| g.top.clone()))
        else {
            return;
        };
        // Hızlı ileri geri basışlarda son istenen dosya geçerlidir.
        if open.is_some() {
            v.commit = Some((c.clone(), Some(i)));
        }
        v.wanted = Some(i);
        let id = c.id.clone();
        self.job(
            move || {
                let name = f.path.rsplit('/').next().unwrap_or(&f.path);
                let title = format!("{name} @ {}", c.short);
                let path = top.join(&f.path);
                let mut v = if f.count.is_none() {
                    let s = s!(
                        "\n İkili dosya, satır farkı yok.",
                        "\n Binary file, no line differences."
                    );
                    let mut v = Viewer::text(title, s, &t);
                    v.path = Some(path);
                    v
                } else {
                    let (a, b) = git::commit_texts(&top, &c, &f);
                    Viewer::diff(title, path, Source::Commit, Arc::new(a), Arc::new(b), &t)
                };
                (v.commit, v.back, v.wanted) = (Some((c, Some(i))), back, Some(i));
                v
            },
            move |a, v| {
                // Sekme bu sırada kapandıysa, listeye dönüldüyse ya da başka dosya istendiyse sonuç atılır.
                let tab = a.panes.iter_mut().flat_map(|p| &mut p.tabs).find_map(|t| match t {
                    Tab::View(o)
                        if o.commit
                            .as_ref()
                            .is_some_and(|c| c.0.id == id && o.wanted == Some(i)) =>
                    {
                        Some(o)
                    }
                    _ => None,
                });
                if let Some(o) = tab {
                    **o = v;
                }
            },
        );
    }

    /// Açık fark sekmelerini yeniden hesaplar.
    fn refresh_viewers(&mut self) {
        let v: Vec<(PathBuf, Source)> = self
            .panes
            .iter()
            .flat_map(|p| &p.tabs)
            .filter_map(|t| match t {
                Tab::View(v) if v.commit.is_none() => Some((v.path.clone()?, v.source.clone())),
                _ => None,
            })
            .collect();
        for (p, s) in v {
            self.open_diff(p, s, false);
        }
    }

    /// Etkin sekme fark ya da metin görünümüyse o.
    fn viewer(&self) -> Option<&Viewer> {
        if let Some(Tab::View(v)) = self.tab() { Some(v) } else { None }
    }

    /// Farkın tek parçasını hazırlar; hazırlanmış görünümde parçayı geri çıkarır.
    pub(super) fn hunk_stage(&mut self, i: usize) {
        let Some(v) = self.viewer() else { return };
        let (Some(h), Some(p)) = (v.hunks.get(i).cloned(), v.path.clone()) else { return };
        let (old, new, staged) = (v.old.clone(), v.new.clone(), v.source == Source::Staged);
        let content = if staged {
            git::apply_hunk(&new, &old, &Hunk { old: h.new, new: h.old })
        } else {
            git::apply_hunk(&old, &new, &h)
        };
        self.git_op(
            s!("hazırlama", "staging"),
            |_| String::new(),
            move |top, _| {
                git::stage_text(top, &project::rel(top, &p), &content).map(|()| String::new())
            },
        );
    }

    /// Farkın tek parçasını dosyada eski haline döndürür.
    pub(super) fn hunk_revert(&mut self, i: usize) {
        let Some(v) = self.viewer() else { return };
        let (Some(h), Some(p)) = (v.hunks.get(i).cloned(), v.path.clone()) else { return };
        let (old, new) = (v.old.clone(), v.new.clone());
        let source = v.source.clone();
        if old.contains('\u{fffd}') {
            return self.say(
                Level::Bad,
                s!(
                    "Eski sürümün kodlaması çözülemedi, parça geri alınamıyor",
                    "The old version could not be decoded, so this hunk cannot be reverted"
                ),
            );
        }
        let text = git::apply_hunk(&new, &old, &Hunk { old: h.new, new: h.old });
        let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(&p)).map(|d| d.d.id);
        if let Some(id) = id {
            let d = self.doc_mut(id).unwrap();
            if d.d.is_dirty() {
                return self.say(
                    Level::Info,
                    s!(
                        "Önce dosyadaki kaydedilmemiş değişiklikleri kaydet",
                        "Save your unsaved edits in this file first"
                    ),
                );
            }
            if d.d.buffer.text() != *new {
                self.say(
                    Level::Info,
                    s!(
                        "Dosya bu arada değişti, fark yenilendi",
                        "The file changed meanwhile, diff refreshed"
                    ),
                );
                return self.open_diff(p, source, false);
            }
            d.d.buffer.reload(&text);
            d.d.buffer.mark_unsaved();
            self.after_edit();
            if !self.save(id, false) {
                return;
            }
        } else {
            let Ok(mut d) = Document::open(0, &p, &self.cfg) else { return };
            if d.buffer.text() != *new {
                self.say(
                    Level::Info,
                    s!(
                        "Dosya bu arada değişti, fark yenilendi",
                        "The file changed meanwhile, diff refreshed"
                    ),
                );
                return self.open_diff(p, source, false);
            }
            d.buffer.reload(&text);
            d.buffer.mark_unsaved();
            self.mark_own(&p);
            match d.save(false) {
                Ok(()) => {}
                Err(SaveError::Io(e)) => {
                    return self.say(
                        Level::Bad,
                        f!("Geri alınamadı: {}", "Could not revert: {}", io_text(&e)),
                    );
                }
                Err(_) => {
                    return self.say(
                        Level::Bad,
                        s!(
                            "Geri alınamadı: dosya değişti ya da kodlaması uygun değil",
                            "Could not revert: the file changed or its encoding does not fit"
                        ),
                    );
                }
            }
        }
        self.say(Level::Good, s!("Parça geri alındı", "Hunk reverted"));
        self.refresh_git();
        self.open_diff(p, source, false);
    }
}
