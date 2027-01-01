//! Dosyada bulma, projede arama ve değiştirme.

use super::*;
use crate::f;
use std::sync::atomic::Ordering;

impl App {
    /// Dosyada arama alanını açar; seçili metin aranacak metin olur.
    pub(super) fn open_find(&mut self, replace: bool) {
        self.focus = Focus::Editor;
        self.show_text();
        let Some(d) = self.current_doc() else { return };
        let sel = d.d.buffer.selected_text().filter(|s| !s.contains('\n'));
        let mut f = self.find.take().unwrap_or_else(|| Find {
            query: Buffer::from_text(""),
            replace: Buffer::from_text(""),
            with_replace: false,
            focus: true,
            field: 0,
            q: project::Query::default(),
            hits: Vec::new(),
            error: false,
            at: (0, 0),
        });
        if let Some(s) = sel {
            f.query = Buffer::from_text(&s);
        }
        f.query.select_all();
        f.with_replace |= replace;
        f.field = 0;
        f.focus = true;
        f.at = (0, 0);
        self.find = Some(f);
        self.sync_find();
    }

    /// Belge veya sorgu değiştiyse sonuçları yeniler.
    pub fn sync_find(&mut self) {
        let Some(mut f) = self.find.take() else { return };
        if let Some(d) = self.current_doc() {
            let at = (d.d.id, d.d.buffer.version());
            if f.at != at {
                f.at = at;
                f.q.text = f.query.text();
                f.hits.clear();
                f.error = false;
                if !f.q.text.is_empty() {
                    match f.q.compile() {
                        Ok(re) => {
                            let text = d.d.buffer.text();
                            let r = d.d.buffer.rope();
                            f.hits = re
                                .find_iter(&text)
                                .filter(|m| !m.is_empty())
                                .take(20_000)
                                .map(|m| r.byte_to_char(m.start())..r.byte_to_char(m.end()))
                                .collect();
                        }
                        Err(_) => f.error = true,
                    }
                }
            }
        }
        self.find = Some(f);
    }

    /// Yazarken imleçten sonraki ilk sonuca gider.
    pub(super) fn jump_to_hit(&mut self) {
        let Some(f) = &self.find else { return };
        let hits = f.hits.clone();
        if let Some(d) = self.current_doc() {
            let from = d.d.buffer.primary().range().start;
            if let Some(h) = hits.iter().find(|h| h.start >= from).or(hits.first()) {
                d.d.buffer.select(h.clone());
                self.panes[self.pane].follow = true;
            }
        }
    }

    /// Sonraki ya da önceki sonuca gider.
    pub fn find_step(&mut self, next: bool) {
        if self.find.is_none() {
            return self.open_find(false);
        }
        self.sync_find();
        let hits = self.find.as_ref().map(|f| f.hits.clone()).unwrap_or_default();
        let Some(d) = self.current_doc() else { return };
        let r = d.d.buffer.primary().range();
        let h = if next {
            hits.iter().find(|h| h.start >= r.end && **h != r).or(hits.first())
        } else {
            hits.iter().rev().find(|h| h.end <= r.start).or(hits.last())
        };
        if let Some(h) = h {
            d.d.buffer.select(h.clone());
            self.panes[self.pane].follow = true;
        }
    }

    /// Bulunan metnin yerine yazılacak metin; düzenli ifadede gruplar açılır.
    fn replacement(q: &project::Query, with: &str, text: &str) -> String {
        match q.compile() {
            Ok(re) if q.regex => re.replace(text, with).into_owned(),
            _ => with.to_string(),
        }
    }

    /// Seçili sonucu değiştirip sonrakine geçer.
    pub fn replace_one(&mut self) {
        let Some(f) = &self.find else { return };
        let (hits, q, with) = (f.hits.clone(), f.q.clone(), f.replace.text());
        let Some(d) = self.editable() else { return };
        let r = d.d.buffer.primary().range();
        if hits.contains(&r) {
            let new = Self::replacement(&q, &with, &d.d.buffer.rope().slice(r.clone()).to_string());
            d.d.buffer.replace_range(r, &new);
            self.edited();
        }
        self.find_step(true);
    }

    /// Dosyadaki bütün sonuçları tek adımda değiştirir.
    pub fn replace_all(&mut self) {
        let Some(f) = &self.find else { return };
        let (hits, q, with) = (f.hits.clone(), f.q.clone(), f.replace.text());
        let Some(d) = self.editable() else { return };
        let n = hits.len();
        let edits = hits
            .into_iter()
            .map(|r| {
                let new =
                    Self::replacement(&q, &with, &d.d.buffer.rope().slice(r.clone()).to_string());
                (r, new)
            })
            .collect();
        d.d.buffer.replace_many(edits);
        self.edited();
        self.say(Level::Good, f!("{n} yer değiştirildi", "{n} replaced"; n));
    }

    /// Proje aramasını baştan başlatır.
    pub fn start_search(&mut self) {
        let s = &mut self.search;
        s.q.text = s.query.text();
        s.hits.clear();
        s.error = false;
        s.done = true;
        s.current = s.generation.load(Ordering::SeqCst) + 1;
        if s.q.text.chars().count() < 2 {
            s.generation.fetch_add(1, Ordering::SeqCst);
            return;
        }
        if s.q.compile().is_err() {
            s.error = true;
            s.generation.fetch_add(1, Ordering::SeqCst);
            return;
        }
        s.done = false;
        project::search(
            self.root.clone(),
            self.files.clone(),
            s.q.clone(),
            s.generation.clone(),
            self.tx.clone(),
        );
    }

    /// Sözcüğü projede arar ve Arama panelini açar.
    pub(super) fn search_for(&mut self, w: &str) {
        self.search.query = Buffer::from_text(w);
        self.search.q.case = true;
        self.start_search();
        self.show_panel(Panel::Search);
    }

    /// Projedeki bütün sonuçları değiştirir.
    pub(super) fn project_replace(&mut self) {
        let Ok(re) = self.search.q.compile() else { return };
        let with = self.search.replace.text();
        let regex = self.search.q.regex;
        let mut files: Vec<String> = self.search.hits.iter().map(|h| h.path.clone()).collect();
        files.dedup();
        let (mut n, mut failed) = (0, Vec::new());
        for f in files {
            let p = self.root.join(&f);
            let id = self.docs.iter().find(|d| d.d.path.as_deref() == Some(&p)).map(|d| d.d.id);
            let apply = |b: &mut Buffer| {
                let text = b.text();
                let edits: Vec<_> = re
                    .find_iter(&text)
                    .filter(|m| !m.is_empty())
                    .map(|m| {
                        let new = if regex {
                            re.replace(m.as_str(), with.as_str()).into_owned()
                        } else {
                            with.clone()
                        };
                        (b.rope().byte_to_char(m.start())..b.rope().byte_to_char(m.end()), new)
                    })
                    .collect();
                let k = edits.len();
                b.replace_many(edits);
                k
            };
            if let Some(d) = id.and_then(|i| self.doc_mut(i)) {
                // Açık dosyada değişiklik kaydedilmeden durur; geri alınabilir.
                n += apply(&mut d.d.buffer);
            } else {
                match Document::open(0, &p, &self.cfg) {
                    Ok(mut d) if !d.read_only => {
                        n += apply(&mut d.buffer);
                        self.mark_own(&p);
                        if d.save(false).is_err() {
                            failed.push(f);
                        }
                    }
                    _ => failed.push(f),
                }
            }
        }
        self.after_edit();
        self.start_search();
        self.refresh_git();
        if failed.is_empty() {
            self.say(Level::Good, f!("{n} yer değiştirildi", "{n} replaced"; n));
        } else {
            self.say(
                Level::Bad,
                f!(
                    "{n} yer değiştirildi, {} dosya yazılamadı: {}",
                    "{n} replaced, {} files could not be written: {}",
                    failed.len(),
                    failed.join(", "); n),
            );
        }
    }
}
