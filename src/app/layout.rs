//! Pencere boyutuna göre yerleşim. Saf hesap: durum tutmaz.

use ratatui::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Wide,
    Compact,
    /// Dikey pencere: paneller editörün altındadır.
    Tall,
    /// 60 sütundan dar pencere; `Tall` gibi dizilir, menü tek düğmeye iner.
    Mobile,
}

pub const MIN: (u16, u16) = (40, 12);
/// Bundan kısa dikey pencerede panel editörün yerini alır.
pub const SHORT: u16 = 30;
/// Alt alta iki bölme için gereken satır.
const TWO_PANES: u16 = 16;

pub struct Input {
    /// Üst satırdaki menünün genişliği.
    pub menu: u16,
    pub sidebar: bool,
    pub sidebar_width: u16,
    pub panes: usize,
    pub active_pane: usize,
    pub terminal: bool,
    pub terminal_height: u16,
    /// Dikeyde ikisi de açıksa odaktaki panel görünür.
    pub terminal_first: bool,
    /// Dikeyde panel düğmelerinin genişliği; alt çubuk kapalıysa yok.
    pub nav: Option<u16>,
    /// Dikeyde panelin sürüklenmiş boyu.
    pub panel_height: Option<u16>,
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

impl Layout {
    pub fn vertical(&self) -> bool {
        matches!(self.mode, Mode::Tall | Mode::Mobile)
    }

    /// Editör alanı alt alta iki bölmeye yeter mi.
    pub fn fits_two(&self) -> bool {
        self.panes.iter().map(|p| p.tabs.height + p.body.height).sum::<u16>() >= TWO_PANES
    }
}

pub fn mode(w: u16, h: u16) -> Mode {
    if w < 60 {
        Mode::Mobile
    } else if (w as u32) * 10 < h as u32 * 18 {
        // Hücre yaklaşık 1:2 oranındadır; sütun satırın 1,8 katından azsa pencere dikeydir.
        Mode::Tall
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
    let menu = if mode == Mode::Mobile { 3 } else { i.menu.min(a.width / 2) };
    l.menu = Some(Rect { width: menu, height: 1, ..a });
    let mut main = a;
    let last = Rect { y: a.bottom() - 1, height: 1, ..a };
    if l.vertical() {
        // Tek alt satır: solda panel düğmeleri, sağda durum.
        let nav = i.nav.map_or(0, |n| if n + 8 > a.width { a.width } else { n });
        l.nav = i.nav.map(|_| Rect { width: nav, ..last });
        l.status = (nav < a.width && (i.nav.is_some() || mode == Mode::Tall)).then_some(Rect {
            x: a.x + nav,
            width: a.width - nav,
            ..last
        });
        main.height -= u16::from(l.nav.is_some() || l.status.is_some());
        if i.sidebar || i.terminal {
            let h = if a.height >= SHORT {
                i.panel_height.unwrap_or(main.height / 2).clamp(5, main.height - 8)
            } else {
                main.height - 1
            };
            let panel = Rect { y: main.bottom() - h, height: h, ..main };
            main.height -= h;
            if a.height >= SHORT {
                l.split_y = Some(Rect { height: 1, ..panel });
            }
            if i.terminal && (i.terminal_first || !i.sidebar) {
                l.terminal = Some(panel);
            } else {
                l.sidebar = Some(panel);
            }
        }
    } else {
        l.status = Some(last);
        main.height -= 1;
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
    }
    let n = i.panes.max(1) as u16;
    let min = match mode {
        Mode::Wide => 0,
        Mode::Compact => 8,
        _ => TWO_PANES,
    };
    if n == 1 || main.height < min {
        push(&mut l, main, i.active_pane.min(i.panes.saturating_sub(1)));
    } else if mode != Mode::Wide {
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

    fn input(nav: Option<u16>, panes: usize, sidebar: bool, terminal: bool) -> Input {
        Input {
            menu: 26,
            sidebar,
            sidebar_width: 30,
            panes,
            active_pane: panes - 1,
            terminal,
            terminal_height: 10,
            terminal_first: false,
            nav,
            panel_height: None,
        }
    }

    fn at(w: u16, h: u16) -> Layout {
        compute(Rect::new(0, 0, w, h), &input(Some(32), 2, true, true))
    }

    #[test]
    fn yatay_boyutlar() {
        let l = at(200, 50);
        assert_eq!((l.mode, l.panes.len()), (Mode::Wide, 2));
        assert_eq!(l.panes[0].body.y, l.panes[1].body.y);
        assert!(l.nav.is_none() && l.status.unwrap().width == 200);
        let l = at(80, 24);
        assert_eq!((l.mode, l.panes.len(), l.sidebar.unwrap().width), (Mode::Compact, 2, 26));
        assert_eq!(l.panes[0].body.x, l.panes[1].body.x);
    }

    #[test]
    fn dikey_boyutlar() {
        let l = at(96, 64);
        assert_eq!((l.mode, l.panes.len(), l.menu.unwrap().width), (Mode::Tall, 2, 26));
        // Bölmeler alt alta, panel onların altında, düğmeler ve durum tek satırda.
        assert!(l.panes[0].body.bottom() == l.panes[1].tabs.y);
        assert!(l.panes[1].body.bottom() == l.sidebar.unwrap().y && l.terminal.is_none());
        let (n, s) = (l.nav.unwrap(), l.status.unwrap());
        assert_eq!((n.y, s.y, n.width + s.width, n.height), (63, 63, 96, 1));
        // Dar pencerede panel açıkken iki bölme sığmaz: etkin olan görünür.
        let l = at(45, 30);
        assert_eq!((l.mode, l.panes.len(), l.panes[0].index), (Mode::Mobile, 1, 1));
        assert_eq!(l.menu.unwrap(), Rect::new(0, 0, 3, 1));
        // Kısa pencerede panel, sekme satırı dışında her yeri kaplar.
        let l = at(40, 12);
        assert_eq!((l.mode, l.panes[0].body.height, l.split_y), (Mode::Mobile, 0, None));
        assert!(!l.too_small && at(39, 12).too_small && at(40, 11).too_small);
        // Alt çubuk kapalı: geniş dikeyde durum satırı kalır, darda satır editöre verilir.
        let l = compute(Rect::new(0, 0, 96, 64), &input(None, 1, false, false));
        assert!(l.nav.is_none() && l.status.unwrap().width == 96);
        let l = compute(Rect::new(0, 0, 45, 40), &input(None, 1, false, false));
        assert!(l.nav.is_none() && l.status.is_none() && l.panes[0].body.bottom() == 40);
    }

    #[test]
    fn alanlar_tasmaz_ve_cakismaz() {
        for (w, h) in (40..=220).step_by(4).flat_map(|w| (12..=80).map(move |h| (w, h))) {
            for bits in 0..32 {
                let on = |b: u32| bits >> b & 1 == 1;
                let mut i = input(on(0).then_some(32), 1 + on(1) as usize, on(2), on(3));
                i.panel_height = on(4).then_some(70);
                let l = compute(Rect::new(0, 0, w, h), &i);
                let mut v: Vec<Rect> = l.panes.iter().flat_map(|p| [p.tabs, p.body]).collect();
                v.extend([l.menu, l.sidebar, l.terminal, l.status, l.nav].into_iter().flatten());
                let area = Rect::new(0, 0, w, h);
                assert_eq!((l.menu.unwrap().x, l.menu.unwrap().y), (0, 0));
                assert!(l.panes.iter().any(|p| p.index == i.active_pane), "{w}x{h}");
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
