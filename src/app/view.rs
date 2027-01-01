//! Ekran çizimi. Çizilen her tıklanabilir alan `hits` listesine yazılır.

use super::editor_view::{self, Layer, Paint, Scroll, mix};
use super::layout;
use super::menus;
use super::overlay::{Kind, Overlay};
use super::panels::RowItem;
use super::viewer::Source;
use super::*;
use crate::keymap::Command;
use crate::{f, s};
use crate::{lsp, markdown, preview};
use ratatui::Frame;
use ratatui::buffer::Buffer as Cells;
use ratatui::style::{Color, Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Yazı imlecinin ekrandaki yeri.
type Cursor = Option<(u16, u16)>;

/// Sığmayan metni `…` ile keser; kullanılan sütun sayısını döndürür.
pub(super) fn put(c: &mut Cells, x: u16, y: u16, w: u16, s: &str, st: Style) -> u16 {
    if w == 0 || !c.area.contains((x, y).into()) {
        return 0;
    }
    let full = s.width();
    if full <= w as usize {
        return c.set_stringn(x, y, s, w as usize, st).0 - x;
    }
    let (nx, _) = c.set_stringn(x, y, s, w as usize - 1, st);
    c.set_stringn(nx, y, "…", 1, st);
    nx + 1 - x
}

/// Alanı boşlukla ve verilen biçimle doldurur.
pub(super) fn fill(c: &mut Cells, r: Rect, st: Style) {
    let r = r.intersection(c.area);
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let cell = &mut c[(x, y)];
            cell.reset();
            cell.set_style(st);
        }
    }
}

/// Tek satırlık giriş alanı; imleç her zaman görünür.
fn input(c: &mut Cells, r: Rect, b: &Buffer, hint: &str, on: bool, t: &Theme) -> Cursor {
    fill(c, r, Style::new().bg(t.deep).fg(t.fg));
    let text = b.line(0);
    if text.is_empty() {
        put(c, r.x, r.y, r.width, hint, Style::new().fg(t.faint));
    }
    let caret = b.primary();
    let col = |i: usize| crate::text::words::visual_col(&text, i, 4);
    let head = col(caret.head);
    let off = (head + 1).saturating_sub(r.width as usize);
    let sel = caret.range();
    let (mut n, mut x) = (0, 0);
    for g in text.graphemes(true) {
        let w = g.width().max(1);
        if x >= off && x - off + w <= r.width as usize {
            let st = if sel.contains(&n) { Style::new().bg(t.select) } else { Style::new() };
            c.set_stringn(r.x + (x - off) as u16, r.y, g, w, st);
        }
        n += g.chars().count();
        x += w;
    }
    on.then(|| (r.x + ((head - off) as u16).min(r.width.saturating_sub(1)), r.y))
}

/// Terminalin ekranını çizer; imlecin yerini döndürür. `bg` programın boyamadığı yerin rengidir.
pub(super) fn draw_screen(
    c: &mut Cells,
    body: Rect,
    term: &crate::terminal::Terminal,
    t: &Theme,
    bg: Color,
) -> Cursor {
    let s = term.screen();
    let col = |k: vt100::Color, d: Color| match k {
        vt100::Color::Default => d,
        // İlk 16 renk temaya uyar.
        vt100::Color::Idx(i @ 0..=15) => [
            t.select, t.red, t.green, t.yellow, t.blue, t.mauve, t.teal, t.sub, t.faint, t.red,
            t.green, t.yellow, t.blue, t.mauve, t.teal, t.fg,
        ][i as usize],
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    };
    let sel = term.selection.map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
    for y in 0..body.height {
        let mut x = 0;
        while x < body.width {
            let Some(cell) = s.cell(y, x) else { break };
            let (mut fg, mut bgc) = (col(cell.fgcolor(), t.fg), col(cell.bgcolor(), bg));
            if cell.inverse() {
                (fg, bgc) = (bgc, fg);
            }
            if sel.is_some_and(|(a, b)| (y, x) >= a && (y, x) <= b) {
                bgc = t.select;
            }
            let mut m = Modifier::empty();
            for (on, k) in [
                (cell.bold(), Modifier::BOLD),
                (cell.dim(), Modifier::DIM),
                (cell.italic(), Modifier::ITALIC),
                (cell.underline(), Modifier::UNDERLINED),
            ] {
                if on {
                    m |= k;
                }
            }
            let st = Style::new().fg(fg).bg(bgc).add_modifier(m);
            let wide = cell.is_wide() && x + 1 < body.width;
            let k = &mut c[(body.x + x, body.y + y)];
            if cell.has_contents() {
                k.set_symbol(cell.contents());
            }
            k.set_style(st);
            if wide {
                c[(body.x + x + 1, body.y + y)].set_style(st);
            }
            x += 1 + u16::from(wide);
        }
    }
    if s.scrollback() > 0 {
        let m = f!(" ↑ {} satır geride ", " ↑ {} lines back ", s.scrollback());
        let w = m.width() as u16;
        put(
            c,
            body.right().saturating_sub(w),
            body.y,
            w,
            &m,
            Style::new().bg(t.raised).fg(t.yellow),
        );
        return None;
    }
    let (y, x) = s.cursor_position();
    (!s.hide_cursor()).then(|| (body.x + x.min(body.width.saturating_sub(1)), body.y + y))
}

/// Farenin altındaki alanı hafifçe parlatır.
fn shine(c: &mut Cells, r: Rect, t: &Theme) {
    let r = r.intersection(c.area);
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let k = &mut c[(x, y)];
            k.bg = mix(t.fg, k.bg, 14);
            k.fg = mix(t.fg, k.fg, 40);
        }
    }
}

/// Kenarlıklı, başlıklı kutu çizer.
pub(super) fn frame_box(c: &mut Cells, r: Rect, title: &str, t: &Theme) {
    fill(c, r, Style::new().bg(t.panel).fg(t.fg));
    let st = Style::new().fg(t.faint).bg(t.panel);
    let line = "─".repeat(r.width.saturating_sub(2) as usize);
    c.set_string(r.x, r.y, format!("╭{line}╮"), st);
    c.set_string(r.x, r.bottom() - 1, format!("╰{line}╯"), st);
    for y in r.y + 1..r.bottom() - 1 {
        c.set_string(r.x, y, "│", st);
        c.set_string(r.right() - 1, y, "│", st);
    }
    if !title.is_empty() {
        put(
            c,
            r.x + 2,
            r.y,
            r.width.saturating_sub(4),
            &format!(" {title} "),
            Style::new().fg(t.accent).bg(t.panel).add_modifier(Modifier::BOLD),
        );
    }
}

/// Sekmenin metne ve önizlemeye ayrılan yerleri: geniş alanda yan yana, dar ya da dikeyde üst üste.
fn halves(r: Rect, mode: PeekMode) -> (Option<Rect>, Option<Rect>) {
    let tall = super::layout::mode(r.width, r.height).tall();
    match mode {
        PeekMode::Off => (Some(r), None),
        PeekMode::Full => (None, Some(r)),
        // İki yarıya da birkaç satır düşmüyorsa yazılan yer görünür kalır.
        PeekMode::Half if tall && r.height < 7 => (Some(r), None),
        PeekMode::Half if tall => {
            let h = r.height / 2;
            let y = r.y + h + 1;
            (Some(Rect { height: h, ..r }), Some(Rect { y, height: r.bottom() - y, ..r }))
        }
        PeekMode::Half => {
            let w = r.width / 2;
            let x = r.x + w;
            (Some(Rect { width: w, ..r }), Some(Rect { x, width: r.width - w, ..r }))
        }
    }
}

impl App {
    /// Bütün pencereyi çizer ve tıklanabilir yerleri yeniden kurar.
    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        self.size = (area.width, area.height);
        let c = f.buffer_mut();
        let t = self.theme;
        fill(c, area, Style::new().bg(t.bg).fg(t.fg));
        self.hits.clear();
        self.hits.push((area, Hit::Outside));
        if self.focus == Focus::Sidebar && !self.side() {
            self.focus = Focus::Editor;
        }
        if self.far.view.is_some() && self.terms.is_empty() {
            let cur = self.draw_view(c, area);
            self.overlay_from = if self.overlay.is_some() { self.hits.len() } else { usize::MAX };
            let k = self.draw_overlay(c, area);
            let cur = if self.overlay.is_some() { k } else { cur };
            if self.toast.as_ref().is_some_and(|t| t.1 == Level::Bad) {
                self.draw_toast(c, Rect { y: area.bottom() - 1, height: 1, ..area });
            }
            if let Some((x, y)) = cur {
                f.set_cursor_position((x, y));
            }
            return;
        }
        let tall = self.vertical();
        let full = self.full_menu();
        // Kısa pencerede terminal editörü örter; editöre dönülünce çizilmez, içindekiler çalışır.
        let hidden = tall
            && area.height < layout::SHORT
            && self.focus == Focus::Editor
            && self.tab().is_some();
        let l = layout::compute(
            area,
            &layout::Input {
                nav: if tall && !full { s!("Menü", "Menu").width() as u16 + 2 } else { 0 },
                full,
                panel_height: self.state.panel_height,
                menu: menus::width() - 3 + self.menu_at(),
                sidebar: self.side(),
                sidebar_width: self.state.sidebar_width.unwrap_or(33),
                panes: self.panes.len(),
                active_pane: self.pane,
                terminal: self.term_open && !hidden,
                terminal_height: self.state.terminal_height.unwrap_or((area.height / 3).max(8)),
                terminal_first: self.focus == Focus::Terminal || !self.side(),
            },
        );
        self.layout = Some(l.clone());
        if l.too_small {
            let s = f!(
                "Pencere küçük ({}×{}), en az 40×12",
                "Window too small ({}×{}), needs 40×12",
                area.width,
                area.height
            );
            put(c, area.x, area.y + area.height / 2, area.width, &s, Style::new().fg(t.yellow));
            return;
        }
        if let Some(m) = l.menu {
            self.draw_menu(c, m, l.panes.first().map_or(m.right(), |p| p.tabs.x));
        }
        let mut cur: Cursor = None;
        for p in &l.panes {
            let on = p.index == self.pane && self.focus == Focus::Editor;
            self.draw_tabs(c, p.tabs, p.index);
            let k = self.draw_pane(c, p.body, p.index, on);
            cur = cur.or(k.filter(|_| on));
        }
        if let [a, b] = l.panes.as_slice()
            && a.body.y == b.body.y
        {
            for y in a.tabs.y..a.body.bottom() {
                c.set_string(a.tabs.right(), y, "│", Style::new().fg(t.raised));
            }
        }
        if let Some(r) = l.sidebar {
            let k = self.draw_sidebar(c, r, &l);
            cur = cur.or(k.filter(|_| self.focus == Focus::Sidebar));
        }
        if let Some(r) = l.split_x {
            for y in r.y..r.bottom() {
                c.set_string(r.x, y, "│", Style::new().fg(t.raised));
            }
            self.hits.push((r, Hit::SplitX));
        }
        if let Some(r) = l.terminal {
            let k = self.draw_terminal(c, r);
            cur = cur.or(k.filter(|_| self.focus == Focus::Terminal));
        }
        if let Some(r) = l.status {
            self.draw_status(c, r);
        }
        if let Some(r) = l.nav {
            self.draw_nav(c, r);
        }
        self.overlay_from = if self.overlay.is_some() { self.hits.len() } else { usize::MAX };
        if self.overlay.is_none() {
            self.draw_completion(c, area, cur);
            self.draw_hover(c, area, cur);
        } else {
            cur = self.draw_overlay(c, area);
        }
        if l.vertical() {
            // Bildirim alt düğmelerin üstünü kapatmaz.
            self.draw_toast(c, Rect { y: area.bottom() - 2, height: 1, ..area });
        }
        self.glow = self.glow_at();
        if let Some(r) = self.glow {
            shine(c, r, &t);
        }
        if let Some(p) = cur.filter(|p| area.contains((*p).into())) {
            f.set_cursor_position(p);
        }
    }

    /// Farenin altında basılabilir bir şey varsa alanı.
    pub fn glow_at(&self) -> Option<Rect> {
        let (x, y) = self.mouse?;
        let (i, (r, h)) =
            self.hits.iter().enumerate().rev().find(|(_, (r, _))| r.contains((x, y).into()))?;
        if self.overlay.is_some() && i < self.overlay_from && !matches!(h, Hit::Act(Act::Menu(_))) {
            return None;
        }
        let ok = match h {
            Hit::Act(a) => *a != Act::None,
            Hit::ListRow(_) | Hit::SplitX | Hit::Scrollbar(_) | Hit::Minimap(_) => true,
            _ => false,
        };
        ok.then_some(*r)
    }

    /// Üst menüyü ve panel düğmesini çizer.
    fn draw_menu(&mut self, c: &mut Cells, r: Rect, end: u16) {
        let t = self.theme;
        fill(c, Rect { width: end.max(r.right()) - r.x, ..r }, Style::new().bg(t.deep));
        let open = match &self.overlay {
            Some(Overlay::Pick(p)) => p.menu,
            _ => None,
        };
        let at = self.menu_at();
        // Kenar panelini açıp kapatan düğme her zaman aynı yerdedir.
        if at > 0 {
            put(
                c,
                r.x,
                r.y,
                at,
                if self.side() { " « " } else { " » " },
                Style::new().bg(t.deep).fg(t.accent).add_modifier(Modifier::BOLD),
            );
            self.hits.push((Rect { width: at, ..r }, Hit::Act(Act::Cmd(Command::Sidebar))));
        }
        let mut x = r.x + at;
        for (i, s) in menus::titles().into_iter().enumerate().filter(|_| r.width > at) {
            let st = if open == Some(i) {
                Style::new().bg(t.raised).fg(t.accent)
            } else {
                Style::new().bg(t.deep).fg(t.sub)
            };
            let w = put(c, x, r.y, r.right().saturating_sub(x), &format!(" {s} "), st);
            self.hits.push((Rect { x, width: w, ..r }, Hit::Act(Act::Menu(i))));
            x += w;
        }
    }

    /// Sekmede kaydedilmemiş değişiklik var.
    fn dirty(&self, t: &Tab) -> bool {
        match t {
            Tab::Doc { id, .. } => self.doc(*id).is_some_and(|d| d.d.is_dirty()),
            Tab::Hex(h) => h.f.dirty() > 0,
            _ => false,
        }
    }

    /// Bölmenin sekmelerini çizer.
    fn draw_tabs(&mut self, c: &mut Cells, r: Rect, k: usize) {
        let t = self.theme;
        fill(c, r, Style::new().bg(t.deep));
        let n = self.panes[k].tabs.len();
        let active = self.panes[k].active;
        let titles: Vec<String> = (0..n).map(|i| self.tab_title(k, i)).collect();
        let max = (r.width as usize / 2).clamp(12, 28);
        let w: Vec<usize> = titles.iter().map(|s| s.width().min(max) + 5).collect();
        // Etkin sekme görünene kadar soldakiler atlanır.
        let mut first = 0;
        while first < active && w[first..=active].iter().sum::<usize>() > r.width as usize - 4 {
            first += 1;
        }
        // Sığmayan ya da görünmeyen bölmedeki sekmelere listeden ulaşılır.
        let hidden = self.layout.as_ref().is_some_and(|l| l.panes.len() < self.panes.len());
        let full = r;
        let mut r = r;
        let list = hidden || w.iter().sum::<usize>() > r.width as usize;
        if list {
            r.width = r.width.saturating_sub(3);
            put(c, r.right(), r.y, 3, " ▾ ", Style::new().fg(t.dim).bg(t.deep));
            self.hits.push((
                Rect { x: r.right(), width: full.width - r.width, ..r },
                Hit::Act(Act::Tabs(k)),
            ));
        }
        let mut x = r.x;
        if first > 0 {
            x += put(c, x, r.y, 2, "‹ ", Style::new().fg(t.dim).bg(t.deep));
        }
        for i in first..n {
            let left = r.right().saturating_sub(x);
            if left < 6 {
                break;
            }
            let on = i == active;
            let focus = on && k == self.pane;
            let bg = if on { t.bg } else { t.deep };
            let mut st = Style::new().bg(bg).fg(if focus { t.fg } else { t.dim });
            if focus {
                st = st.add_modifier(Modifier::BOLD);
            }
            let wi = (w[i] as u16).min(left);
            let tr = Rect { x, width: wi, ..r };
            fill(c, tr, st);
            put(c, x + 1, r.y, wi.saturating_sub(4), &titles[i], st);
            let dirty = self.dirty(&self.panes[k].tabs[i]);
            self.hits.push((tr, Hit::Act(Act::SelectTab(k, i))));
            let bx = x + wi - 3;
            put(
                c,
                bx,
                r.y,
                3,
                if dirty { " ● " } else { " × " },
                Style::new().bg(bg).fg(if dirty { t.orange } else { t.faint }),
            );
            self.hits.push((Rect { x: bx, width: 3, ..r }, Hit::Act(Act::CloseTab(k, i))));
            x += wi;
        }
        if r.right() - x >= 3 {
            put(c, x, r.y, 3, " + ", Style::new().fg(t.faint).bg(t.deep));
            self.hits.push((Rect { x, width: 3, ..r }, Hit::Act(Act::Cmd(Command::NewTab))));
        }
        // Sürüklenen sekmenin gireceği yer.
        if let Some((_, i)) = self.drop.filter(|d| d.0 == k) {
            let tab = |i| {
                self.hits.iter().find_map(|(r, h)| {
                    matches!(h, Hit::Act(Act::SelectTab(a, b)) if (*a, *b) == (k, i)).then_some(*r)
                })
            };
            let at = tab(i).map_or(x, |r| r.x).min(r.right().saturating_sub(1));
            put(c, at, r.y, 1, "▎", Style::new().fg(t.accent).bg(t.raised));
        }
    }

    /// Dikey pencerenin sol altındaki Menü düğmesi: paneli açar, kapatır.
    fn draw_nav(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let bg = if self.side() { t.raised } else { t.deep };
        let st = Style::new().bg(bg).fg(t.accent).add_modifier(Modifier::BOLD);
        put(c, r.x, r.y, r.width, &format!(" {} ", s!("Menü", "Menu")), st);
        self.hits.push((r, Hit::Act(Act::Cmd(Command::Sidebar))));
    }

    /// Bildirimi çizer.
    fn draw_toast(&mut self, c: &mut Cells, r: Rect) {
        if let Some((s, l, _)) = &self.toast {
            let t = &self.theme;
            let col = match l {
                Level::Info => t.blue,
                Level::Good => t.green,
                Level::Bad => t.red,
            };
            let st = Style::new().bg(col).fg(t.deep);
            fill(c, r, st);
            put(c, r.x + 1, r.y, r.width - 2, s, st);
        }
    }

    /// Durum satırını ve düğmelerini çizer.
    fn draw_status(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let tip = self.drag_tip().or_else(|| self.tree_bar_tip().map(String::from));
        let base = Style::new().bg(t.deep).fg(t.sub);
        fill(c, r, base);
        let vertical = self.layout.as_ref().is_some_and(|l| l.vertical());
        // Terminal ve komut paleti (`>_`) düğmeleri her genişlikte sağdadır.
        let mut term = s!(" Terminal ", " Terminal ");
        let cmds = " >_ ";
        let size = |t: &str| (t.width() + cmds.width()) as u16 + 8;
        if size(term) + 8 > r.width {
            term = s!(" Trm ", " Term ");
        }
        let all = r;
        let r = Rect { width: r.width.saturating_sub(size(term)), ..r };
        // Düğmelerin zemini çubukla aynıdır; yalnızca yazı renkleri ayrılır.
        let btn = base;
        let on = base.fg(t.accent).add_modifier(Modifier::BOLD);
        let open = self.layout.as_ref().is_some_and(|l| l.terminal.is_some());
        let busy = self.is_running();
        let (mark, col) = if busy { (" ■ ▾ ", t.red) } else { (" ▶ ▾ ", t.green) };
        let v = vec![
            (mark.into(), btn.fg(col), Act::Cmd(Command::Run)),
            (term.into(), if open { on } else { btn }, Act::Cmd(Command::Terminal)),
            (
                cmds.into(),
                // Sol üstteki panel düğmesiyle aynı renk.
                on,
                Act::Cmd(Command::Palette),
            ),
        ];
        self.buttons(c, all, v);
        // `▾` ayrı düğmedir: diğer çalıştırma seçeneklerini açar.
        let run =
            self.hits.iter().rev().find(|h| h.1 == Hit::Act(Act::Cmd(Command::Run))).map(|h| h.0);
        if let Some(b) = run {
            let arrow = Rect { x: b.right() - 2, width: 2, ..b };
            put(c, arrow.x, arrow.y, 2, "▾ ", btn);
            self.hits.push((arrow, Hit::Act(Act::Cmd(Command::RunPick))));
        }
        let pos = self.current_doc().map_or(0, |d| {
            let (l, k) = d.d.buffer.line_col(d.d.buffer.primary().head);
            format!(" {}:{} ", l + 1, k + 1).len() as u16
        });
        let mut x = r.x;
        let vim = self.vim_label();
        let mut item = |a: &mut App, c: &mut Cells, s: &str, st: Style, act: Option<Act>| {
            // Konuma hep yer kalır.
            let left = r.right().saturating_sub(pos + x);
            let w = if left < 4 { 0 } else { put(c, x, r.y, left, s, st) };
            if let Some(act) = act.filter(|_| w > 0) {
                a.hits.push((Rect { x, width: w, ..r }, Hit::Act(act)));
            }
            x += w;
        };
        if crate::config::private() {
            let st = Style::new().bg(t.mauve).fg(t.deep).add_modifier(Modifier::BOLD);
            item(self, c, s!(" Anonim ", " Private "), st, Some(Act::Cmd(Command::Private)));
        }
        if let Some((mode, keys)) = vim {
            let col = match mode {
                crate::vim::Mode::Normal => t.blue,
                crate::vim::Mode::Insert => t.green,
                _ => t.mauve,
            };
            let st = Style::new().bg(col).fg(t.deep).add_modifier(Modifier::BOLD);
            item(self, c, &format!(" {} ", mode.label()), st, Some(Act::Cmd(Command::VimMode)));
            if !keys.is_empty() {
                item(self, c, &format!(" {keys} "), base.fg(t.yellow), None);
            }
        }
        if let Some(g) = self.git.clone() {
            let mut s = format!(" ⎇ {}", g.branch);
            if g.ahead > 0 {
                s += &format!(" ↑{}", g.ahead);
            }
            if g.behind > 0 {
                s += &format!(" ↓{}", g.behind);
            }
            item(
                self,
                c,
                &(s + " "),
                Style::new().bg(t.raised).fg(t.mauve),
                Some(Act::Cmd(Command::SwitchBranch)),
            );
        }
        // Proje panelinde yazıyorsa burada yinelenmez.
        let twice = self.side() && self.panel == Panel::Files && !self.empty;
        if let Some(n) = self.session.clone().filter(|_| !twice) {
            let act = Act::Cmd(Command::OpenSession);
            item(self, c, &format!(" ◈ {n} "), base.fg(t.teal), Some(act));
        }
        if let Some(b) = self.git_busy {
            item(self, c, &format!(" {b}…"), base.fg(t.orange), None);
        }
        let (mut e, mut w) = (0, 0);
        for d in self.problems.values().flatten() {
            e += usize::from(d.severity == 1);
            w += usize::from(d.severity == 2);
        }
        if e + w > 0 {
            // Aynı paneli açan iki sayı tek düğmedir.
            let act = Act::Cmd(Command::ShowProblems);
            let parts = [(format!(" ●{e} "), t.red), (format!("●{w} "), t.yellow)];
            item(self, c, &parts.iter().map(|p| p.0.as_str()).collect::<String>(), base, Some(act));
            if let Some((b, _)) = self.hits.last().cloned() {
                let mut at = b.x;
                for (s, col) in parts {
                    at += put(c, at, b.y, b.right().saturating_sub(at), &s, base.fg(col));
                }
            }
        }
        if e + w == 0 && self.lsp_error.is_some() {
            item(
                self,
                c,
                s!(" dil sunucusu yok ", " no language server "),
                base.fg(t.orange),
                Some(Act::Cmd(Command::ShowProblems)),
            );
        }
        if !self.changes.is_empty() {
            item(
                self,
                c,
                &f!(" ◆ {} dosya değişti ", " ◆ changed files: {} ", self.changes.len()),
                base.fg(t.mauve),
                Some(Act::Cmd(Command::ShowChanges)),
            );
        }
        if let Some(b) = self.lsp_busy.clone() {
            item(
                self,
                c,
                &format!(" {}…", b.chars().take(24).collect::<String>()),
                base.fg(t.faint),
                None,
            );
        }
        let left = x;
        // Sağ taraf: konum, girinti, dil.
        let mut right: Vec<(String, Style, Option<Act>)> = Vec::new();
        if let Some(d) = self.current_doc() {
            let b = &d.d.buffer;
            let (l, k) = b.line_col(b.primary().head);
            let n = b.carets().len();
            let sel: usize = b.carets().iter().map(|c| c.range().len()).sum();
            let mut s = format!(" {}:{} ", l + 1, k + 1);
            if n > 1 {
                s = f!(" {n} imleç{s}", " {n} cursors{s}"; n, s);
            } else if sel > 0 {
                s = f!(" {sel} seçili{s}", " {sel} selected{s}"; sel, s);
            }
            let i = b.indent;
            right.push((s, base.fg(t.fg), Some(Act::Cmd(Command::GotoLine))));
            right.push((
                format!(
                    " {}: {} ",
                    if i.tabs { s!("Sekme", "Tabs") } else { s!("Boşluk", "Spaces") },
                    i.width
                ),
                base,
                Some(Act::Cmd(Command::IndentSettings)),
            ));
            let mut enc = String::new();
            if d.d.encoding != (crate::document::Encoding::Utf8 { bom: false }) {
                enc += d.d.encoding.name();
            }
            match d.d.eol {
                crate::document::Eol::Crlf => enc += " CRLF",
                crate::document::Eol::Mixed => {
                    enc += s!(" karışık satır sonu", " mixed line endings")
                }
                crate::document::Eol::Lf => {}
            }
            if !enc.is_empty() {
                right.push((format!(" {} ", enc.trim()), base, None));
            }
            let ext = d.d.ext();
            let py = super::python::is_python(&ext);
            let name = d.syntax.unwrap_or(s!("Düz metin", "Plain text"));
            // Python dosyasında dilin yerine sürüm ve sanal ortam yazar.
            let (name, act) = if py {
                let v = self.python_seen().map_or_else(|| name.to_string(), |p| p.label());
                (v, Some(Act::Cmd(Command::PythonEnv)))
            } else {
                // Assembly'de işlemci yazar; tıklayınca değişir.
                match self.asm_seen().first() {
                    Some(a) => (a.name.clone(), Some(Act::Cmd(Command::AsmArch))),
                    None => {
                        let known = crate::servers::for_ext(&ext).next().is_some();
                        (name.to_string(), known.then_some(Act::Cmd(Command::Server)))
                    }
                }
            };
            // Sürümler aranırken sondaki boşluğun yerine `…` gelir; düğmenin boyu değişmez.
            let end = if py && self.python_busy { "…" } else { " " };
            right.push((format!(" {name}{end}"), base.fg(t.blue), act));
        }
        // Çubuktaki kısa düğmelerin ne yaptığı burada yazar.
        let hint = match self.focus {
            Focus::Terminal => {
                f!(" {} editöre dön ", " {} back to editor ", self.keys.label(Command::FocusNext))
            }
            Focus::Sidebar => match self.panel {
                Panel::Git => {
                    s!(" Space hazırla · Enter fark ", " Space stage · Enter diff ").into()
                }
                Panel::Changes => {
                    s!(" Enter fark · Space görüldü ", " Enter diff · Space seen ").into()
                }
                Panel::Graph => {
                    s!(" Enter merkez · Space aç ", " Enter center · Space open ").into()
                }
                _ => s!(
                    " Enter aç · Tab panel · Shift+F10 menü ",
                    " Enter open · Tab panel · Shift+F10 menu "
                )
                .into(),
            },
            Focus::Editor => String::new(),
        };
        let hint = tip.map_or(hint, |t| format!(" {t} "));
        right.push((hint, base.fg(t.dim), None));
        // Dar ekranda en az gerekli olan (ipucu, sonra dil) düşer.
        while right.len() > 1
            && right.iter().map(|i| i.0.width()).sum::<usize>() + left as usize > r.right() as usize
        {
            right.pop();
        }
        let total: usize = right.iter().map(|i| i.0.width()).sum();
        let mut x = r.right().saturating_sub(total as u16).max(left);
        for (s, st, a) in right {
            let w = put(c, x, r.y, r.right().saturating_sub(x), &s, st);
            if let Some(a) = a {
                self.hits.push((Rect { x, width: w, ..r }, Hit::Act(a)));
            }
            x += w;
        }
        if self.toast.is_some() && !vertical {
            self.draw_toast(c, r);
        }
    }

    // ---- editör bölmesi ----

    /// Bölmenin etkin sekmesini çizer.
    fn draw_pane(&mut self, c: &mut Cells, r: Rect, k: usize, on: bool) -> Cursor {
        let t = self.theme;
        let mut r = r;
        (self.panes[k].area, self.panes[k].peek) = (r, Rect::default());
        if r.height == 0 {
            return None;
        }
        let active = self.panes[k].active;
        let mut cur = None;
        match self.panes[k].tabs.get(active) {
            None => {
                self.draw_welcome(c, r);
                return None;
            }
            Some(Tab::Doc { id, peek, .. }) => {
                let (id, mut mode) = (*id, peek.mode);
                // Adı değişip önizlenemeyen dosya yalnızca metin olarak kalır.
                if self.doc(id).is_some_and(|d| !d.previews()) {
                    mode = PeekMode::Off;
                    if let Some(Tab::Doc { peek, .. }) = self.panes[k].tabs.get_mut(active) {
                        peek.mode = mode;
                    }
                }
                if self.doc(id).is_some_and(|d| d.d.conflict) {
                    self.draw_conflict(c, Rect { height: 1, ..r }, id);
                    r.y += 1;
                    r.height -= 1;
                }
                let (text, peek) = halves(r, mode);
                self.panes[k].peek = peek.unwrap_or_default();
                let Some(a) = text else {
                    self.draw_preview(c, r, k, id);
                    return None;
                };
                if let Some(p) = peek.filter(|p| p.y > a.y) {
                    let line = "─".repeat(r.width as usize);
                    put(c, r.x, p.y - 1, r.width, &line, Style::new().fg(t.raised).bg(t.bg));
                }
                r = a;
                if k == self.pane && self.find.is_some() {
                    let h = if self.find.as_ref().unwrap().with_replace { 2 } else { 1 };
                    let h = h.min(r.height.saturating_sub(1));
                    cur = self.draw_find(c, Rect { height: h, ..r }, on);
                    r.y += h;
                    r.height -= h;
                }
                let e = self.draw_editor(c, r, k, id, on);
                self.draw_marks(c, k, id);
                cur = cur.or(e);
                // Metnin bu çizimdeki kaydırması izlensin diye sonra çizilir.
                if let Some(a) = peek {
                    self.draw_preview(c, a, k, id);
                    let held = |t: &Tab| matches!(t, Tab::Doc { peek, .. } if peek.held);
                    if self.panes[k].tabs.get(active).is_some_and(held) {
                        cur = None;
                    }
                }
            }
            Some(Tab::View(_)) => self.draw_viewer(c, r, k),
            Some(Tab::Image(..)) => self.draw_image(c, r, k),
            Some(Tab::Hex(_)) => cur = self.draw_hex(c, r, k, on),
            Some(Tab::Graph) => self.draw_graph(c, r),
            Some(Tab::Docker) => self.draw_docker(c, r),
        }
        cur
    }

    /// Sekme yokken görünen başlangıç ekranı.
    fn draw_welcome(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let items = [
            (s!("Dosya bul", "Find file"), Command::FindFile),
            (s!("Komutlar", "Commands"), Command::Palette),
            (s!("Projede ara", "Search project"), Command::ProjectSearch),
            ("Terminal", Command::Terminal),
            (s!("Yeni dosya", "New file"), Command::NewTab),
            (s!("Yardım", "Help"), Command::Help),
        ];
        let w = 30.min(r.width);
        let x = r.x + (r.width - w) / 2;
        let mut y = r.y + r.height.saturating_sub(items.len() as u16 + 3) / 2;
        put(c, x, y, w, "yont", Style::new().fg(t.accent).add_modifier(Modifier::BOLD));
        y += 2;
        for (s, cmd) in items {
            if y >= r.bottom() {
                break;
            }
            put(c, x, y, w, s, Style::new().fg(t.sub));
            let l = self.keys.label(cmd).to_string();
            put(c, x + w - l.width() as u16, y, 12, &l, Style::new().fg(t.blue));
            self.hits.push((Rect { x, y, width: w, height: 1 }, Hit::Act(Act::Cmd(cmd))));
            y += 1;
        }
    }

    /// Sağdan sola düğme dizer; kalan genişliği döndürür.
    pub(super) fn buttons(&mut self, c: &mut Cells, r: Rect, v: Vec<(String, Style, Act)>) -> u16 {
        let mut x = r.right();
        for (s, st, a) in v.into_iter().rev() {
            let w = s.width() as u16;
            if x < r.x + w {
                break;
            }
            x -= w;
            put(c, x, r.y, w, &s, st);
            if a != Act::None {
                self.hits.push((Rect { x, y: r.y, width: w, height: 1 }, Hit::Act(a)));
            }
            x = x.saturating_sub(1).max(r.x);
        }
        x.saturating_sub(r.x)
    }

    /// Dışarıdan değişen dosya uyarısını çizer.
    fn draw_conflict(&mut self, c: &mut Cells, r: Rect, id: u64) {
        let t = self.theme;
        let bg = mix(t.orange, t.bg, 30);
        fill(c, r, Style::new().bg(bg).fg(t.fg));
        let b = |s: &str, a| (format!(" {s} "), Style::new().bg(t.raised).fg(t.fg), a);
        let w = self.buttons(
            c,
            r,
            vec![
                b(s!("Karşılaştır", "Compare"), Act::CompareDisk(id)),
                b(s!("Benimki", "Mine"), Act::KeepMine(id)),
                b(s!("Diskteki", "On disk"), Act::Reload(id)),
            ],
        );
        put(
            c,
            r.x + 1,
            r.y,
            w.saturating_sub(1),
            s!("Dosya dışarıdan değişti", "File changed on disk"),
            Style::new().bg(bg).fg(t.fg).add_modifier(Modifier::BOLD),
        );
    }

    /// Dosyada arama satırını çizer.
    fn draw_find(&mut self, c: &mut Cells, r: Rect, on: bool) -> Cursor {
        let t = self.theme;
        let f = self.find.take()?;
        fill(c, r, Style::new().bg(t.panel));
        let sel = self.current_doc().map(|d| d.d.buffer.primary().range());
        let at = sel.and_then(|s| f.hits.iter().position(|h| *h == s));
        let n = f.hits.len();
        let info = if f.error {
            s!("hatalı ifade", "bad pattern").into()
        } else {
            at.map_or(format!("{n}"), |i| format!("{}/{n}", i + 1))
        };
        let tog = |b: bool| {
            if b {
                Style::new().bg(t.accent).fg(t.deep)
            } else {
                Style::new().bg(t.raised).fg(t.dim)
            }
        };
        let b = Style::new().bg(t.raised).fg(t.sub);
        let mut cur = None;
        let label = 9;
        let row = Rect { height: 1, ..r };
        let w = self.buttons(
            c,
            row,
            vec![
                (
                    format!(" {info} "),
                    Style::new().bg(t.panel).fg(
                        if f.error || (n == 0 && f.query.rope().len_chars() > 0) {
                            t.red
                        } else {
                            t.dim
                        },
                    ),
                    Act::None,
                ),
                (" Aa ".into(), tog(f.q.case), Act::ToggleCase),
                (" .* ".into(), tog(f.q.regex), Act::ToggleRegex),
                (" ↑ ".into(), b, Act::Cmd(Command::FindPrev)),
                (" ↓ ".into(), b, Act::Cmd(Command::FindNext)),
                (" × ".into(), b, Act::FindClose),
            ],
        );
        put(c, r.x + 1, r.y, label, s!("Bul", "Find"), Style::new().bg(t.panel).fg(t.sub));
        let fr = Rect { x: r.x + label, y: r.y, width: w.saturating_sub(label + 1), height: 1 };
        self.hits.push((fr, Hit::FindField(0, fr)));
        cur = cur.or(input(
            c,
            fr,
            &f.query,
            s!("aranacak metin", "text to find"),
            on && f.focus && f.field == 0,
            &t,
        ));
        if r.height > 1 {
            let row = Rect { y: r.y + 1, ..row };
            let w = self.buttons(
                c,
                row,
                vec![
                    (s!(" Değiştir ", " Replace ").into(), b, Act::ReplaceOne),
                    (s!(" Tümü ", " All ").into(), b, Act::ReplaceAll),
                ],
            );
            put(
                c,
                r.x + 1,
                row.y,
                label,
                s!("Değiştir", "Replace"),
                Style::new().bg(t.panel).fg(t.sub),
            );
            let fr = Rect {
                x: r.x + label + 1,
                y: row.y,
                width: w.saturating_sub(label + 2),
                height: 1,
            };
            self.hits.push((fr, Hit::FindField(1, fr)));
            cur = cur.or(input(
                c,
                fr,
                &f.replace,
                s!("yeni metin", "new text"),
                on && f.focus && f.field == 1,
                &t,
            ));
        }
        self.find = Some(f);
        cur
    }

    /// Metni; renkler, seçim, sorunlar ve minimapla birlikte çizer.
    fn draw_editor(&mut self, c: &mut Cells, r: Rect, k: usize, id: u64, on: bool) -> Cursor {
        if r.height == 0 {
            return None;
        }
        let t = self.theme;
        let numbers = self.cfg.line_numbers && r.width >= 30;
        let guides = self.cfg.indent_guides;
        let di = self.docs.iter().position(|d| d.d.id == id)?;
        let vim = self.vim_cursor(id, &self.docs[di].d.buffer);
        // Görünen satırların hata ayıklama işaretleri.
        let stop: Vec<(usize, u8)> = match self.docs[di].d.path.as_deref() {
            Some(p) => self.debug_signs(p),
            None => Vec::new(),
        };
        let stops = |l: usize| {
            let i = stop.binary_search_by_key(&l, |s| s.0).ok()?;
            Some(match stop[i].1 {
                2 => ("▶", t.yellow, true),
                1 => ("○", t.red, false),
                _ => ("●", t.red, false),
            })
        };
        // Minimap yalnızca metne yer kaldığında görünür.
        let full = r;
        let mw = if self.minimap && r.width >= 64 && r.height >= 6 {
            (r.width / 9).clamp(8, 14)
        } else {
            0
        };
        let r = Rect { width: r.width - mw, ..r };
        let pane = &mut self.panes[k];
        let active = pane.active;
        let Tab::Doc { scroll, .. } = &mut pane.tabs[active] else { return None };
        let d = &mut self.docs[di];
        let b = &d.d.buffer;
        let wrap = d.d.wrap;
        let gw = editor_view::gutter_width(b, numbers);
        let text = Rect { x: r.x + gw, width: r.width.saturating_sub(gw + 1), ..r };
        if std::mem::take(&mut pane.follow) {
            editor_view::follow(b, scroll, text, wrap);
        }
        scroll.line = scroll.line.min(b.len_lines() - 1);
        let s: Scroll = *scroll;
        let g = editor_view::geometry(b, r, s, wrap, numbers);
        pane.geom = g.clone();
        let (first, last) =
            (g.rows.first().map_or(0, |r| r.line), g.rows.last().map_or(0, |r| r.line));
        // Markdown'da kod bloğu dışındaki satırlar canlı biçimlenir.
        let md = matches!(d.d.ext().as_str(), "md" | "markdown");
        if md && d.code.0 != b.version() {
            let lines: Vec<String> = (0..b.len_lines()).map(|i| b.line(i)).collect();
            d.code = (b.version(), markdown::code_lines(lines.iter().map(String::as_str)));
        }
        let code = &d.code.1;
        let hl = &d.hl;
        let spans = |l: usize| -> Option<Spans> {
            if md && !code.get(l).copied().unwrap_or(false) {
                Some(markdown::style_line(&b.line(l), &t).into())
            } else {
                hl.get(l).filter(|s| !s.is_empty()).cloned()
            }
        };
        let (from, to) = (b.pos_at(first, 0), b.pos_at(last, usize::MAX >> 1) + 1);
        let vis = |r: &Range<usize>| r.start <= to && r.end >= from;
        let lay = |range, bg, fg, underline| Layer { range, bg, fg, underline };
        let mut layers = Vec::new();
        if k == self.pane
            && let Some(f) = &self.find
        {
            layers.extend(
                f.hits
                    .iter()
                    .filter(|r| vis(r))
                    .map(|r| lay(r.clone(), Some(mix(t.yellow, t.bg, 30)), None, None)),
            );
        }
        for x in d.diags.iter().filter(|x| x.start.line <= last && x.end.line >= first) {
            if x.start.line >= b.len_lines() || x.end.line >= b.len_lines() {
                continue;
            }
            let a = b.pos_at(x.start.line, lsp::from_utf16(&b.line(x.start.line), x.start.utf16));
            let z =
                b.pos_at(x.end.line, lsp::from_utf16(&b.line(x.end.line), x.end.utf16)).max(a + 1);
            let col = [t.red, t.yellow, t.blue, t.teal][(x.severity.clamp(1, 4) - 1) as usize];
            if x.severity <= 2 {
                layers.push(lay(a..z, None, None, Some(col)));
            }
        }
        if on && let Some((p, q)) = b.bracket_pair() {
            layers.push(lay(p..p + 1, Some(t.raised), Some(t.yellow), None));
            layers.push(lay(q..q + 1, Some(t.raised), Some(t.yellow), None));
        }
        layers.extend(
            b.carets()
                .iter()
                .map(|c| c.range())
                .filter(|r| !r.is_empty() && vis(r))
                .map(|r| lay(r, Some(t.select), None, None)),
        );
        let diags = &d.diags;
        let signs = |l: usize| {
            diags
                .iter()
                .filter(|x| x.start.line == l && x.severity <= 2)
                .map(|x| x.severity)
                .min()
                .map(|s| if s == 1 { t.red } else { t.yellow })
        };
        editor_view::draw(
            c,
            r,
            b,
            &g,
            &Paint {
                scrollbar: mw == 0,
                theme: &t,
                spans: &spans,
                layers,
                hunks: &d.hunks,
                marks: &d.d.marks,
                signs: &signs,
                stops: &stops,
                numbers,
                guides,
                focused: on,
            },
        );
        let mut far = 0..0;
        if mw > 0 {
            let area = Rect { x: r.right(), width: mw - 1, ..r };
            let hits = self.find.as_ref().filter(|_| k == self.pane).map_or(&[][..], |f| &f.hits);
            let top = editor_view::minimap(c, area, b, &d.hl, (first, last), &d.d.marks, hits, &t);
            pane.mini = (area, top);
            far = top..top + r.height as usize * 4;
            let bar = Rect { x: full.right() - 1, width: 1, ..full };
            fill(c, bar, Style::new().bg(t.bg));
            editor_view::scrollbar(c, bar, b.len_lines(), g.scroll.line, full.height as usize, &t);
        }
        let head = match on {
            true => vim.unwrap_or(b.primary().head),
            false => b.primary().head,
        };
        let cur = g.screen_of(b, head);
        // İmlecin satırındaki sorun, satır sonunda gösterilir.
        if on {
            let (cl, _) = b.line_col(b.primary().head);
            let msg = d.diags.iter().filter(|x| x.start.line == cl).min_by_key(|x| x.severity);
            if let Some(x) = msg
                && let Some((ex, ey)) = g.screen_of(b, b.pos_at(cl, usize::MAX >> 1))
                && ex + 6 < g.text.right()
            {
                let col = [t.red, t.yellow, t.blue, t.teal][(x.severity.clamp(1, 4) - 1) as usize];
                put(
                    c,
                    ex + 3,
                    ey,
                    g.text.right() - ex - 3,
                    &x.message.replace('\n', " "),
                    Style::new().fg(mix(col, t.bg, 75)).bg(t.panel).add_modifier(Modifier::ITALIC),
                );
            }
        }
        let want = first.saturating_sub(20)..last + r.height as usize + 20;
        self.want_highlight(
            id,
            if far.is_empty() { want } else { want.start.min(far.start)..want.end.max(far.end) },
        );
        self.hits.push((r, Hit::Text(k)));
        self.hits.push((Rect { width: g.gutter, ..r }, Hit::Gutter(k)));
        if mw > 0 {
            self.hits.push((Rect { x: r.right(), width: mw - 1, ..r }, Hit::Minimap(k)));
        }
        let bar = Rect { x: full.right() - 1, width: 1, ..full };
        self.hits.push((bar, Hit::Scrollbar(k)));
        cur
    }

    /// Önizlemeyi çizer.
    fn draw_preview(&mut self, c: &mut Cells, r: Rect, k: usize, id: u64) {
        let t = self.theme;
        fill(c, r, Style::new().bg(t.panel).fg(t.fg));
        let mut r = r;
        let Some((kind, path)) =
            self.doc(id).and_then(|d| Some((preview::kind(&d.d.ext())?, d.d.path.clone())))
        else {
            return;
        };
        // Terminaldeki HTML yalnızca bir taslaktır; tam görünüm tarayıcıdadır.
        if kind == preview::Kind::Html
            && let Some(p) = path
            && r.height > 3
        {
            let b = Style::new().bg(t.raised).fg(t.fg);
            self.buttons(
                c,
                Rect { height: 1, width: r.width - 1, ..r },
                vec![(s!(" Tarayıcıda aç ", " Open in browser ").into(), b, Act::External(p))],
            );
            r.y += 1;
            r.height -= 1;
        }
        let wide = matches!(kind, preview::Kind::Csv(_));
        let w = r.width.saturating_sub(4).min(if wide { u16::MAX } else { 100 });
        let Some(d) = self.docs.iter().find(|d| d.d.id == id) else { return };
        let v = d.d.buffer.version();
        let pane = &mut self.panes[k];
        if !matches!(&pane.preview, Some((a, b, dk, _)) if (*a, *b, *dk) == (v ^ id << 32, w, t.id))
        {
            pane.preview = Some((
                v ^ id << 32,
                w,
                t.id,
                preview::render(kind, &d.d.buffer.text(), w as usize, &t),
            ));
        }
        let lines = &pane.preview.as_ref().unwrap().3;
        let max = lines.len().saturating_sub(r.height as usize);
        let active = pane.active;
        let Tab::Doc { scroll, peek, .. } = &mut pane.tabs[active] else { return };
        // Metin de görünüyorsa onun kaydırması izlenir; bağlantıdan gelen yer öne geçer.
        let top =
            Some(scroll.line).filter(|l| peek.mode == PeekMode::Half && peek.sync != Some(*l));
        peek.sync = top.or(peek.sync);
        if let Some(s) = peek.want.take().or(top) {
            peek.top = if s == 0 { 0 } else { lines.partition_point(|l| l.src < s) };
        }
        peek.top = peek.top.min(max);
        let s = peek.top;
        let mut hits = Vec::new();
        for (i, l) in lines.iter().skip(s).take(r.height as usize).enumerate() {
            let y = r.y + i as u16;
            let mut x = r.x + 2;
            for (text, st) in &l.spans {
                x = c.set_stringn(x, y, text, r.right().saturating_sub(x) as usize, *st).0;
            }
            for (a, act) in &l.actions {
                hits.push((
                    Rect { x: r.x + 2 + a.start as u16, y, width: a.len() as u16, height: 1 },
                    Hit::Act(Act::Preview(act.clone())),
                ));
            }
        }
        editor_view::scrollbar(
            c,
            Rect { x: r.right() - 1, width: 1, ..r },
            lines.len(),
            s,
            r.height as usize,
            &t,
        );
        self.hits.push((r, Hit::View(k)));
        self.hits.extend(hits.into_iter().map(|(a, h)| (a.intersection(r), h)));
        self.hits.push((Rect { x: r.right() - 1, width: 1, ..r }, Hit::Scrollbar(k)));
    }

    /// Görseli yarım bloklarla çizer.
    fn draw_image(&mut self, c: &mut Cells, r: Rect, k: usize) {
        let t = self.theme;
        fill(c, r, Style::new().bg(t.panel));
        let pane = &mut self.panes[k];
        let active = pane.active;
        let Tab::Image(_, pic) = &mut pane.tabs[active] else { return };
        let info = Rect { y: r.bottom() - 1, height: 1, ..r };
        let area = Rect {
            x: r.x + 1,
            width: r.width.saturating_sub(2),
            height: r.height.saturating_sub(2),
            ..r
        };
        let text = match pic {
            None => s!("Görsel açılıyor…", "Loading image…").to_string(),
            Some(p) => match &p.img {
                Err(e) => f!("Görsel açılamadı: {e}", "Could not open the image: {e}"; e),
                Ok(_) => format!("{} × {} · {} KB", p.size.0, p.size.1, p.bytes.div_ceil(1024)),
            },
        };
        if area.height > 0
            && let Some(img) = pic.as_mut().and_then(|p| p.fit(area.width, area.height))
        {
            let (w, h) = (img.width() as u16, img.height().div_ceil(2) as u16);
            let (x0, y0) = (
                area.x + (area.width - w.min(area.width)) / 2,
                area.y + (area.height - h.min(area.height)) / 2,
            );
            for y in 0..h.min(area.height) {
                for x in 0..w.min(area.width) {
                    let px = |y: u32| {
                        if y < img.height() {
                            preview::blend(img.get_pixel(x as u32, y), t.panel)
                        } else {
                            t.panel
                        }
                    };
                    c[(x0 + x, y0 + y)]
                        .set_symbol("▀")
                        .set_fg(px(y as u32 * 2))
                        .set_bg(px(y as u32 * 2 + 1));
                }
            }
        }
        put(c, info.x + 1, info.y, info.width - 1, &text, Style::new().bg(t.panel).fg(t.dim));
        self.hits.push((r, Hit::View(k)));
    }

    /// Farkı, commit'i ya da metni çizer.
    fn draw_viewer(&mut self, c: &mut Cells, r: Rect, k: usize) {
        let t = self.theme;
        let on = k == self.pane && self.focus == Focus::Editor;
        let pane = &mut self.panes[k];
        let active = pane.active;
        let Tab::View(v) = &mut pane.tabs[active] else { return };
        v.build_commit(r.width as usize, &t);
        let mut r = r;
        if let Some(f) = v.filter.as_ref().filter(|_| r.height > 3) {
            let bar = Rect { height: 1, ..r };
            (r.y, r.height) = (r.y + 1, r.height - 1);
            fill(c, bar, Style::new().bg(t.panel));
            let (text, col) = if f.query.is_empty() {
                (s!("Aramak için yaz", "Type to search").to_string(), t.faint)
            } else {
                (f.query.clone() + "▏", t.fg)
            };
            let st = Style::new().bg(t.panel);
            put(c, bar.x + 1, bar.y, 2, "⌕", st.fg(t.accent));
            put(c, bar.x + 3, bar.y, bar.width.saturating_sub(4), &text, st.fg(col));
            if v.lines.is_empty() {
                fill(c, r, Style::new().bg(t.bg));
                put(c, r.x + 1, r.y, r.width - 1, s!("Eşleşme yok", "No matches"), {
                    Style::new().bg(t.bg).fg(t.dim)
                });
            }
        }
        let head = match &v.commit {
            Some((c, Some(i))) if r.height > 3 => {
                let bar = Rect { height: 1, ..r };
                (r.y, r.height) = (r.y + 1, r.height - 1);
                Some((bar, c.clone(), *i, v.path.clone()))
            }
            _ => None,
        };
        pane.area = r;
        v.scroll = v.scroll.min(v.lines.len().saturating_sub(1));
        let (scroll, total) = (v.scroll, v.lines.len());
        let mut buttons = Vec::new();
        for (i, l) in v.lines.iter().skip(scroll).take(r.height as usize).enumerate() {
            let y = r.y + i as u16;
            let row = Rect { y, height: 1, ..r };
            let bg = if on && scroll + i == v.sel && v.source != Source::Text {
                mix(t.select, l.bg.unwrap_or(t.bg), 60)
            } else {
                l.bg.unwrap_or(t.bg)
            };
            fill(c, row, Style::new().bg(bg));
            let mut x = r.x;
            for (s, st) in &l.spans {
                x = c.set_stringn(x, y, s, r.right().saturating_sub(x + 1) as usize, *st).0;
            }
            if let Some(h) = l.hunk {
                let b = Style::new().bg(t.raised).fg(t.fg);
                let mut v2 = Vec::new();
                match v.source {
                    Source::Work => v2.extend([
                        (s!(" Hazırla (h) ", " Stage (h) ").to_string(), b, Act::HunkStage(h)),
                        (
                            s!(" Geri al (g) ", " Revert (g) ").into(),
                            b.fg(t.red),
                            Act::HunkRevert(h),
                        ),
                    ]),
                    Source::Staged => v2.push((
                        s!(" Hazırlıktan çıkar (h) ", " Unstage (h) ").into(),
                        b,
                        Act::HunkStage(h),
                    )),
                    Source::Change => v2.push((
                        s!(" Geri al (g) ", " Revert (g) ").into(),
                        b.fg(t.red),
                        Act::HunkRevert(h),
                    )),
                    _ => {}
                }
                buttons.push((Rect { width: r.width - 1, ..row }, v2));
            }
        }
        editor_view::scrollbar(
            c,
            Rect { x: r.right() - 1, width: 1, ..r },
            total,
            scroll,
            r.height as usize,
            &t,
        );
        if let Some((bar, info, i, path)) = head {
            self.commit_bar(c, bar, &info, i, path);
        }
        self.hits.push((r, Hit::View(k)));
        for (r, b) in buttons {
            self.buttons(c, r, b);
        }
        self.hits.push((Rect { x: r.right() - 1, width: 1, ..r }, Hit::Scrollbar(k)));
    }

    /// Commit'teki dosyanın üst satırı: geri dönüş, ad, önceki ve sonraki dosya.
    fn commit_bar(
        &mut self,
        c: &mut Cells,
        r: Rect,
        info: &crate::git::Commit,
        i: usize,
        path: Option<PathBuf>,
    ) {
        let t = self.theme;
        fill(c, r, Style::new().bg(t.panel));
        let b = Style::new().bg(t.raised).fg(t.fg);
        let back = s!(" ‹ Commit ", " ‹ Commit ");
        let bw = put(c, r.x, r.y, r.width, back, b.fg(t.accent));
        self.hits.push((Rect { width: bw, ..r }, Hit::Act(Act::CommitFile(None))));
        let r = Rect { x: r.x + bw, width: r.width - bw, ..r };
        let mut v = Vec::new();
        if i > 0 {
            v.push((" ‹ ".into(), b, Act::CommitFile(Some(i - 1))));
        }
        if i + 1 < info.files.len() {
            v.push((" › ".into(), b, Act::CommitFile(Some(i + 1))));
        }
        if let Some(p) = path.filter(|p| p.is_file()) {
            v.push((s!(" Dosyayı aç ", " Open file ").into(), b, Act::Open(p, None)));
        }
        let w = self.buttons(c, r, v);
        let f = &info.files[i];
        let mut x = r.x + 1;
        let end = r.x + w;
        let text = [
            (format!("{}/{} ", i + 1, info.files.len()), t.dim),
            (format!("{} ", f.path), t.fg),
            (f.count.map_or(String::new(), |c| format!("+{} ", c.0)), t.green),
            (f.count.map_or(String::new(), |c| format!("−{}", c.1)), t.red),
        ];
        for (s, fg) in text {
            x += put(c, x, r.y, end.saturating_sub(x), &s, Style::new().bg(t.panel).fg(fg));
        }
    }

    /// Solda kullananlar, ortada seçili dosya, sağda kullandıkları.
    fn draw_graph(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let dim = Style::new().fg(t.dim);
        if !self.graph_ready {
            let at = Rect { x: r.x + 2, y: r.y + 1, width: r.width.saturating_sub(2), height: 1 };
            put(c, at.x, at.y, at.width, &self.graph_note(), dim);
            if !self.graph_started() && r.height > 3 {
                let s = s!(" Grafı kur ", " Build the graph ");
                let b = Rect { y: at.y + 2, width: (s.width() as u16).min(at.width), ..at };
                put(c, b.x, b.y, b.width, s, Style::new().bg(t.raised).fg(t.accent));
                self.hits.push((b, Hit::Act(Act::BuildGraph)));
            }
            return;
        }
        let Some(f) = self.graph_file() else {
            put(
                c,
                r.x + 2,
                r.y + 1,
                r.width - 2,
                s!("Projeden bir dosya aç", "Open a file from the project"),
                dim,
            );
            return;
        };
        let (ins, outs) = self.graph.neighbors(&f);
        let syms: Vec<String> = self
            .graph
            .facts
            .get(&f)
            .map(|x| x.symbols.iter().map(|s| s.name.to_string()).collect())
            .unwrap_or_default();
        self.graph_sel = self.graph_sel.min((ins.len() + outs.len()).saturating_sub(1));
        let sel = self.graph_sel;
        let b = Style::new().bg(t.raised).fg(t.fg);
        let mut bar = vec![
            (
                s!(" AI bağlamını kopyala ", " Copy AI context ").to_string(),
                b,
                Act::ContextOf(f.clone(), false),
            ),
            (
                s!(" Terminale yapıştır ", " Paste into terminal ").into(),
                b,
                Act::ContextOf(f.clone(), true),
            ),
        ];
        if !self.graph_history.is_empty() {
            bar.insert(0, (s!(" ‹ Geri ", " ‹ Back ").into(), b, Act::GraphBack));
        }
        self.buttons(c, Rect { height: 1, width: r.width - 1, ..r }, bar);
        let body = Rect { y: r.y + 2, height: r.height.saturating_sub(2), ..r };
        let node = |a: &mut App,
                    c: &mut Cells,
                    r: Rect,
                    n: &graph::Neighbor,
                    on: bool,
                    right_align: bool| {
            let bg = if on { t.raised } else { t.bg };
            fill(c, r, Style::new().bg(bg));
            let name = n.file.as_str();
            // Uzun yolda dosya adı görünür kalır.
            let name = if name.width() as u16 > r.width {
                name.rsplit('/').next().unwrap_or(name)
            } else {
                name
            };
            let st = Style::new()
                .bg(bg)
                .fg(if n.guess { t.sub } else { t.fg })
                .add_modifier(if on { Modifier::BOLD } else { Modifier::empty() });
            let ds = Style::new().bg(bg).fg(t.dim);
            for (i, (s, st)) in [(name, st), (n.why.as_str(), ds)].into_iter().enumerate() {
                if i as u16 >= r.height {
                    break;
                }
                let w = (s.width() as u16).min(r.width);
                let x = if right_align { r.right() - w } else { r.x };
                put(c, x, r.y + i as u16, w, s, st);
            }
            a.hits.push((r, Hit::Act(Act::GraphCenter(n.file.clone()))));
        };
        if r.width < 80 {
            // Dar ekranda aynı bilgi alt alta dizilir.
            let mut y = 0usize;
            let scroll = self.graph_scroll;
            let mut line = |h: usize| {
                let at = y;
                y += h;
                (at >= scroll && at + h <= scroll + body.height as usize).then(|| Rect {
                    x: body.x + 2,
                    y: body.y + (at - scroll) as u16,
                    width: body.width.saturating_sub(4),
                    height: h as u16,
                })
            };
            let head = |c: &mut Cells, r: Option<Rect>, s: String, col| {
                if let Some(r) = r {
                    put(
                        c,
                        r.x,
                        r.y,
                        r.width,
                        &s,
                        Style::new().fg(col).add_modifier(Modifier::BOLD),
                    );
                }
            };
            head(c, line(1), format!("● {f}"), t.mauve);
            for (title, list, off) in [
                (s!("Bunu kullananlar", "Used by"), &ins, 0),
                (s!("Bunun kullandıkları", "Uses"), &outs, ins.len()),
            ] {
                line(1);
                head(c, line(1), format!("{title} ({})", list.len()), t.accent);
                for (i, n) in list.iter().enumerate() {
                    if let Some(r) = line(2) {
                        node(self, c, r, n, off + i == sel, false);
                    }
                }
            }
            self.graph_scroll = scroll.min(y.saturating_sub(body.height as usize));
            return;
        }
        let mid = (r.width / 3).clamp(22, 40);
        let side = (r.width - mid - 8) / 2;
        let cx = r.x + side + 4;
        let fit = (body.height as usize / 3).max(1);
        // Seçili komşu görünür kalır.
        let (li, ri) = if sel < ins.len() { (sel, 0) } else { (0, sel - ins.len()) };
        let page = |i: usize, n: usize| {
            (i + 1).saturating_sub(fit).max(self.graph_scroll / 3).min(n.saturating_sub(fit))
        };
        let (ls, rs) = (page(li, ins.len()), page(ri, outs.len()));
        self.graph_scroll =
            self.graph_scroll.min(ins.len().max(outs.len()).saturating_sub(fit) * 3);
        put(
            c,
            r.x + 1,
            r.y + 1,
            side,
            &f!("Bunu kullananlar ({})", "Used by ({})", ins.len()),
            Style::new().fg(t.accent),
        );
        put(
            c,
            cx + mid + 4,
            r.y + 1,
            side,
            &f!("Bunun kullandıkları ({})", "Uses ({})", outs.len()),
            Style::new().fg(t.accent),
        );
        let h = (syms.len() as u16 + 4).min(body.height).max(3);
        let cy = body.y + (body.height - h) / 2;
        let center = Rect { x: cx, y: cy, width: mid, height: h };
        let my = cy + 1;
        frame_box(c, center, "", &t);
        let name = f.rsplit('/').next().unwrap_or(&f);
        put(
            c,
            cx + 2,
            my,
            mid - 4,
            name,
            Style::new().fg(t.mauve).bg(t.panel).add_modifier(Modifier::BOLD),
        );
        for (i, s) in syms.iter().take(h.saturating_sub(4) as usize).enumerate() {
            put(c, cx + 2, my + 2 + i as u16, mid - 4, s, Style::new().fg(t.sub).bg(t.panel));
        }
        self.hits.push((center, Hit::Act(Act::Open(PathBuf::from(&f), None))));
        for (list, start, left) in [(&ins, ls, true), (&outs, rs, false)] {
            let trunk = if left { cx - 2 } else { cx + mid + 1 };
            let mut ys = Vec::new();
            for (row, (i, n)) in list.iter().enumerate().skip(start).take(fit).enumerate() {
                let y = body.y + row as u16 * 3;
                let nr = Rect {
                    x: if left { r.x + 1 } else { cx + mid + 4 },
                    y,
                    width: side - 1,
                    height: 2.min(body.bottom() - y),
                };
                node(self, c, nr, n, if left { i } else { ins.len() + i } == sel, left);
                let dash = if n.guess { "┄" } else { "─" };
                let (a, z) = if left { (nr.right(), trunk) } else { (trunk + 1, nr.x) };
                for x in a..z {
                    c.set_string(x, y, dash, Style::new().fg(t.faint));
                }
                ys.push(y);
            }
            // Dikey gövde, komşuları ortadaki kutuya bağlar.
            let (Some(&a), Some(&z)) = (ys.first(), ys.last()) else { continue };
            for y in a.min(my)..=z.max(my) {
                let (up, down) = (y > a.min(my), y < z.max(my));
                let branch = ys.contains(&y);
                let to_center = y == my;
                let (l, rt) = if left { (branch, to_center) } else { (to_center, branch) };
                let s = match (up, down, l, rt) {
                    (true, true, true, true) => "┼",
                    (true, true, true, false) => "┤",
                    (true, true, false, true) => "├",
                    (true, true, false, false) => "│",
                    (false, true, true, true) => "┬",
                    (false, true, true, false) => "╮",
                    (false, true, false, true) => "╭",
                    (true, false, true, true) => "┴",
                    (true, false, true, false) => "╯",
                    (true, false, false, true) => "╰",
                    _ => "─",
                };
                c.set_string(trunk, y, s, Style::new().fg(t.faint));
            }
            let x = if left { trunk + 1 } else { trunk - 1 };
            c.set_string(x, my, "─", Style::new().fg(t.faint));
        }
    }

    // ---- kenar paneli ----

    /// Kenar panelini çizer.
    fn draw_sidebar(&mut self, c: &mut Cells, r: Rect, l: &layout::Layout) -> Cursor {
        let t = self.theme;
        fill(c, r, Style::new().bg(t.panel).fg(t.fg));
        let mut y = r.y;
        let bar = Rect { height: 1, ..r };
        // Dikeyde başlık satırı sürüklenince panelin boyu değişir.
        if l.vertical() && l.split_y.is_some() {
            self.hits.push((bar, Hit::SplitY));
        }
        {
            fill(c, Rect { height: 1, ..r }, Style::new().bg(t.deep));
            // Sığmayan adlar `⋯` altında toplanır; açık panelin adı her zaman görünür.
            let mut tabs = vec![
                Panel::Files,
                Panel::Outline,
                Panel::Search,
                Panel::Git,
                Panel::Graph,
                Panel::Changes,
            ];
            if !tabs.contains(&self.panel) {
                tabs.push(self.panel);
            }
            let size = |v: &[Panel], gap: usize| {
                v.iter().map(|p| super::panels::name(*p).width() + gap).sum::<usize>()
            };
            let room = r.width as usize - if l.vertical() { 4 } else { 0 };
            let mut lost = Vec::new();
            // `⋯` kendisi ve önündeki boşlukla birlikte sığmalı.
            while size(&tabs, 1) + 2 * lost.len().min(1) > room + 1 && tabs.len() > 1 {
                let i = tabs.iter().rposition(|p| *p != self.panel).unwrap_or(0);
                lost.insert(0, tabs.remove(i));
            }
            let gap = u16::from(lost.is_empty() && room >= size(&tabs, 2));
            let mut x = r.x + u16::from(gap == 0 && size(&tabs, 1) + lost.len().min(1) < room);
            for p in tabs {
                let on = self.panel == p;
                let st = if on {
                    Style::new().bg(t.panel).fg(t.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().bg(t.deep).fg(t.dim)
                };
                let s = super::panels::name(p);
                let s = if gap > 0 { format!(" {s} ") } else { s.to_string() };
                let w = put(c, x, y, r.right().saturating_sub(x), &s, st);
                self.hits.push((Rect { x, y, width: w, height: 1 }, Hit::Act(Act::Panel(p))));
                x += w + 1 - gap;
            }
            if !lost.is_empty() && x < r.right() {
                put(c, x, y, 1, "⋯", Style::new().bg(t.deep).fg(t.accent));
                let b = Rect { x: x.saturating_sub(1), y, width: 3, height: 1 }.intersection(r);
                self.hits.push((b, Hit::Act(Act::MorePanels(lost, x))));
            }
        }
        if l.vertical() {
            let b = Rect { x: r.right() - 4, width: 3, ..bar };
            put(c, b.x, b.y, 3, " × ", Style::new().fg(t.dim).bg(t.deep));
            self.hits.push((b, Hit::Act(Act::Cmd(Command::Sidebar))));
        }
        y += 1;
        let mut cur = None;
        let on = self.focus == Focus::Sidebar;
        match self.panel {
            Panel::Files if !self.empty => {
                self.draw_tree_bar(c, Rect { y, height: 1, ..r });
                y += 1;
                y += self.draw_spaces(c, Rect { y, height: r.bottom() - y, ..r });
                if let Some(q) = self.filer.filter.clone().filter(|_| y + 2 < r.bottom()) {
                    let line = Rect { y, height: 1, ..r };
                    fill(c, line, Style::new().bg(t.raised));
                    let st = Style::new().bg(t.raised);
                    let b = vec![(" × ".into(), st.fg(t.dim), Act::FilterClose)];
                    let w = self.buttons(c, Rect { width: r.width - 1, ..line }, b);
                    let (text, col) = match q.as_str() {
                        "" => (s!("Dosya adı yaz", "Type a file name").to_string(), t.faint),
                        q => (format!("{q}▏"), t.fg),
                    };
                    put(c, r.x + 1, y, 2, "⌕", st.fg(t.accent));
                    put(c, r.x + 3, y, w.saturating_sub(4), &text, st.fg(col));
                    y += 1;
                }
            }
            Panel::Search if r.height > 6 => {
                let row = Rect { x: r.x + 1, y, width: r.width - 2, height: 1 };
                let tog = |b: bool| {
                    if b {
                        Style::new().bg(t.accent).fg(t.deep)
                    } else {
                        Style::new().bg(t.raised).fg(t.dim)
                    }
                };
                let w = self.buttons(
                    c,
                    row,
                    vec![
                        (" Aa ".into(), tog(self.search.q.case), Act::ToggleCase),
                        (" .* ".into(), tog(self.search.q.regex), Act::ToggleRegex),
                    ],
                );
                let a = Rect { width: w, ..row };
                cur = input(
                    c,
                    a,
                    &self.search.query,
                    s!("Projede ara", "Search project"),
                    on && self.search_focus && self.search.field == 0,
                    &t,
                );
                self.hits.push((a, Hit::PanelField(0, a)));
                let row = Rect { y: y + 1, ..row };
                let w = self.buttons(
                    c,
                    row,
                    vec![(
                        s!(" Değiştir ", " Replace ").into(),
                        Style::new().bg(t.raised).fg(t.sub),
                        Act::AskProjectReplace,
                    )],
                );
                let a = Rect { width: w, ..row };
                cur = cur.or(input(
                    c,
                    a,
                    &self.search.replace,
                    s!("Yeni metin", "New text"),
                    on && self.search_focus && self.search.field == 1,
                    &t,
                ));
                self.hits.push((a, Hit::PanelField(1, a)));
                y += 2;
            }
            Panel::Git if self.git.is_some() && r.height > 8 => {
                // Commit mesajı kutusu.
                let h = 3;
                let a = Rect { x: r.x + 1, y, width: r.width - 2, height: h };
                fill(c, a, Style::new().bg(t.deep).fg(t.fg));
                let b = &self.commit;
                let (cl, cc) = b.line_col(b.primary().head);
                let top = (cl + 1).saturating_sub(h as usize);
                if b.rope().len_chars() == 0 {
                    put(
                        c,
                        a.x,
                        a.y,
                        a.width,
                        s!("Commit mesajı (Enter gönderir)", "Commit message (Enter commits)"),
                        Style::new().fg(t.faint),
                    );
                }
                for i in 0..h as usize {
                    if top + i < b.len_lines() {
                        let s = b.line(top + i);
                        let v = if top + i == cl {
                            crate::text::words::visual_col(&s, cc, 4)
                        } else {
                            0
                        };
                        let off = (v + 1).saturating_sub(a.width as usize);
                        let s: String = s.chars().skip(off).collect();
                        c.set_stringn(a.x, a.y + i as u16, s, a.width as usize, Style::new());
                        if top + i == cl && on && self.commit_focus {
                            cur = Some((a.x + (v - off) as u16, a.y + i as u16));
                        }
                    }
                }
                self.hits.push((a, Hit::PanelField(0, a)));
                y += h;
            }
            _ => {}
        }
        if self.panel == Panel::Outline {
            self.update_outline();
            self.follow_outline(on);
        }
        let list = Rect { y, height: r.bottom() - y, ..r };
        self.draw_list(
            c,
            list,
            on && !self.search_focus && !self.commit_focus && self.space_sel.is_none(),
        );
        cur
    }

    /// Editörde gezinirken özetin seçili satırı imleci izler.
    fn follow_outline(&mut self, on: bool) {
        let Some(d) = self.current().and_then(|id| self.doc(id)).filter(|_| !on) else { return };
        let line = d.d.buffer.line_col(d.d.buffer.primary().head).0;
        let here = crate::outline::at(&d.outline, line);
        let row = self.outline_shown().iter().rposition(|(i, _)| Some(*i) == here);
        let l = self.lists.entry(Panel::Outline).or_default();
        if let Some(r) = row.filter(|r| r + 1 != l.sel) {
            (l.sel, l.follow) = (r + 1, true);
        }
    }

    /// Proje panelinin üst çubuğu: solda oturum, sağda dosya işleri.
    fn draw_tree_bar(&mut self, c: &mut Cells, r: Rect) {
        let t = self.theme;
        let base = Style::new().bg(t.panel).fg(t.sub);
        fill(c, r, base);
        let sel = self.space_sel.filter(|s| self.focus == Focus::Sidebar && s.0 == 0).map(|s| s.1);
        let mut bar = self.tree_bar();
        let session = bar.remove(0);
        // Simgenin iki yanında birer hücre vardır; düğmeler birbirine bitişiktir.
        let mut x = r.right();
        for (i, (s, _, act)) in bar.into_iter().enumerate().rev() {
            let s = format!(" {s} ");
            let w = s.width() as u16;
            if x < r.x + w + 5 {
                break;
            }
            x -= w;
            let st = if sel == Some(i + 1) { base.bg(t.accent).fg(t.deep) } else { base };
            put(c, x, r.y, w, &s, st);
            self.hits.push((Rect { x, width: w, ..r }, Hit::Act(act)));
        }
        let room = x.saturating_sub(r.x + 2);
        let col = if self.session.is_some() { t.teal } else { t.green };
        let st = if sel == Some(0) { base.bg(t.accent).fg(t.deep) } else { base.fg(col) };
        let w = put(c, r.x + 1, r.y, room, &session.0, st);
        self.hits.push((Rect { x: r.x + 1, width: w, ..r }, Hit::Act(session.2)));
    }

    /// Farenin ya da klavyenin üstünde durduğu proje çubuğu düğmesinin açıklaması.
    fn tree_bar_tip(&self) -> Option<&'static str> {
        if !self.side() || self.panel != Panel::Files || self.empty || self.overlay.is_some() {
            return None;
        }
        let bar = self.tree_bar();
        if let Some((0, i)) = self.space_sel.filter(|_| self.focus == Focus::Sidebar) {
            return bar.get(i).map(|b| b.1);
        }
        let (x, y) = self.mouse?;
        let Some((r, Hit::Act(a))) = self.hit(x, y) else { return None };
        // Aynı işi yapan başka düğmeler olabilir; çubuk panel başlığının hemen altındadır.
        let top = self.layout.as_ref()?.sidebar?.y + 1;
        bar.iter().find(|b| r.y == top && b.2 == a).map(|b| b.1)
    }

    /// Açık çalışma alanları: önde olan kalın yazılır, diğerlerine tıklayınca geçilir.
    fn draw_spaces(&mut self, c: &mut Cells, r: Rect) -> u16 {
        let t = self.theme;
        let v = self.spaces.clone();
        let n = (v.len() as u16).min(r.height / 3).max(1);
        let sel = self.space_sel.filter(|_| self.focus == Focus::Sidebar);
        // Klavyeyle seçilen satır görünür kalır.
        let first = sel.map_or(0, |s| s.0.saturating_sub(n as usize));
        for (i, (id, name, _)) in v.iter().skip(first).take(n as usize).enumerate() {
            let on = *id == self.space;
            let col = sel.filter(|s| s.0 == first + i + 1).map(|s| s.1);
            let line = Rect { y: r.y + i as u16, height: 1, ..r };
            let bg = if on { t.raised } else { t.panel };
            fill(c, line, Style::new().bg(bg));
            self.hits
                .push((line, Hit::Act(if on { Act::FoldTree } else { Act::SwitchSpace(*id) })));
            let b = Style::new().bg(bg).fg(t.dim);
            let mut right = vec![(" × ".to_string(), b, Act::CloseSpace(*id))];
            if on {
                right.insert(0, (" + ".into(), b.fg(t.green), Act::Cmd(Command::AddWorkspace)));
            }
            let picked = Style::new().bg(t.accent).fg(t.deep);
            if let Some(b) = col.and_then(|c| right.get_mut(c.checked_sub(1)?)) {
                b.1 = picked;
            }
            let w = self.buttons(c, Rect { width: r.width - 1, ..line }, right);
            let st = Style::new()
                .bg(bg)
                .fg(if on { t.accent } else { t.sub })
                .add_modifier(if on { Modifier::BOLD } else { Modifier::empty() });
            let st = if col == Some(0) { picked } else { st };
            put(
                c,
                r.x + 1,
                line.y,
                w.saturating_sub(1),
                &format!("{} {name}", if on && !self.folded { "▾" } else { "▸" }),
                st,
            );
        }
        n
    }

    /// Panelin listesini çizer.
    fn draw_list(&mut self, c: &mut Cells, r: Rect, on: bool) {
        let t = self.theme;
        let rows: Vec<RowItem> = self.rows(self.panel);
        let h = r.height as usize;
        let l = self.lists.entry(self.panel).or_default();
        l.height = h;
        l.sel = l.sel.min(rows.len().saturating_sub(1));
        // Klavyenin seçimi her zaman seçilebilen bir satırdadır.
        let can = |r: &RowItem| r.act.is_some() || !r.right.is_empty();
        if on && rows.get(l.sel).is_some_and(|r| !can(r)) {
            let below = rows[l.sel..].iter().position(can).map(|i| i + l.sel);
            l.sel = below.or_else(|| rows.iter().rposition(can)).unwrap_or(l.sel);
        }
        if std::mem::take(&mut l.follow) {
            if l.sel < l.scroll {
                l.scroll = l.sel;
            } else if l.sel >= l.scroll + h {
                l.scroll = l.sel + 1 - h;
            }
        }
        l.scroll = l.scroll.min(rows.len().saturating_sub(h));
        let (sel, scroll, total) = (l.sel, l.scroll, rows.len());
        let button = l.button.filter(|_| on);
        self.hits.push((r, Hit::List));
        for (i, row) in rows.into_iter().enumerate().skip(scroll).take(h) {
            let y = r.y + (i - scroll) as u16;
            let line = Rect { y, height: 1, ..r };
            // Yalnızca düğmesi olan satır da seçilebilir.
            let bg = match row.bg {
                Some(b) if on && i == sel => mix(t.accent, b, 25),
                Some(b) => b,
                None if on && i == sel && can(&row) => t.raised,
                None => t.panel,
            };
            fill(c, line, Style::new().bg(bg));
            if row.act.is_some() || row.path.is_some() {
                self.hits.push((line, Hit::ListRow(i)));
            }
            let inner = Rect { x: r.x + 1, width: r.width.saturating_sub(2), ..line };
            let mut n = 0;
            let right: Vec<_> = row
                .right
                .into_iter()
                .map(|(s, st, a)| {
                    let picked = i == sel && a != Act::None && button == Some(n);
                    n += usize::from(a != Act::None);
                    let st = if st.bg.is_none() { st.bg(bg) } else { st };
                    (s, if picked { st.bg(t.accent).fg(t.deep) } else { st }, a)
                })
                .collect();
            let w = if right.is_empty() { inner.width } else { self.buttons(c, inner, right) };
            let mut x = inner.x;
            for (s, st) in row.left {
                let left = (inner.x + w).saturating_sub(x);
                if left == 0 {
                    break;
                }
                x += put(c, x, y, left, &s, st.bg(st.bg.unwrap_or(bg)));
            }
        }
        editor_view::scrollbar(c, Rect { x: r.right() - 1, width: 1, ..r }, total, scroll, h, &t);
    }

    // ---- terminal ----

    /// Terminal panelini ve sekmelerini çizer.
    fn draw_terminal(&mut self, c: &mut Cells, r: Rect) -> Cursor {
        let t = self.theme;
        let bar = Rect { height: 1, ..r };
        fill(c, bar, Style::new().bg(t.deep));
        self.hits.push((bar, Hit::SplitY));
        let mut x = r.x;
        for i in 0..self.terms.len() {
            let on = i == self.term;
            let term = &self.terms[i];
            let title: String =
                term.fixed.as_ref().unwrap_or(&term.title).chars().take(22).collect();
            let st = if on {
                Style::new()
                    .bg(t.raised)
                    .fg(if self.focus == Focus::Terminal { t.accent } else { t.sub })
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().bg(t.deep).fg(t.dim)
            };
            let w = put(
                c,
                x,
                r.y,
                r.right().saturating_sub(x + 6),
                &format!(" {} {title} ", i + 1),
                st,
            );
            if w == 0 {
                break;
            }
            self.hits.push((Rect { x, width: w, ..bar }, Hit::Act(Act::TermTab(i))));
            x += w;
        }
        let b = Style::new().bg(t.deep).fg(t.dim);
        self.buttons(
            c,
            bar,
            vec![
                (" + ".into(), b, Act::Cmd(Command::NewTerminal)),
                (" × ".into(), b, Act::TermClose(self.term)),
            ],
        );
        let body = Rect { y: r.y + 1, height: r.height - 1, ..r };
        self.term_area = body;
        for term in &mut self.terms {
            term.resize(body.height, body.width);
        }
        self.hits.push((body, Hit::Terminal));
        let bg = t.deep;
        fill(c, body, Style::new().bg(bg).fg(t.fg));
        let term = self.terms.get(self.term)?;
        draw_screen(c, body, term, &t, bg)
    }

    // ---- açılır kutular ----

    /// Tamamlama listesini imlecin yanında çizer.
    fn draw_completion(&mut self, c: &mut Cells, area: Rect, cur: Cursor) {
        let (Some((x, y)), Some(k)) = (cur, self.completion.as_mut()) else { return };
        let t = self.theme;
        let n = k.shown.len().min(9);
        if k.sel < k.scroll {
            k.scroll = k.sel;
        } else if k.sel >= k.scroll + n {
            k.scroll = k.sel + 1 - n;
        }
        let rows: Vec<(String, String, &str)> = k
            .shown
            .iter()
            .skip(k.scroll)
            .take(n)
            .map(|i| &k.items[*i])
            .map(|i| (i.label.clone(), i.detail.clone(), lsp::kind_name(i.kind)))
            .collect();
        let w = rows
            .iter()
            .map(|r| r.0.width() + r.1.width().min(36) + r.2.width() + 5)
            .max()
            .unwrap_or(10)
            .clamp(16, area.width as usize - 2) as u16;
        let h = n as u16;
        let below = y + 1 + h < area.bottom();
        let r = Rect {
            x: x.min(area.right() - w),
            y: if below { y + 1 } else { y.saturating_sub(h) },
            width: w,
            height: h,
        }
        .intersection(area);
        let (sel, scroll) = (k.sel, k.scroll);
        for (i, (l, d, kind)) in rows.into_iter().enumerate().take(r.height as usize) {
            let line = Rect { y: r.y + i as u16, height: 1, ..r };
            let bg = if scroll + i == sel { t.select } else { t.raised };
            fill(c, line, Style::new().bg(bg));
            let kw = kind.width() as u16;
            put(
                c,
                line.right().saturating_sub(kw + 1),
                line.y,
                kw,
                kind,
                Style::new().bg(bg).fg(t.teal),
            );
            let a = put(
                c,
                line.x + 1,
                line.y,
                w.saturating_sub(kw + 3),
                &l,
                Style::new().bg(bg).fg(t.fg),
            );
            put(
                c,
                line.x + a + 2,
                line.y,
                w.saturating_sub(kw + a + 4),
                &d,
                Style::new().bg(bg).fg(t.dim),
            );
            self.hits.push((line, Hit::Act(Act::Complete(scroll + i))));
        }
    }

    /// Açıklama kutusunu imlecin yanında çizer.
    fn draw_hover(&mut self, c: &mut Cells, area: Rect, cur: Cursor) {
        let (Some((x, y)), Some(h)) = (cur, &self.hover) else { return };
        let t = self.theme;
        let w = (area.width - 4).min(76);
        let lines: Vec<String> = h
            .iter()
            .flat_map(|l| markdown::wrap(&l.replace('\t', "  "), w as usize - 4))
            .take(14)
            .collect();
        let w = (lines.iter().map(|l| l.width()).max().unwrap_or(0) as u16 + 4).min(w);
        let hh = (lines.len() as u16 + 2).min(area.height);
        let below = y + 1 + hh < area.bottom();
        let r = Rect {
            x: x.min(area.right() - w),
            y: if below { y + 1 } else { y.saturating_sub(hh) },
            width: w,
            height: hh,
        }
        .intersection(area);
        frame_box(c, r, "", &t);
        for (i, l) in lines.iter().enumerate().take(r.height.saturating_sub(2) as usize) {
            put(c, r.x + 2, r.y + 1 + i as u16, r.width - 4, l, Style::new().bg(t.panel).fg(t.fg));
        }
        self.hits.push((r, Hit::Overlay));
    }

    /// Açık kutuyu çizer.
    fn draw_overlay(&mut self, c: &mut Cells, area: Rect) -> Cursor {
        let t = self.theme;
        let mut o = self.overlay.take()?;
        let mut cur = None;
        match &mut o {
            Overlay::Pick(p) => {
                let menu = p.at;
                let r = match menu {
                    Some((x, y)) => {
                        let w = p
                            .shown
                            .iter()
                            .map(|(i, _)| i.label.width() + i.detail.width() + 6)
                            .max()
                            .unwrap_or(12)
                            .min(area.width as usize) as u16;
                        let h = (p.shown.len() as u16 + 2).min(area.height);
                        Rect {
                            x: x.min(area.right() - w),
                            y: y.min(area.bottom() - h),
                            width: w,
                            height: h,
                        }
                    }
                    None => {
                        let w = (area.width - 2).min(90);
                        let h = (area.height - 2).min(22);
                        Rect {
                            x: area.x + (area.width - w) / 2,
                            y: area.y + 1,
                            width: w,
                            height: h,
                        }
                    }
                };
                let commands = p.kind == Kind::Files && p.query.text().starts_with('>');
                frame_box(c, r, if commands { s!("Komutlar", "Commands") } else { &p.title }, &t);
                self.hits.push((r, Hit::Overlay));
                let mut list =
                    Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 };
                if menu.is_none() {
                    let f = Rect { x: r.x + 2, y: r.y + 1, width: r.width - 4, height: 1 };
                    let hint = match p.kind {
                        Kind::Files => {
                            s!("Dosya adı · > komut · : satır", "File name · > command · : line")
                        }
                        Kind::Branches => s!("Dal adı", "Branch name"),
                        Kind::Run => s!("Süz ya da komut yaz", "Filter or type a command"),
                        Kind::Sessions => s!(
                            "Süz · F2 ad değiştirir · Delete siler",
                            "Filter · F2 renames · Delete removes"
                        ),
                        Kind::Manage => s!("Süz · Delete siler", "Filter · Delete removes"),
                        Kind::Hosts => s!(
                            "Süz ya da yaz: kullanıcı@sunucu · F2 yolu değiştirir · Delete siler",
                            "Filter or type user@server · F2 changes how · Delete removes"
                        ),
                        Kind::Far => {
                            s!("Süz ya da yol yaz: ~/proje", "Filter or type a path: ~/project")
                        }
                        Kind::Folders => s!(
                            "Süz ya da yol yaz: ~/Projeler/…",
                            "Filter or type a path: ~/projects/…"
                        ),
                        Kind::List | Kind::Themes(_) => s!("Süz", "Filter"),
                    };
                    cur = input(c, f, &p.query, hint, true, &t);
                    self.hits.push((f, Hit::OverlayField(f)));
                    list.y += 2;
                    list.height = list.height.saturating_sub(2);
                }
                let h = list.height as usize;
                if p.sel < p.scroll {
                    p.scroll = p.sel;
                } else if h > 0 && p.sel >= p.scroll + h {
                    p.scroll = p.sel + 1 - h;
                }
                if p.shown.is_empty() {
                    let q = p.query.text();
                    let s = if q.starts_with(':') {
                        s!("Satır numarası yaz, Enter'a bas", "Type a line number, press Enter")
                    } else {
                        s!("Eşleşme yok", "No matches")
                    };
                    put(
                        c,
                        list.x + 1,
                        list.y,
                        list.width - 1,
                        s,
                        Style::new().bg(t.panel).fg(t.dim),
                    );
                }
                for (i, (it, m)) in p.shown.iter().enumerate().skip(p.scroll).take(h) {
                    let line = Rect { y: list.y + (i - p.scroll) as u16, height: 1, ..list };
                    if it.label == menus::SEPARATOR {
                        fill(c, line, Style::new().bg(t.panel));
                        c.set_string(
                            line.x,
                            line.y,
                            "─".repeat(line.width as usize),
                            Style::new().fg(t.raised).bg(t.panel),
                        );
                        continue;
                    }
                    let bg = if i == p.sel { t.raised } else { t.panel };
                    fill(c, line, Style::new().bg(bg));
                    let dw = (it.detail.width() as u16).min(line.width / 2);
                    put(
                        c,
                        line.right().saturating_sub(dw + 1),
                        line.y,
                        dw,
                        &it.detail,
                        Style::new().bg(bg).fg(t.dim),
                    );
                    let max = line.width.saturating_sub(dw + 3);
                    put(c, line.x + 1, line.y, max, &it.label, Style::new().bg(bg).fg(t.fg));
                    // Eşleşen harfler vurgulanır.
                    let mut x = 0;
                    for (n, ch) in it.label.chars().enumerate() {
                        let w = ch.to_string().width() as u16;
                        if x + w >= max {
                            break;
                        }
                        if m.contains(&(n as u32)) {
                            c[(line.x + 1 + x, line.y)]
                                .set_fg(t.blue)
                                .set_style(Style::new().add_modifier(Modifier::BOLD));
                        }
                        x += w;
                    }
                    self.hits.push((line, Hit::OverlayRow(i)));
                }
                editor_view::scrollbar(
                    c,
                    Rect { x: r.right() - 1, width: 1, ..list },
                    p.shown.len(),
                    p.scroll,
                    h,
                    &t,
                );
            }
            Overlay::Prompt(p) => {
                let w = (area.width - 2).min(70);
                let r =
                    Rect { x: area.x + (area.width - w) / 2, y: area.y + 2, width: w, height: 4 };
                frame_box(c, r, &p.title, &t);
                self.hits.push((r, Hit::Overlay));
                let f = Rect { x: r.x + 2, y: r.y + 1, width: r.width - 4, height: 1 };
                cur = input(c, f, &p.input, "", true, &t);
                self.hits.push((f, Hit::OverlayField(f)));
                put(
                    c,
                    r.x + 2,
                    r.y + 2,
                    r.width - 4,
                    if p.hint.is_empty() {
                        s!("Enter onaylar · Esc vazgeçer", "Enter confirms · Esc cancels")
                    } else {
                        &p.hint
                    },
                    Style::new().bg(t.panel).fg(t.dim),
                );
            }
            Overlay::Note(v) => self.draw_note(c, area, v),
            Overlay::Settings(v) => self.draw_settings(c, area, v),
            Overlay::Confirm(k) => {
                let max = (area.width - 2).min(72);
                let lines: Vec<String> =
                    k.text.lines().flat_map(|l| markdown::wrap(l, max as usize - 4)).collect();
                let bw: usize = k.buttons.iter().map(|b| b.0.width() + 5).sum();
                // Dar ekranda düğmeler alt alta iner.
                let stacked = bw + 4 > max as usize;
                let w = (lines.iter().map(|l| l.width()).max().unwrap_or(0).max(if stacked {
                    0
                } else {
                    bw
                }) as u16
                    + 4)
                .clamp(24, max);
                let bh = if stacked { k.buttons.len() as u16 } else { 1 };
                let h = (lines.len() as u16 + bh + 3).min(area.height);
                let r = Rect {
                    x: area.x + (area.width - w) / 2,
                    y: area.y + (area.height - h) / 3,
                    width: w,
                    height: h,
                };
                frame_box(c, r, "", &t);
                self.hits.push((r, Hit::Overlay));
                for (i, l) in lines.iter().enumerate().take(h.saturating_sub(bh + 2) as usize) {
                    put(
                        c,
                        r.x + 2,
                        r.y + 1 + i as u16,
                        w - 4,
                        l,
                        Style::new().bg(t.panel).fg(t.fg),
                    );
                }
                let (mut x, mut y) = (r.x + 2, r.bottom() - 1 - bh);
                for (i, (s, a)) in k.buttons.iter().enumerate() {
                    let st = if i == k.sel {
                        Style::new().bg(t.accent).fg(t.deep).add_modifier(Modifier::BOLD)
                    } else {
                        Style::new().bg(t.raised).fg(t.fg)
                    };
                    let bw = put(c, x, y, r.right().saturating_sub(x + 1), &format!("  {s}  "), st);
                    self.hits.push((Rect { x, y, width: bw, height: 1 }, Hit::Act(a.clone())));
                    if stacked { y += 1 } else { x += bw + 1 }
                }
            }
        }
        self.overlay = Some(o);
        cur
    }
}

/// Gerçek renk desteklemeyen terminal için bütün hücreleri 256 renge çevirir.
pub fn downgrade(c: &mut Cells) {
    for cell in &mut c.content {
        cell.fg = theme::to_256(cell.fg);
        cell.bg = theme::to_256(cell.bg);
    }
}
