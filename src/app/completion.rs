//! Tamamlama listesi.

use super::language::lsp_range;
use super::*;
use crate::lsp::Ask as Req2;
use crate::text::{Caret, words};

impl App {
    /// İmleç `[[` içindeyse başlangıç konumu.
    pub(super) fn in_wiki(&mut self) -> Option<usize> {
        let d = self.current_doc()?;
        if !matches!(d.d.ext().as_str(), "md" | "markdown") {
            return None;
        }
        let b = &d.d.buffer;
        let h = b.primary().head;
        let (l, c) = b.line_col(h);
        let head: String = b.line(l).chars().take(c).collect();
        let i = head.rfind("[[")?;
        (!head[i..].contains("]]")).then(|| h - head[i + 2..].chars().count())
    }

    /// Tamamlama önerileri ister; `manual` tuşla istendiğini söyler.
    pub fn complete(&mut self, manual: bool) {
        if let Some(start) = self.in_wiki() {
            let items = self
                .files
                .iter()
                .filter(|f| f.ends_with(".md"))
                .map(|f| {
                    let stem =
                        f.rsplit('/').next().unwrap_or(f).trim_end_matches(".md").to_string();
                    lsp::Item {
                        label: stem.clone(),
                        detail: f.clone(),
                        insert: stem.clone(),
                        filter: stem,
                        edit: None,
                        extra: Vec::new(),
                        kind: 17,
                    }
                })
                .collect();
            return self.set_completion(items, start);
        }
        if self.lsp_ask(Req2::Completion, serde_json::Value::Null) || !manual {
            return;
        }
        // Sunucu yoksa açık dosyalardaki kelimeler önerilir.
        let Some(d) = self.current_doc() else { return };
        let h = d.d.buffer.primary().head;
        let (a, _) = words::word_at(d.d.buffer.rope(), h);
        let own: String = d.d.buffer.rope().slice(a..h).to_string();
        let mut m: HashMap<String, usize> = HashMap::new();
        for d in &self.docs {
            for w in
                d.d.buffer
                    .text()
                    .split(|c: char| !words::is_word(c))
                    .filter(|w| w.chars().count() > 2 && *w != own)
            {
                *m.entry(w.to_string()).or_default() += 1;
            }
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let items = v
            .into_iter()
            .map(|(w, _)| lsp::Item {
                label: w.clone(),
                detail: String::new(),
                insert: w.clone(),
                filter: w,
                edit: None,
                extra: Vec::new(),
                kind: 0,
            })
            .collect();
        self.set_completion(items, a);
    }

    /// Sunucunun önerilerini imlecin yanında gösterir.
    pub(super) fn show_completion(&mut self, items: Vec<lsp::Item>) {
        if self.overlay.is_some() || self.focus != Focus::Editor {
            return;
        }
        let Some(d) = self.current_doc() else { return };
        let (a, _) = words::word_at(d.d.buffer.rope(), d.d.buffer.primary().head);
        self.set_completion(items, a);
    }

    /// Tamamlama listesini kurar; `start` tamamlanan sözcüğün başıdır.
    fn set_completion(&mut self, items: Vec<lsp::Item>, start: usize) {
        let Some(doc) = self.current() else { return };
        self.completion =
            Some(Completion { items, shown: Vec::new(), sel: 0, scroll: 0, start, doc });
        self.refilter_completion();
    }

    /// Öneri listesini yazılan harflere göre süzer.
    pub fn refilter_completion(&mut self) {
        let Some(mut c) = self.completion.take() else { return };
        let Some(d) = self.current_doc().filter(|d| d.d.id == c.doc) else { return };
        let h = d.d.buffer.primary().head;
        if h < c.start || d.d.buffer.line_col(h).0 != d.d.buffer.line_col(c.start).0 {
            return;
        }
        let q = d.d.buffer.rope().slice(c.start..h).to_string();
        c.shown = project::fuzzy(c.items.iter().map(|i| i.filter.as_str()), &q, false, 200)
            .into_iter()
            .map(|x| x.0)
            .collect();
        // Yazılanın aynısı tek öneriyse liste gereksizdir.
        if c.shown.is_empty() || (c.shown.len() == 1 && c.items[c.shown[0]].insert == q) {
            return;
        }
        (c.sel, c.scroll) = (0, 0);
        self.completion = Some(c);
    }

    /// Seçilen öneriyi metne yazar.
    pub fn accept_completion(&mut self, i: usize) {
        let Some(c) = self.completion.take() else { return };
        let Some(it) = c.shown.get(i).map(|i| c.items[*i].clone()) else { return };
        let Some(d) = self.editable() else { return };
        let b = &mut d.d.buffer;
        let h = b.primary().head;
        let start =
            it.edit.as_ref().map_or(c.start, |e| lsp_range(b, e.start, e.start).start).min(h);
        let mut edits = vec![(start..h, it.insert.clone())];
        let mut shift = 0isize;
        for e in &it.extra {
            let r = lsp_range(b, e.start, e.end);
            if r.end <= start {
                shift += e.text.chars().count() as isize - r.len() as isize;
            }
            edits.push((r, e.text.clone()));
        }
        b.replace_many(edits);
        let end = (start as isize + shift) as usize + it.insert.chars().count();
        b.set_carets(vec![Caret::at(end)]);
        self.edited();
    }
}
