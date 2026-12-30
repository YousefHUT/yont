//! Pencere boyutuna göre yerleşim. Saf hesap: durum tutmaz.

use ratatui::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Wide,
    Compact,
    Mobile,
}

pub const MIN: (u16, u16) = (40, 12);

pub struct Input {
    /// Üst satırdaki menünün genişliği.
    pub menu: u16,
    pub sidebar: bool,
    pub sidebar_width: u16,
    pub panes: usize,
    pub active_pane: usize,
    pub terminal: bool,
    pub terminal_height: u16,
    /// Mobilde ikisi de açıksa odaktaki panel görünür.
    pub terminal_first: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pane {
    pub tabs: Rect,
    pub body: Rect,
    /// `App::panes` içindeki sıra.
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub mode: Mode,
    pub too_small: bool,
    pub panes: Vec<Pane>,
    /// Menü, sekmelerle aynı satırı paylaşır; ikinci bir satır açılmaz.
    pub menu: Option<Rect>,
    pub sidebar: Option<Rect>,
    pub terminal: Option<Rect>,
    pub status: Option<Rect>,
    pub nav: Option<Rect>,
    /// Sürüklenebilir ayraçlar.
    pub split_x: Option<Rect>,
    pub split_y: Option<Rect>,
}

pub fn mode(w: u16, h: u16) -> Mode {
    // Hücre yaklaşık 1:2 oranındadır; sütun satırın 1,8 katından azsa pencere dikeydir.
    if w < 60 || (w as u32) * 10 < h as u32 * 18 {
        Mode::Mobile
    } else if w < 100 {
        Mode::Compact
    } else {
        Mode::Wide
    }
}

pub fn compute(a: Rect, i: &Input) -> Layout {
    let mode = mode(a.width, a.height);
    let mut l = Layout {
        mode,
        too_small: a.width < MIN.0 || a.height < MIN.1,
        panes: Vec::new(),
        menu: None,
        sidebar: None,
        terminal: None,
        status: None,
        nav: None,
        split_x: None,
        split_y: None,
    };
    if l.too_small {
        return l;
    }
    if mode == Mode::Mobile {
        let nav_h = if a.height >= 24 { 2 } else { 1 };
        let nav = Rect { y: a.bottom() - nav_h, height: nav_h, ..a };
        let title = Rect { height: 1, ..a };
        let mut body = Rect { y: a.y + 1, height: a.height - 1 - nav_h, ..a };
        l.nav = Some(nav);
        if i.sidebar || i.terminal {
            let panel = if a.height >= 30 {
                let h = body.height / 2;
                let p = Rect { y: body.bottom() - h, height: h, ..body };
                body.height -= h;
                p
            } else {
                let p = body;
                body.height = 0;
                p
            };
            if i.terminal && (i.terminal_first || !i.sidebar) {
                l.terminal = Some(panel);
            } else {
                l.sidebar = Some(panel);
            }
        }
        l.panes.push(Pane { tabs: title, body, index: i.active_pane });
        return l;
    }
    l.status = Some(Rect { y: a.bottom() - 1, height: 1, ..a });
    l.menu = Some(Rect { width: i.menu.min(a.width / 2), height: 1, ..a });
    let mut main = Rect { height: a.height - 1, ..a };
    if i.sidebar {
        let max = if mode == Mode::Compact { 26.min(a.width / 3) } else { a.width / 2 };
        let w = i.sidebar_width.clamp(18, max.max(18));
        let below = Rect { y: main.y + 1, height: main.height - 1, ..main };
        l.sidebar = Some(Rect { width: w, ..below });
        l.split_x = Some(Rect { x: main.x + w, width: 1, ..below });
        main.x += w + 1;
        main.width -= w + 1;
    }
    if i.terminal {
        let h = i.terminal_height.clamp(4, main.height.saturating_sub(5).max(4));
        l.terminal = Some(Rect { y: main.bottom() - h, height: h, ..main });
        l.split_y = Some(Rect { y: main.bottom() - h, height: 1, ..main });
        main.height -= h;
    }
    let n = i.panes.max(1) as u16;
    let stacked = mode == Mode::Compact;
    if n == 1 || (stacked && main.height < 8) {
        push(&mut l, main, i.active_pane.min(i.panes.saturating_sub(1)));
    } else if stacked {
        let top = main.height / 2;
        push(&mut l, Rect { height: top, ..main }, 0);
        push(&mut l, Rect { y: main.y + top, height: main.height - top, ..main }, 1);
    } else {
        let left = main.width / 2;
        push(&mut l, Rect { width: left, ..main }, 0);
        push(&mut l, Rect { x: main.x + left + 1, width: main.width - left - 1, ..main }, 1);
    }
    // İlk bölmenin sekmeleri menünün bittiği yerden başlar.
    if let (Some(m), Some(p)) = (l.menu, l.panes.first_mut()) {
        let x = p.tabs.x.max(m.right());
        p.tabs.width -= x - p.tabs.x;
        p.tabs.x = x;
    }
    l
}

fn push(l: &mut Layout, r: Rect, index: usize) {
    l.panes.push(Pane {
        tabs: Rect { height: 1, ..r },
        body: Rect { y: r.y + 1, height: r.height.saturating_sub(1), ..r },
        index,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(w: u16, h: u16) -> Layout {
        compute(
            Rect::new(0, 0, w, h),
            &Input {
                menu: 26,
                sidebar: true,
                sidebar_width: 30,
                panes: 2,
                active_pane: 1,
                terminal: true,
                terminal_height: 10,
                terminal_first: false,
            },
        )
    }

    #[test]
    fn bes_boyut() {
        let l = at(200, 50);
        assert_eq!((l.mode, l.panes.len()), (Mode::Wide, 2));
        assert_eq!(l.panes[0].body.y, l.panes[1].body.y);
        let l = at(80, 24);
        assert_eq!((l.mode, l.panes.len(), l.sidebar.unwrap().width), (Mode::Compact, 2, 26));
        assert_eq!(l.panes[0].body.x, l.panes[1].body.x);
        let l = at(45, 40);
        assert_eq!((l.mode, l.panes.len(), l.panes[0].index), (Mode::Mobile, 1, 1));
        assert!(
            l.panes[0].body.height > 10
                && l.sidebar.is_some()
                && l.terminal.is_none()
                && l.status.is_none()
        );
        assert_eq!(at(100, 70).mode, Mode::Mobile);
        let l = at(40, 12);
        assert_eq!((l.mode, l.panes[0].body.height), (Mode::Mobile, 0));
        assert!(!l.too_small && at(39, 12).too_small && at(40, 11).too_small);
    }

    #[test]
    fn alanlar_tasmaz_ve_cakismaz() {
        for w in (40..220).step_by(7) {
            for h in 12..80 {
                let l = at(w, h);
                let mut v: Vec<Rect> = l.panes.iter().flat_map(|p| [p.tabs, p.body]).collect();
                v.extend([l.menu, l.sidebar, l.terminal, l.status, l.nav].into_iter().flatten());
                let area = Rect::new(0, 0, w, h);
                for (i, r) in v.iter().enumerate() {
                    assert_eq!(r.intersection(area), *r, "{w}x{h}");
                    for q in &v[i + 1..] {
                        assert!(r.intersection(*q).is_empty(), "{w}x{h} {r:?} {q:?}");
                    }
                }
            }
        }
    }
}
