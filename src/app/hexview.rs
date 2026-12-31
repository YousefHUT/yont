//! Hex sekmesi: baytlar, dosyadaki yazılar ve program bilgisi.

use super::overlay::Ask;
use super::view::{fill, put};
use super::{Act, App, Focus, Hit, Level, Tab, editor_view, shell};
use crate::hex::{self, HexFile, Row, SaveError, Str};
use crate::keymap::Command;
use crate::{f, s};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer as Cells;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use unicode_width::UnicodeWidthStr;

/// Hex sekmesinin görünümü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Baytlar ve karşılık gelen karakterler.
    Bytes,
    /// Dosyada geçen yazılar.
    Strings,
    /// Program bilgisi.
    Info,
}

/// Bayt bayt açılmış dosyanın sekmesi.
pub struct HexTab {
    /// Dosya ve kaydedilmemiş baytlar.
    pub f: HexFile,
    /// Seçili görünüm.
    pub mode: Mode,
    /// İmlecin adresi.
    pub pos: u64,
    /// Onaltılık basamağın ikincisinde mi.
    low: bool,
    /// Karakter sütununda mı yazılıyor.
    ascii: bool,
    /// Görünen ilk satırın adresi.
    top: u64,
    /// Bir satırdaki bayt sayısı.
    cols: u64,
    /// Ekrana sığan satır sayısı.
    rows: u64,
    /// Bulunan metinler ve sınıra takılıp takılmadığı; okunmadıysa `None`.
    strings: Option<Arc<(Vec<Str>, bool)>>,
    /// Program bilgisi satırları; okunmadıysa `None`.
    info: Option<Arc<Vec<Row>>>,
    /// Listeyi süzen metin.
    pub filter: String,
    /// Yazılar ve Bilgi listelerinde seçim ve kaydırma.
    sel: usize,
    /// Listede üstteki satır.
    scroll: usize,
    /// Aranan baytlar.
    needle: Vec<u8>,
    /// Arka planda okuma ya da arama sürüyor.
    busy: bool,
    /// İçerik değiştikçe artar.
    r#gen: u32,
    /// Süzülmüş satırlar ve neye göre süzüldükleri.
    list: (Option<ListKey>, Vec<usize>),
}

/// Listenin neye göre hesaplandığı.
type ListKey = (Mode, String, bool, bool);

/// Bir satırdaki bayt sayısı; dar pencerede azalır.
fn columns(width: u16) -> u64 {
    match width {
        0..46 => 4,
        46..79 => 8,
        _ => 16,
    }
}

/// `i`. baytın satırdaki sütunu; her 8 baytta bir boşluk vardır.
fn hex_col(i: u64) -> u16 {
    10 + (i * 3 + i / 8) as u16
}

/// Karakter sütunundaki `i` numaralı baytın yeri.
fn ascii_col(i: u64, cols: u64) -> u16 {
    hex_col(cols - 1) + 4 + i as u16
}

impl HexTab {
    /// İmleci adrese taşır.
    fn go(&mut self, pos: u64) {
        self.pos = pos.min(self.f.len.saturating_sub(1));
        self.low = false;
        self.follow();
    }

    /// Dosya değişti; listeler yeniden hazırlanacak.
    fn forget(&mut self) {
        (self.strings, self.info) = (None, None);
        self.r#gen += 1;
    }

    /// İmleci görünür tutacak kadar kaydırır.
    fn follow(&mut self) {
        let row = self.pos / self.cols * self.cols;
        let page = self.rows.max(1) * self.cols;
        if row < self.top {
            self.top = row;
        } else if row >= self.top + page {
            self.top = row + self.cols - page;
        }
    }

    /// Süzgeçten geçen satırların sıraları; süzgeç ya da veri değişince yeniden hesaplanır.
    fn shown(&mut self) -> &[usize] {
        let key = (self.mode, self.filter.clone(), self.strings.is_some(), self.info.is_some());
        if self.list.0.as_ref() != Some(&key) {
            let q = self.filter.to_lowercase();
            let has = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
            let v = match self.mode {
                Mode::Bytes => Vec::new(),
                Mode::Strings => {
                    let all = self.strings.iter().flat_map(|v| v.0.iter().enumerate());
                    all.filter(|(_, s)| has(&s.text)).map(|x| x.0).collect()
                }
                Mode::Info => {
                    let all = self.info.iter().flat_map(|v| v.iter().enumerate());
                    all.filter(|(_, r)| match r {
                        Row::Head(_) => q.is_empty(),
                        Row::Pair(a, b) => has(a) || has(b),
                        Row::Place(a, ..) => has(a),
                    })
                    .map(|x| x.0)
                    .collect()
                }
            };
            self.list = (Some(key), v);
        }
        &self.list.1
    }

    /// Listedeki satırın gösterdiği adres.
    fn target(&self, i: usize) -> Option<u64> {
        match self.mode {
            Mode::Bytes => None,
            Mode::Strings => self.strings.as_ref()?.0.get(i).map(|s| s.at),
            Mode::Info => match self.info.as_ref()?.get(i)? {
                Row::Place(_, _, at) => *at,
                _ => None,
            },
        }
    }
}

/// İmleçteki baytların sayı karşılıkları.
fn inspect(b: &[u8], at: u64) -> String {
    let mut s = f!("Adres 0x{} ({at})", "Address 0x{} ({at})", format!("{at:x}"); at);
    let Some(x) = b.first() else { return s };
    s += &format!(" · u8 {x} · i8 {}", *x as i8);
    if let Some(v) = b.get(..2) {
        s += &format!(" · u16 {}", u16::from_le_bytes(v.try_into().unwrap()));
    }
    if let Some(v) = b.get(..4) {
        let v: [u8; 4] = v.try_into().unwrap();
        s += &format!(
            " · u32 {} · i32 {} · f32 {:.4e}",
            u32::from_le_bytes(v),
            i32::from_le_bytes(v),
            f32::from_le_bytes(v)
        );
    }
    if let Some(v) = b.get(..8) {
        s += &format!(" · u64 {}", u64::from_le_bytes(v.try_into().unwrap()));
    }
    s
}

impl App {
    /// Etkin sekme hex ise o.
    fn hex_tab(&mut self) -> Option<&mut HexTab> {
        let p = &mut self.panes[self.pane];
        match p.tabs.get_mut(p.active) {
            Some(Tab::Hex(h)) => Some(h),
            _ => None,
        }
    }

    /// Bütün bölmelerdeki hex sekmeleri.
    pub fn hex_tabs(&mut self) -> impl Iterator<Item = &mut HexTab> {
        self.panes.iter_mut().flat_map(|p| &mut p.tabs).filter_map(|t| match t {
            Tab::Hex(h) => Some(&mut **h),
            _ => None,
        })
    }

    /// Dosyayı hex olarak açar; açılmazsa bildirir.
    pub fn make_hex(&mut self, path: &Path, pos: u64) -> Option<Tab> {
        match HexFile::open(path) {
            Ok(f) => {
                if let Some(d) = path.parent() {
                    self.watch(d.into());
                }
                let mut h = HexTab {
                    f,
                    mode: Mode::Bytes,
                    pos: 0,
                    low: false,
                    ascii: false,
                    top: 0,
                    cols: 16,
                    rows: 1,
                    strings: None,
                    info: None,
                    filter: String::new(),
                    sel: 0,
                    scroll: 0,
                    needle: Vec::new(),
                    busy: false,
                    r#gen: 0,
                    list: (None, Vec::new()),
                };
                h.go(pos);
                Some(Tab::Hex(Box::new(h)))
            }
            Err(e) => {
                self.say(
                    Level::Bad,
                    format!("{}: {}", self.rel(path), crate::document::io_text(&e)),
                );
                None
            }
        }
    }

    /// Dosyayı hex sekmesinde açar; açıksa ona geçer.
    pub fn open_hex(&mut self, path: PathBuf) -> bool {
        self.drawer = false;
        self.focus = Focus::Editor;
        let has = self.panes.iter().enumerate().find_map(|(k, p)| {
            Some((k, p.tabs.iter().position(|t| matches!(t, Tab::Hex(h) if h.f.path == path))?))
        });
        if let Some((k, i)) = has {
            self.pane = k;
            self.panes[k].active = i;
            return true;
        }
        let Some(t) = self.make_hex(&path, 0) else { return false };
        self.drop_blank_tab();
        self.push_tab(t);
        true
    }

    /// Hex sekmesi öndeyken anlamı değişen komutlar. İşlendiyse `true`.
    pub fn hex_command(&mut self, c: Command) -> bool {
        use Command as C;
        if self.focus != Focus::Editor {
            return false;
        }
        let Some(h) = self.hex_tab() else { return false };
        match c {
            C::Save if h.f.dirty() > 0 => self.hex_ask_save(),
            // Metin belgeleri kaydedilir, baytlar için yine sorulur.
            C::SaveAll if h.f.dirty() > 0 => {
                self.hex_ask_save();
                return false;
            }
            C::Save => {}
            C::Undo => {
                if let Some(p) = h.f.undo() {
                    h.go(p);
                }
            }
            C::Redo => {
                if let Some(p) = h.f.redo() {
                    h.go(p);
                }
            }
            C::Find if h.mode == Mode::Bytes => self.prompt(
                s!("Baytlarda ara", "Search bytes"),
                "",
                Ask::HexFind,
                s!("Metin ya da onaltılık baytlar: 7f 45 4c", "Text or hex bytes: 7f 45 4c"),
            ),
            C::FindNext | C::FindPrev => self.hex_find(c == C::FindNext),
            C::GotoLine => self.prompt(
                s!("Adrese git", "Go to address"),
                "",
                Ask::HexGoto,
                s!("0x1f40 ya da ondalık", "0x1f40 or decimal"),
            ),
            C::DocStart => h.go(0),
            C::DocEnd => h.go(u64::MAX),
            C::Copy => {
                let b = h.f.read(h.pos, 1);
                let s = b.iter().map(|b| format!("{b:02x}")).collect::<String>();
                self.copy(&s);
            }
            _ => return false,
        }
        true
    }

    /// Kaç baytın değişeceğini söyleyip kaydetmeyi sorar.
    fn hex_ask_save(&mut self) {
        let Some(h) = self.hex_tab() else { return };
        let (n, name) = (h.f.dirty(), shell::name(&h.f.path));
        self.confirm(
            f!("{name} içinde {n} bayt değişecek.", "{n} bytes will change in {name}."; name, n),
            vec![(s!("Yaz", "Write"), Act::HexSave(false)), (s!("Vazgeç", "Cancel"), Act::None)],
        );
    }

    /// Değişen baytları dosyaya yazar. `force` dışarıdan değişmiş dosyaya da yazar.
    pub fn hex_save(&mut self, force: bool) -> bool {
        let Some(h) = self.hex_tab() else { return false };
        let (path, name) = (h.f.path.clone(), shell::name(&h.f.path));
        let r = h.f.save(force);
        if r.is_ok() {
            h.forget();
        }
        match r {
            Ok(n) => {
                self.mark_own(&path);
                self.say(
                    Level::Good,
                    f!("{name}: {n} bayt yazıldı", "{name}: {n} bytes written"; name, n),
                );
                self.refresh_git();
                return true;
            }
            Err(SaveError::Changed) => self.confirm(
                f!(
                    "{name} bu sırada başka bir program tarafından değiştirildi.",
                    "{name} was changed by another program meanwhile."; name
                ),
                vec![
                    (s!("Vazgeç", "Cancel"), Act::None),
                    (s!("Diskteki sürümü aç", "Load the disk version"), Act::HexReload),
                    (s!("Yine de yaz", "Write anyway"), Act::HexSave(true)),
                ],
            ),
            Err(SaveError::Io(e)) => self.say(
                Level::Bad,
                f!("{name} kaydedilemedi: {}", "Could not save {name}: {}", e; name),
            ),
        }
        false
    }

    /// Dosyayı diskten yeniden okur.
    pub fn hex_reload(&mut self) {
        let Some(h) = self.hex_tab() else { return };
        let r = h.f.reload();
        h.forget();
        let p = h.pos;
        h.go(p);
        if let Err(e) = r {
            self.say(Level::Bad, crate::document::io_text(&e));
        }
    }

    /// Dosya dışarıdan değişti: değişiklik yoksa yenilenir, varsa kaydederken sorulur.
    pub fn hex_sync(&mut self, paths: &[PathBuf]) {
        for h in self.hex_tabs().filter(|h| paths.contains(&h.f.path)) {
            if h.f.dirty() == 0 && h.f.changed_outside() && h.f.reload().is_ok() {
                h.forget();
                let p = h.pos;
                h.go(p);
            }
        }
    }

    /// Değişiklikli sekmeyi kapatır; önce kaydedebilir.
    pub fn hex_close(&mut self, save: bool) {
        if save && !self.hex_save(false) {
            return;
        }
        if let Some(h) = self.hex_tab() {
            let _ = h.f.reload();
        }
        let i = self.panes[self.pane].active;
        self.close_tab(self.pane, i);
    }

    /// Baytlar, Metinler ve Bilgi arasında geçer.
    pub fn hex_mode(&mut self, m: Mode) {
        self.focus = Focus::Editor;
        if let Some(h) = self.hex_tab() {
            h.mode = m;
            h.filter.clear();
            (h.sel, h.scroll) = (0, 0);
        }
    }

    /// Görünen liste henüz yoksa arka planda hazırlatır; çizimden çağrılır.
    fn hex_load(&mut self, k: usize) {
        let pane = &mut self.panes[k];
        let Some(Tab::Hex(h)) = pane.tabs.get_mut(pane.active) else { return };
        let mode = h.mode;
        let missing = match mode {
            Mode::Bytes => false,
            Mode::Strings => h.strings.is_none(),
            Mode::Info => h.info.is_none(),
        };
        if h.busy || !missing {
            return;
        }
        h.busy = true;
        let (path, r#gen) = (h.f.path.clone(), h.r#gen);
        let p2 = path.clone();
        self.job(
            move || match mode {
                Mode::Strings => (Some(Arc::new(hex::strings(&path).unwrap_or_default())), None),
                _ => (None, Some(Arc::new(hex::info(&path)))),
            },
            move |a, (strings, info)| {
                for h in a.hex_tabs().filter(|h| h.f.path == p2) {
                    h.busy = false;
                    // Bu sırada değişen dosyanın sonucu atılır; sonraki çizim yeniden ister.
                    if h.r#gen == r#gen {
                        h.strings = strings.clone().or(h.strings.take());
                        h.info = info.clone().or(h.info.take());
                    }
                }
            },
        );
    }

    /// Metin ya da bayt dizisi aramasını başlatır.
    pub fn hex_search(&mut self, q: &str) {
        if let Some(h) = self.hex_tab() {
            h.needle = hex::needle(q);
            self.hex_find(true);
        }
    }

    /// Sonraki ya da önceki eşleşmeyi arka planda arar.
    fn hex_find(&mut self, forward: bool) {
        let Some(h) = self.hex_tab() else { return };
        if h.needle.is_empty() || h.f.len == 0 {
            return;
        }
        let Ok(mut twin) = h.f.twin() else { return };
        let (n, path) = (h.needle.clone(), h.f.path.clone());
        // İlk aramada imlecin kendi yeri de sayılır; sonrakiler ilerler.
        let here = h.f.read(h.pos, n.len()) == n;
        let from = if forward { h.pos + u64::from(here) } else { h.pos };
        self.job(
            move || twin.find(&n, from, forward),
            move |a, r| match r {
                Some(p) => a.hex_tabs().filter(|h| h.f.path == path).for_each(|h| h.go(p)),
                None => a.say(Level::Info, s!("Bulunamadı", "Not found")),
            },
        );
    }

    /// Yazılan adrese gider.
    pub fn hex_goto(&mut self, s: &str) {
        let Some(a) = hex::address(s) else {
            return self.say(Level::Bad, s!("Adres anlaşılamadı", "Could not read the address"));
        };
        if let Some(h) = self.hex_tab() {
            h.mode = Mode::Bytes;
            h.go(a);
        }
    }

    /// Hex sekmesindeki tuşlar; işlenmeyen tuşta `false`.
    pub fn hex_key(&mut self, k: &KeyEvent, cmd: Option<Command>) -> bool {
        let page = self.panes[self.pane].area.height.max(4) as i64 - 3;
        let Some(h) = self.hex_tab() else { return false };
        let plain = (k.modifiers - KeyModifiers::SHIFT).is_empty();
        if h.mode != Mode::Bytes {
            return self.hex_list_key(k, plain, page as usize) || cmd.is_none();
        }
        let c = h.cols as i64;
        let step = match k.code {
            KeyCode::Left => -1,
            KeyCode::Right => 1,
            KeyCode::Up => -c,
            KeyCode::Down => c,
            KeyCode::PageUp => -c * page,
            KeyCode::PageDown => c * page,
            KeyCode::Home => -(h.pos as i64 % c),
            KeyCode::End => c - 1 - h.pos as i64 % c,
            KeyCode::Backspace => -1,
            _ => 0,
        };
        if step != 0 && plain {
            let to = h.pos as i64 + step;
            // İlk ve son satırda dikey hareket sütunu bozmasın.
            if step.abs() < c || (0..h.f.len as i64).contains(&to) {
                h.go(to.max(0) as u64);
            } else if step.abs() > c {
                h.go(if step < 0 { h.pos % h.cols } else { u64::MAX });
            }
            return true;
        }
        match k.code {
            KeyCode::Tab if plain => {
                (h.ascii, h.low) = (!h.ascii, false);
                true
            }
            KeyCode::Char(ch) if plain && h.f.len > 0 => {
                if h.ascii {
                    if ch.is_ascii() && !ch.is_ascii_control() {
                        h.f.set(h.pos, ch as u8, false);
                        h.go(h.pos + 1);
                    }
                } else if let Some(d) = ch.to_digit(16) {
                    let old = h.f.byte(h.pos).unwrap_or(0);
                    if h.low {
                        h.f.set(h.pos, old & 0xf0 | d as u8, true);
                        h.go(h.pos + 1);
                    } else {
                        h.f.set(h.pos, old & 0x0f | (d as u8) << 4, false);
                        h.low = true;
                    }
                }
                true
            }
            _ => cmd.is_none(),
        }
    }

    /// Metinler ve Bilgi listelerindeki tuşlar.
    fn hex_list_key(&mut self, k: &KeyEvent, plain: bool, page: usize) -> bool {
        let Some(h) = self.hex_tab() else { return false };
        if !plain {
            return false;
        }
        let last = h.shown().len().saturating_sub(1);
        match k.code {
            KeyCode::Up => h.sel = h.sel.saturating_sub(1),
            KeyCode::Down => h.sel = (h.sel + 1).min(last),
            KeyCode::PageUp => h.sel = h.sel.saturating_sub(page),
            KeyCode::PageDown => h.sel = (h.sel + page).min(last),
            KeyCode::Home => h.sel = 0,
            KeyCode::End => h.sel = last,
            KeyCode::Enter => {
                let sel = h.sel;
                let i = h.shown().get(sel).copied();
                if let Some(at) = i.and_then(|i| h.target(i)) {
                    h.mode = Mode::Bytes;
                    h.go(at);
                }
                return true;
            }
            KeyCode::Esc if !h.filter.is_empty() => h.filter.clear(),
            KeyCode::Esc => h.mode = Mode::Bytes,
            KeyCode::Backspace => {
                h.filter.pop();
                (h.sel, h.scroll) = (0, 0);
            }
            KeyCode::Char(c) => {
                h.filter.push(c);
                (h.sel, h.scroll) = (0, 0);
            }
            _ => return false,
        }
        let rows = page.saturating_sub(1).max(1);
        if h.sel < h.scroll {
            h.scroll = h.sel;
        } else if h.sel >= h.scroll + rows {
            h.scroll = h.sel + 1 - rows;
        }
        true
    }

    /// Tıklama: bayta gider ya da listedeki yeri açar.
    pub fn hex_click(&mut self, r: Rect, x: u16, y: u16) {
        let Some(h) = self.hex_tab() else { return };
        let (dx, dy) = (x - r.x, (y - r.y) as usize);
        if h.mode != Mode::Bytes {
            let row = h.scroll + dy;
            if let Some(i) = h.shown().get(row).copied() {
                h.sel = row;
                if let Some(at) = h.target(i) {
                    h.mode = Mode::Bytes;
                    h.go(at);
                }
            }
            return;
        }
        let row = h.top + dy as u64 * h.cols;
        let hit = (0..h.cols).find_map(|i| {
            let a = hex_col(i);
            if (a..a + 3).contains(&dx) {
                return Some((i, false));
            }
            (dx == ascii_col(i, h.cols)).then_some((i, true))
        });
        if let Some((i, ascii)) = hit.filter(|c| row + c.0 < h.f.len) {
            h.ascii = ascii;
            h.go(row + i);
        }
    }

    /// Görünümü `d` satır kaydırır.
    pub fn hex_scroll(h: &mut HexTab, d: isize) {
        if h.mode == Mode::Bytes {
            let rows = h.f.len.div_ceil(h.cols);
            let max = rows.saturating_sub(h.rows) * h.cols;
            h.top = (h.top as i64 + d as i64 * h.cols as i64).clamp(0, max as i64) as u64;
        } else {
            let n = h.shown().len();
            h.scroll = (h.scroll as isize + d).clamp(0, n.saturating_sub(1) as isize) as usize;
        }
    }

    /// Kaydırma çubuğundaki yer (satır olarak).
    pub fn hex_lines(h: &mut HexTab) -> usize {
        match h.mode {
            Mode::Bytes => h.f.len.div_ceil(h.cols) as usize,
            _ => h.shown().len(),
        }
    }

    /// Kaydırma çubuğundan verilen satıra gider.
    pub fn hex_jump(h: &mut HexTab, line: usize) {
        match h.mode {
            Mode::Bytes => h.top = line as u64 * h.cols,
            _ => h.scroll = line,
        }
    }

    /// Hex sekmesini çizer, imlecin ekrandaki yerini döndürür.
    pub fn draw_hex(&mut self, c: &mut Cells, r: Rect, k: usize, on: bool) -> Option<(u16, u16)> {
        self.hex_load(k);
        let t = self.theme;
        let pane = &mut self.panes[k];
        let Some(Tab::Hex(h)) = pane.tabs.get_mut(pane.active) else { return None };
        // Üst satır: boyut ve görünüm düğmeleri.
        let bar = Rect { height: 1, ..r };
        fill(c, bar, Style::new().bg(t.panel));
        let mut buttons = Vec::new();
        for (m, s) in [
            (Mode::Bytes, " Hex "),
            (Mode::Strings, s!(" Metinler ", " Strings ")),
            (Mode::Info, s!(" Bilgi ", " Info ")),
        ] {
            let st = if h.mode == m {
                Style::new().bg(t.accent).fg(t.deep).add_modifier(Modifier::BOLD)
            } else {
                Style::new().bg(t.raised).fg(t.sub)
            };
            buttons.push((s.to_string(), st, Act::HexMode(m)));
        }
        let used: u16 = buttons.iter().map(|b| b.0.width() as u16 + 1).sum();
        let mut note = hex::size(h.f.len);
        if h.f.dirty() > 0 {
            note += &f!(" · {} bayt değişti", " · changed bytes: {}", h.f.dirty());
        }
        put(
            c,
            r.x + 1,
            r.y,
            r.width.saturating_sub(used + 2),
            &note,
            Style::new().bg(t.panel).fg(t.dim),
        );
        let body = Rect { y: r.y + 1, height: r.height.saturating_sub(1), ..r };
        let mut cur = None;
        let (total, top, rows);
        if h.mode == Mode::Bytes {
            let foot = u16::from(body.height > 4);
            let area = Rect { height: body.height - foot, ..body };
            let cols = columns(area.width);
            if h.cols != cols {
                h.cols = cols;
                h.top = h.top / cols * cols;
                h.rows = area.height as u64;
                h.follow();
            }
            h.rows = area.height as u64;
            h.top = h.top.min(h.f.len.saturating_sub(1) / cols * cols);
            let data = h.f.read(h.top, (h.rows * cols) as usize);
            for (row, line) in data.chunks(cols as usize).enumerate() {
                let y = area.y + row as u16;
                let base = h.top + row as u64 * cols;
                put(c, area.x, y, 9, &format!("{base:08x}"), Style::new().fg(t.faint));
                for (i, b) in line.iter().enumerate() {
                    let (i, at) = (i as u64, base + i as u64);
                    let mut fg = match b {
                        0 => t.faint,
                        0x20..0x7f => t.fg,
                        0xff => t.mauve,
                        _ => t.blue,
                    };
                    if h.f.edited(at) {
                        fg = t.orange;
                    }
                    let mut st = Style::new().fg(fg);
                    if h.f.edited(at) {
                        st = st.add_modifier(Modifier::BOLD);
                    }
                    let here = at == h.pos;
                    let mark = |main: bool| -> Style {
                        let bg: Color = if main { t.accent } else { t.select };
                        if here { st.bg(bg).fg(if main { t.deep } else { t.fg }) } else { st }
                    };
                    let (hx, ax) = (area.x + hex_col(i), area.x + ascii_col(i, cols));
                    put(
                        c,
                        hx,
                        y,
                        area.right().saturating_sub(hx),
                        &format!("{b:02x}"),
                        mark(!h.ascii),
                    );
                    let ch = if (0x20..0x7f).contains(b) { *b as char } else { '·' };
                    put(c, ax, y, area.right().saturating_sub(ax), &ch.to_string(), mark(h.ascii));
                    if here && on {
                        cur = Some(if h.ascii { (ax, y) } else { (hx + u16::from(h.low), y) });
                    }
                }
            }
            if h.f.len == 0 {
                put(
                    c,
                    area.x + 1,
                    area.y,
                    area.width - 1,
                    s!("Dosya boş", "The file is empty"),
                    Style::new().fg(t.dim),
                );
            }
            if foot == 1 {
                let b = h.f.read(h.pos, 8);
                let y = body.bottom() - 1;
                fill(c, Rect { y, height: 1, ..body }, Style::new().bg(t.panel));
                put(
                    c,
                    r.x + 1,
                    y,
                    r.width - 2,
                    &inspect(&b, h.pos),
                    Style::new().bg(t.panel).fg(t.sub),
                );
            }
            (total, top, rows) =
                (Self::hex_lines(h), (h.top / cols) as usize, area.height as usize);
            self.hits.push((area, Hit::Hex(k)));
        } else {
            let line = Rect { height: 1, ..body };
            let note = if h.busy {
                s!("Taranıyor…", "Scanning…").to_string()
            } else if h.filter.is_empty() {
                s!(
                    "Yazınca süzer · Enter baytlara gider",
                    "Type to filter · Enter goes to the bytes"
                )
                .into()
            } else {
                format!("⌕ {}", h.filter)
            };
            let fg = if h.filter.is_empty() { t.dim } else { t.accent };
            put(c, line.x + 1, line.y, line.width - 2, &note, Style::new().fg(fg));
            let area = Rect { y: body.y + 1, height: body.height.saturating_sub(1), ..body };
            let count = h.shown().len();
            h.sel = h.sel.min(count.saturating_sub(1));
            let from = h.scroll.min(count);
            let shown = h.shown()[from..count.min(from + area.height as usize)].to_vec();
            let w = area.width.saturating_sub(2);
            for (row, i) in shown.iter().enumerate() {
                let y = area.y + row as u16;
                let sel = on && h.scroll + row == h.sel;
                let bg = if sel { t.raised } else { t.bg };
                fill(c, Rect { y, height: 1, ..area }, Style::new().bg(bg));
                let st = |fg| Style::new().fg(fg).bg(bg);
                let mut x = area.x + 1;
                let end = area.x + 1 + w;
                let mut add = |c: &mut Cells, s: &str, style: Style| {
                    x += put(c, x, y, end.saturating_sub(x), s, style);
                };
                if h.mode == Mode::Strings {
                    let s = &h.strings.as_ref().unwrap().0[*i];
                    add(c, &format!("{:08x} ", s.at), st(t.faint));
                    add(c, if s.wide { "W " } else { "  " }, st(t.mauve));
                    add(c, &s.text.replace('\t', " "), st(t.fg));
                } else {
                    match &h.info.as_ref().unwrap()[*i] {
                        Row::Head(s) => add(c, s, st(t.accent).add_modifier(Modifier::BOLD)),
                        Row::Pair(a, b) => {
                            add(c, &format!("{a}: "), st(t.dim));
                            add(c, b, st(t.fg));
                        }
                        Row::Place(a, b, at) => {
                            add(c, &format!("  {a}"), st(if at.is_some() { t.blue } else { t.fg }));
                            add(c, &format!("  {b}"), st(t.faint));
                        }
                    }
                }
            }
            let full = h.mode == Mode::Strings && h.strings.as_ref().is_some_and(|s| s.1);
            if full {
                let s = f!("İlk {} yazı", "First {} strings", hex::MAX_STRINGS);
                let x = line.right().saturating_sub(s.width() as u16 + 2);
                put(c, x, line.y, line.right() - x, &s, Style::new().fg(t.orange));
            }
            (total, top, rows) = (count, h.scroll, area.height as usize);
            self.hits.push((area, Hit::Hex(k)));
        }
        let side = Rect {
            x: r.right() - 1,
            width: 1,
            y: body.y,
            height: rows.min(body.height as usize) as u16,
        };
        editor_view::scrollbar(c, side, total, top, rows, &t);
        self.hits.push((side, Hit::Scrollbar(k)));
        self.buttons(c, bar, buttons);
        cur
    }
}
