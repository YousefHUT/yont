//! Proje panelindeki dosya işleri: çoklu seçim, kopyalama, taşıma, sürükleme, süzme ve geri alma.

use super::*;
use crate::document::io_text;
use std::collections::BTreeSet;

/// Süzgecin gösterdiği en çok dosya.
const MAX_FOUND: usize = 300;
/// Geri alınabilen iş sayısı.
const MAX_UNDO: usize = 30;

/// Proje panelinin seçimi, panosu ve geçmişi.
#[derive(Default)]
pub struct Filer {
    /// Birlikte seçilen dosya ve klasörler.
    pub marked: BTreeSet<PathBuf>,
    /// `Shift` ile seçilen aralığın başladığı satır.
    anchor: Option<PathBuf>,
    /// Panodaki dosyalar; kesildiyse `true`.
    pub clip: Option<(Vec<PathBuf>, bool)>,
    /// Yapılan işler, eskiden yeniye.
    undo: Vec<Done>,
    /// Sürüklenenlerin bırakılacağı klasör.
    pub over: Option<PathBuf>,
    /// Yazılan süzgeç; kapalıyken `None`.
    pub filter: Option<String>,
}

/// Geri alınabilen iş.
enum Done {
    /// Taşındı ya da adı değişti: (eski yol, yeni yol).
    Moved(Vec<(PathBuf, PathBuf)>),
    /// Kopyalandı: oluşan dosyalar.
    Copied(Vec<PathBuf>),
}

/// Hedefte aynı ad varsa yapılacak iş.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clash {
    /// Eskisi çöp kutusuna gider.
    Replace,
    /// Yeni gelen başka adla yazılır.
    Keep,
}

/// Klasörde boş olan ilk ad: `a.txt`, `a 2.txt`, `a 3.txt`…
fn free_name(dir: &Path, src: &Path) -> PathBuf {
    let name = src.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let first = dir.join(&name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    // Klasör adındaki nokta uzantı değildir; `.env` gibi adların da uzantısı yoktur.
    let cut = name.rfind('.').filter(|i| *i > 0 && !src.is_dir()).unwrap_or(name.len());
    let (stem, ext) = name.split_at(cut);
    (2..)
        .map(|n| dir.join(format!("{stem} {n}{ext}")))
        .find(|p| p.symlink_metadata().is_err())
        .expect("boş ad")
}

/// Dosyayı ya da klasörü içindekilerle kopyalar. Bağlar izlenmez, bağ olarak kopyalanır.
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = from.symlink_metadata()?.file_type();
    if kind.is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
        #[cfg(not(unix))]
        if from.is_dir() {
            return Ok(());
        }
    }
    if !kind.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    std::fs::create_dir(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        copy_all(&e.path(), &to.join(e.file_name()))?;
    }
    Ok(())
}

/// Taşır; başka bir diske taşınıyorsa önce kopyalar, kopya tamamlanınca eskisini siler.
fn move_all(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_all(from, to)?;
            if from.symlink_metadata()?.is_dir() {
                std::fs::remove_dir_all(from)
            } else {
                std::fs::remove_file(from)
            }
        }
        r => r,
    }
}

/// Çöp kutusuna taşır. Android'de çöp kutusu olmadığı için bu iş orada yapılmaz.
pub(super) fn to_trash(p: &Path) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    return trash::delete(p).map_err(|e| e.to_string());
    #[cfg(target_os = "android")]
    Err(f!("çöp kutusu yok: {}", "no trash: {}", p.display()))
}

impl App {
    /// Üstünde iş yapılacak öğeler: işaretliler, yoksa seçili satır. İçtekiler klasörüyle birlikte sayılır.
    pub fn picked(&self) -> Vec<PathBuf> {
        if self.filer.marked.is_empty() {
            let sel = self.lists.get(&Panel::Files).map_or(0, |l| l.sel);
            return self.tree.rows.get(sel).map(|r| r.path.clone()).into_iter().collect();
        }
        let m = &self.filer.marked;
        let inner = |p: &PathBuf| p.ancestors().skip(1).any(|a| m.contains(a));
        m.iter().filter(|p| !inner(p)).cloned().collect()
    }

    /// Satırı işaretler ya da işaretini kaldırır.
    pub(super) fn mark_row(&mut self, i: usize) {
        let Some(p) = self.tree.rows.get(i).map(|r| r.path.clone()) else { return };
        let f = &mut self.filer;
        if !f.marked.remove(&p) {
            f.marked.insert(p.clone());
        }
        f.anchor = Some(p);
    }

    /// Aralığın başından `i` satırına kadar olanları işaretler; `from` başlangıç satırıdır.
    pub(super) fn mark_range(&mut self, from: usize, i: usize) {
        let rows = &self.tree.rows;
        let at = |p: &PathBuf| rows.iter().position(|r| r.path == *p);
        let a = self.filer.anchor.as_ref().and_then(at).unwrap_or(from);
        let Some(first) = rows.get(a) else { return };
        self.filer.anchor = Some(first.path.clone());
        let range = a.min(i)..=a.max(i).min(rows.len() - 1);
        self.filer.marked = rows[range].iter().map(|r| r.path.clone()).collect();
    }

    /// İşaretleri kaldırır.
    pub(super) fn unmark(&mut self) {
        self.filer.marked.clear();
        self.filer.anchor = None;
    }

    /// Seçilenleri panoya alır.
    pub fn file_clip(&mut self, cut: bool) {
        let v = self.picked();
        if v.is_empty() {
            return;
        }
        let n = v.len();
        let what = if n == 1 { shell::name(&v[0]) } else { f!("{n} öğe", "{n} items"; n) };
        self.filer.clip = Some((v, cut));
        self.say(
            Level::Info,
            if cut {
                f!("{what} kesildi; klasörü seçip yapıştır", "{what} cut; select a folder and paste"; what)
            } else {
                f!("{what} kopyalandı; klasörü seçip yapıştır", "{what} copied; select a folder and paste"; what)
            },
        );
    }

    /// Panodakileri klasöre yapıştırır. Kesilenler bir kez yapıştırılır.
    pub fn file_paste(&mut self, dir: PathBuf) {
        let Some((v, cut)) = self.filer.clip.clone() else {
            return self.say(
                Level::Info,
                s!("Önce bir dosya kopyala ya da kes", "Copy or cut a file first"),
            );
        };
        if cut {
            self.filer.clip = None;
        }
        self.transfer(v, dir, cut, None);
    }

    /// Seçilenlerin yanına birer kopya koyar.
    pub fn file_duplicate(&mut self) {
        let v = self.picked();
        if let Some(dir) = v.first().and_then(|p| p.parent()).map(Path::to_path_buf) {
            self.transfer(v, dir, false, Some(Clash::Keep));
        }
    }

    /// Öğeleri klasöre taşır ya da kopyalar. Aynı adda dosya varsa sorar.
    pub fn transfer(&mut self, v: Vec<PathBuf>, dir: PathBuf, cut: bool, clash: Option<Clash>) {
        // Kendi yerine taşınan zaten oradadır.
        let v: Vec<PathBuf> =
            v.into_iter().filter(|p| !(cut && p.parent() == Some(&*dir))).collect();
        if v.is_empty() || self.empty {
            return;
        }
        if v.iter().any(|p| p.is_dir() && dir.starts_with(p)) {
            return self.say(
                Level::Bad,
                s!(
                    "Klasör kendi içine taşınamaz ya da kopyalanamaz",
                    "A folder cannot be moved or copied into itself"
                ),
            );
        }
        // Aynı klasöre kopyalamak soru sormaz, yeni ad verir.
        let taken: Vec<String> = v
            .iter()
            .filter(|p| p.parent() != Some(&*dir))
            .filter(|p| dir.join(p.file_name().unwrap_or_default()).symlink_metadata().is_ok())
            .map(|p| shell::name(p))
            .collect();
        if clash.is_none() && !taken.is_empty() {
            let act = |c| Act::Transfer(v.clone(), dir.clone(), cut, Some(c));
            let mut b = vec![
                (s!("İkisini de tut", "Keep both"), act(Clash::Keep)),
                (s!("Vazgeç", "Cancel"), Act::None),
            ];
            if !self.no_trash(&dir) {
                b.insert(1, (s!("Değiştir", "Replace"), act(Clash::Replace)));
            }
            let names = taken.iter().take(6).cloned().collect::<Vec<_>>().join("\n");
            return self.confirm(
                f!(
                    "Hedefte aynı adda {} öğe var:\n{}\nDeğiştirilenler çöp kutusuna gider.",
                    "The target already has {} items with the same name:\n{}\nReplaced ones go to the trash.",
                    taken.len(),
                    names
                ),
                b,
            );
        }
        let replace = clash == Some(Clash::Replace);
        for p in &v {
            self.mark_own(p);
            self.mark_own(&dir.join(p.file_name().unwrap_or_default()));
        }
        let to = dir.clone();
        let work = move || {
            let mut out: Vec<(PathBuf, PathBuf)> = Vec::new();
            for p in v {
                let same = p.parent() == Some(&*to);
                let want = to.join(p.file_name().unwrap_or_default());
                let busy = want.symlink_metadata().is_ok();
                if replace
                    && busy
                    && !same
                    && let Err(e) = to_trash(&want)
                {
                    return (out, Some(e));
                }
                let dst = free_name(&to, &p);
                let r = if cut { move_all(&p, &dst) } else { copy_all(&p, &dst) };
                match r {
                    Ok(()) => out.push((p, dst)),
                    Err(e) => {
                        return (out, Some(format!("{}: {}", shell::name(&p), io_text(&e))));
                    }
                }
            }
            (out, None)
        };
        self.job(work, move |a, (done, err)| a.transferred(done, err, &dir, cut));
    }

    /// Biten taşıma ya da kopyalamayı panele, açık belgelere ve geçmişe işler.
    fn transferred(
        &mut self,
        done: Vec<(PathBuf, PathBuf)>,
        err: Option<String>,
        dir: &Path,
        cut: bool,
    ) {
        if cut {
            done.iter().for_each(|(a, b)| self.relocate(a, b));
        }
        let n = done.len();
        let new: Vec<PathBuf> = done.iter().map(|d| d.1.clone()).collect();
        if n > 0 {
            self.remember_files(if cut { Done::Moved(done) } else { Done::Copied(new.clone()) });
        }
        self.unmark();
        self.files_changed();
        if let Some(i) = new.first().and_then(|p| self.tree.reveal(p)) {
            let l = self.lists.entry(Panel::Files).or_default();
            (l.sel, l.follow) = (i, true);
        }
        if n > 1 {
            self.filer.marked = new.into_iter().collect();
        }
        let place = self.rel(dir);
        let place = if place.is_empty() { shell::name(&self.root) } else { place };
        match err {
            Some(e) => self.say(Level::Bad, f!("Tamamlanamadı: {e}", "Could not finish: {e}"; e)),
            None if cut => self.say(
                Level::Good,
                f!("{n} öğe taşındı: {place} · Ctrl+Z geri alır", "Moved {n} to {place} · Ctrl+Z undoes"; n, place),
            ),
            None => self.say(
                Level::Good,
                f!("{n} öğe kopyalandı: {place} · Ctrl+Z geri alır", "Copied {n} to {place} · Ctrl+Z undoes"; n, place),
            ),
        }
    }

    /// Ağacı, dosya dizinini ve Git durumunu yeniler.
    pub(super) fn files_changed(&mut self) {
        self.tree.refresh();
        let _ = self.project.send(ProjectCmd::Rescan);
        self.refresh_git();
    }

    /// Yolu değişen dosya ya da klasördeki açık belgeleri yeni yerine bağlar.
    pub(super) fn relocate(&mut self, old: &Path, new: &Path) {
        for i in 0..self.docs.len() {
            let d = &mut self.docs[i];
            let Some(p) = d.d.path.clone().filter(|p| p.starts_with(old)) else { continue };
            let rest = p.strip_prefix(old).expect("önek");
            let np = if rest.as_os_str().is_empty() { new.into() } else { new.join(rest) };
            d.d.remove_recovery();
            self.set_path(i, np);
        }
    }

    /// Ad değişimini geçmişe ekler.
    pub(super) fn renamed(&mut self, old: PathBuf, new: PathBuf) {
        self.remember_files(Done::Moved(vec![(old, new)]));
    }

    /// İşi geçmişe ekler; eskiler düşer.
    fn remember_files(&mut self, d: Done) {
        self.filer.undo.push(d);
        let extra = self.filer.undo.len().saturating_sub(MAX_UNDO);
        self.filer.undo.drain(..extra);
    }

    /// Son dosya işini geri alır: taşınan eski yerine döner, kopya çöp kutusuna gider.
    pub fn file_undo(&mut self) {
        let Some(d) = self.filer.undo.pop() else {
            return self
                .say(Level::Info, s!("Geri alınacak dosya işi yok", "No file operation to undo"));
        };
        let mut err = None;
        match d {
            Done::Moved(v) => {
                for (old, new) in v.into_iter().rev() {
                    self.mark_own(&old);
                    self.mark_own(&new);
                    if old.symlink_metadata().is_ok() {
                        err = Some(f!(
                            "{} yerinde başka dosya var",
                            "{} is taken by another file",
                            self.rel(&old)
                        ));
                        continue;
                    }
                    match move_all(&new, &old) {
                        Ok(()) => self.relocate(&new, &old),
                        Err(e) => err = Some(io_text(&e)),
                    }
                }
            }
            Done::Copied(v) => {
                for p in v {
                    self.mark_own(&p);
                    // Üstünde çalışılmaya başlanan kopya silinmez.
                    if self.docs.iter().any(|d| d.d.is_dirty() && d.d.path.as_deref() == Some(&p)) {
                        err = Some(f!("{} kaydedilmedi", "{} is not saved", self.rel(&p)));
                        continue;
                    }
                    // Kopyayı yont kendisi oluşturdu; çöp kutusu olmayan yerde doğrudan silinir.
                    let r = if self.no_trash(&p) {
                        let dir = p.symlink_metadata().is_ok_and(|m| m.is_dir());
                        if dir { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) }
                            .map_err(|e| io_text(&e))
                    } else {
                        to_trash(&p)
                    };
                    if let Err(e) = r {
                        err = Some(e);
                        continue;
                    }
                    let gone = |d: &&Doc| d.d.path.as_ref().is_some_and(|x| x.starts_with(&p));
                    let ids: Vec<u64> = self.docs.iter().filter(gone).map(|d| d.d.id).collect();
                    ids.into_iter().for_each(|i| self.remove_doc(i));
                }
            }
        }
        self.unmark();
        self.files_changed();
        match err {
            Some(e) => self.say(Level::Bad, f!("Geri alınamadı: {e}", "Could not undo: {e}"; e)),
            None => self.say(Level::Good, s!("Dosya işi geri alındı", "File operation undone")),
        }
    }

    /// Seçilenleri silmeyi sorar.
    pub fn ask_delete_picked(&mut self) {
        let v = self.picked();
        if v.len() < 2 {
            return v.into_iter().for_each(|p| self.act(Act::AskDelete(p)));
        }
        let names: Vec<String> = v.iter().take(8).map(|p| self.rel(p)).collect();
        let more = if v.len() > 8 { "\n…" } else { "" };
        let n = v.len();
        let q = if v.iter().any(|p| self.no_trash(p)) {
            f!("{n} öğe kalıcı olarak silinsin mi? Geri alınamaz.", "Delete {n} items permanently? This cannot be undone."; n)
        } else {
            f!("{n} öğe çöp kutusuna taşınsın mı?", "Move {n} items to the trash?"; n)
        };
        self.confirm(
            format!("{q}\n{}{more}", names.join("\n")),
            vec![(s!("Vazgeç", "Cancel"), Act::None), (s!("Sil", "Delete"), Act::DeleteAll(v))],
        );
    }

    // ---- süzgeç ----

    /// Ağacın süzgecini açar.
    pub fn filter_open(&mut self) {
        if self.empty {
            return;
        }
        self.show_panel(Panel::Files);
        self.folded = false;
        self.filer.filter.get_or_insert_default();
    }

    /// Süzgeci değiştirir ve bulunanları listeler.
    pub(super) fn filter_edit(&mut self, edit: impl FnOnce(&mut String)) {
        let Some(q) = &mut self.filer.filter else { return };
        edit(q);
        self.filter_apply();
        let l = self.lists.entry(Panel::Files).or_default();
        (l.sel, l.scroll) = (0, 0);
    }

    /// Süzgece uyan dosyaları ağacın yerine koyar; süzgeç boşsa ağaç görünür.
    pub(super) fn filter_apply(&mut self) {
        let q = self.filer.filter.clone().unwrap_or_default();
        let found = (!q.trim().is_empty()).then(|| {
            project::fuzzy(self.files.iter().map(String::as_str), &q, true, MAX_FOUND)
                .into_iter()
                .map(|(i, _)| self.root.join(&self.files[i]))
                .collect()
        });
        self.tree.only(found);
    }

    /// Süzgeci kapatır; seçili dosya ağaçta da seçili kalır.
    pub(super) fn filter_close(&mut self) {
        let sel = self.lists.get(&Panel::Files).map_or(0, |l| l.sel);
        let p = self.tree.rows.get(sel).map(|r| r.path.clone());
        self.filer.filter = None;
        self.tree.only(None);
        if let Some(i) = p.and_then(|p| self.tree.reveal(&p)) {
            let l = self.lists.entry(Panel::Files).or_default();
            (l.sel, l.follow) = (i, true);
        }
    }

    // ---- sürükleme ----

    /// Farenin altındaki yere bırakılırsa gidilecek klasör: klasör satırı, dosyanın klasörü ya da kök.
    pub(super) fn drop_dir(&self, x: u16, y: u16) -> Option<PathBuf> {
        if self.panel != Panel::Files || self.empty {
            return None;
        }
        let inside = self.layout.as_ref()?.sidebar?.contains((x, y).into());
        match self.hit(x, y)?.1 {
            Hit::ListRow(i) => {
                let r = self.tree.rows.get(i)?;
                if r.dir { Some(r.path.clone()) } else { r.path.parent().map(Path::to_path_buf) }
            }
            Hit::List | Hit::Act(Act::FoldTree) if inside => Some(self.root.clone()),
            _ => None,
        }
    }

    /// Listenin kenarına gelen sürüklemede listeyi kaydırır.
    pub(super) fn drag_scroll(&mut self, y: u16) {
        let Some(r) = self.hits.iter().find(|h| h.1 == Hit::List).map(|h| h.0) else { return };
        let n = self.tree.rows.len();
        let l = self.lists.entry(Panel::Files).or_default();
        if y <= r.y {
            l.scroll = l.scroll.saturating_sub(1);
        } else if y + 1 >= r.bottom() {
            l.scroll = (l.scroll + 1).min(n.saturating_sub(l.height));
        }
    }

    /// Sürüklenenleri bırakır: klasöre taşır, `copy` ise kopyalar; editöre bırakılan dosya orada açılır.
    pub(super) fn drop_files(&mut self, x: u16, y: u16, copy: bool) {
        let v = self.picked();
        if let Some(dir) = self.filer.over.take() {
            return self.transfer(v, dir, !copy, None);
        }
        if let Some(k) = self.panes.iter().position(|p| p.area.contains((x, y).into())) {
            self.pane = k;
            v.iter().filter(|p| p.is_file()).for_each(|p| {
                self.open(p, None);
            });
        }
    }

    /// Sürüklerken durum satırında yazan: ne, nereye.
    pub(super) fn drag_tip(&self) -> Option<String> {
        if !matches!(self.drag, Some(input::Drag::Files(_, true))) {
            return None;
        }
        let v = self.picked();
        let what = match v.as_slice() {
            [p] => shell::name(p),
            v => f!("{} öğe", "{} items", v.len()),
        };
        let Some(dir) = &self.filer.over else { return Some(what) };
        let place = self.rel(dir);
        let place = if place.is_empty() { shell::name(&self.root) } else { place };
        Some(f!("{what} → {place} · Ctrl kopyalar", "{what} → {place} · Ctrl copies"; what, place))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Boş ad uzantıyı korur; klasörün noktası uzantı sayılmaz.
    #[test]
    fn free_names() {
        let d = tempfile::tempdir().unwrap();
        let w = |n: &str| std::fs::write(d.path().join(n), "").unwrap();
        ["a.tar.gz", "b", ".env", "b 2"].into_iter().for_each(w);
        std::fs::create_dir(d.path().join("v1.2")).unwrap();
        let f = |n: &str| shell::name(&free_name(d.path(), &d.path().join(n)));
        assert_eq!(
            ["a.tar.gz", "b", ".env", "v1.2", "c"].map(f),
            ["a.tar 2.gz", "b 3", ".env 2", "v1.2 2", "c"]
        );
    }

    /// Klasör içindekilerle kopyalanır, bağ bağ olarak kalır.
    #[cfg(unix)]
    #[test]
    fn copies_folders_and_links() {
        let d = tempfile::tempdir().unwrap();
        let p = |s: &str| d.path().join(s);
        std::fs::create_dir_all(p("a/b")).unwrap();
        std::fs::write(p("a/b/c"), "x").unwrap();
        // Kendini gösteren bağ sonsuz döngüye sokmaz.
        std::os::unix::fs::symlink(p("a"), p("a/bag")).unwrap();
        copy_all(&p("a"), &p("z")).unwrap();
        assert_eq!(std::fs::read_to_string(p("z/b/c")).unwrap(), "x");
        assert_eq!(std::fs::read_link(p("z/bag")).unwrap(), p("a"));
    }
}
