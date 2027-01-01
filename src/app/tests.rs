//! Uygulamayı sahte terminalde olaylarla süren testler.

use super::*;
use crate::app::shell;
use crate::keymap::Key;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::backend::TestBackend;

/// Bellekteki ekrana çizen uygulama ve geçici projesi.
struct T {
    /// Sınanan uygulama.
    a: App,
    /// Arka plandan gelen mesajlar.
    rx: crate::TestRx,
    /// Geçici proje; test bitince silinir.
    dir: tempfile::TempDir,
    /// Bellekteki ekran.
    term: ratatui::Terminal<TestBackend>,
}

impl T {
    /// Verilen dosyalarla geçici proje açar.
    fn new(files: &[(&str, &str)], w: u16, h: u16) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let p = dir.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        Self::at(dir, w, h)
    }

    /// Var olan klasörü açar.
    fn at(dir: tempfile::TempDir, w: u16, h: u16) -> Self {
        let (tx, rx) = crate::test_channel();
        let root = strip_unc(dir.path().canonicalize().unwrap());
        // Kurulu dil sunucuları testlerde çalıştırılmaz.
        let r = root.clone();
        State::load().update(|s| {
            s.trusted.insert(r, false);
        });
        let mut t = Self {
            a: App::new(Some(root), tx),
            rx,
            dir,
            term: ratatui::Terminal::new(TestBackend::new(w, h)).unwrap(),
        };
        t.a.size = (w, h);
        t.settle();
        t
    }

    /// Projedeki dosyanın tam yolu.
    fn path(&self, p: &str) -> PathBuf {
        self.a.root.join(p)
    }
    /// Dosyanın diskteki içeriği.
    fn read(&self, p: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(p)).unwrap()
    }

    /// Mesaj akışı durulana kadar işler.
    fn settle(&mut self) {
        while let Ok(m) = self.rx.recv_timeout(Duration::from_millis(180)) {
            self.a.handle(m);
        }
        self.a.tick();
        self.draw();
    }
    /// Koşul sağlanana kadar mesajları işler; sürede olmazsa ekranı yazıp düşer.
    fn until(&mut self, what: &str, f: impl Fn(&mut T) -> bool) {
        self.within(8, what, f);
    }
    /// `until` gibi, bekleme süresi saniyeyle verilir.
    fn within(&mut self, secs: u64, what: &str, f: impl Fn(&mut T) -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while !f(self) {
            assert!(Instant::now() < end, "olmadı: {what}\n{}", self.screen());
            if let Ok(m) = self.rx.recv_timeout(Duration::from_millis(50)) {
                self.a.handle(m);
            }
            self.a.tick();
            self.draw();
        }
    }
    /// Ekranı çizer.
    fn draw(&mut self) {
        let a = &mut self.a;
        self.term.draw(|f| a.draw(f)).unwrap();
    }
    /// Ekrandaki yazılar.
    fn screen(&self) -> String {
        let b = self.term.backend().buffer();
        (0..b.area.height)
            .map(|y| {
                let mut s = String::new();
                let mut x = 0;
                while x < b.area.width {
                    let c = b[(x, y)].symbol();
                    s.push_str(c);
                    x += unicode_width::UnicodeWidthStr::width(c).max(1) as u16;
                }
                s.trim_end().to_string() + "\n"
            })
            .collect()
    }
    /// Boşlukla ayrılmış tuşlara basar.
    fn keys(&mut self, ks: &str) -> &mut Self {
        for k in ks.split(' ') {
            let Key(c, m) = Key::parse(k).unwrap_or_else(|| panic!("{k}"));
            self.a.handle(Msg::Input(Event::Key(KeyEvent::new(c, m))));
            self.draw();
        }
        self
    }
    /// Metni harf harf yazar.
    fn text(&mut self, s: &str) -> &mut Self {
        for c in s.chars() {
            let k = if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) };
            self.a.handle(Msg::Input(Event::Key(KeyEvent::new(k, KeyModifiers::NONE))));
        }
        self.draw();
        self
    }
    /// Fare olayı gönderir.
    fn mouse(&mut self, kind: MouseEventKind, x: u16, y: u16, m: KeyModifiers) {
        self.a.handle(Msg::Input(Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: m,
        })));
        self.draw();
    }
    /// Sol tuşla tıklar.
    fn click(&mut self, x: u16, y: u16) {
        self.a.click = None;
        self.mouse(MouseEventKind::Down(MouseButton::Left), x, y, KeyModifiers::NONE);
        self.mouse(MouseEventKind::Up(MouseButton::Left), x, y, KeyModifiers::NONE);
    }
    /// Ekranda görünen yazının başlangıç hücresi.
    fn find(&self, s: &str) -> (u16, u16) {
        for (y, l) in self.screen().lines().enumerate() {
            if let Some(i) = l.find(s) {
                return (unicode_width::UnicodeWidthStr::width(&l[..i]) as u16, y as u16);
            }
        }
        panic!("ekranda yok: {s}\n{}", self.screen());
    }
    /// Ekranda yazan metne tıklar.
    fn click_on(&mut self, s: &str) {
        let (x, y) = self.find(s);
        self.click(x + 1, y);
    }
    /// Bir hücrelik düğmeye tıklar.
    fn click_on_exact(&mut self, s: &str) {
        let (x, y) = self.find(s);
        self.click(x, y);
    }
    /// Açık belgenin metni.
    fn body(&mut self) -> String {
        self.a.current_doc().unwrap().d.buffer.text()
    }
    /// Görünen bildirim.
    fn toast(&self) -> String {
        self.a.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
    }
    /// Projede `git` komutu çalıştırır.
    fn git(&self, a: &[&str]) {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(self.dir.path())
            .args(a)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
}

/// İlk commit'i atılmış geçici depo açar.
fn repo(files: &[(&str, &str)], w: u16, h: u16) -> T {
    let t = T::new(files, w, h);
    for a in [
        &["init", "-q", "-b", "ana"][..],
        &["config", "user.name", "t"],
        &["config", "user.email", "t@t"],
        &["config", "commit.gpgsign", "false"],
        &["config", "core.autocrlf", "false"],
        &["config", "core.hooksPath", "/yok"],
        &["add", "-A"],
        &["commit", "-qm", "ilk"],
    ] {
        t.git(a);
    }
    T::at(t.dir, w, h)
}

/// Fareyle dosya açılır, yazılır, kaydedilir.
#[test]
fn open_type_save_with_mouse() {
    let mut t = T::new(&[("src/main.rs", "fn main() {\n}\n"), ("not.md", "# A\n")], 120, 40);
    t.click_on("src");
    t.click_on("main.rs");
    assert_eq!(t.a.focus, Focus::Editor);
    let (x, y) = t.find("fn main");
    t.click(x + 11, y);
    t.keys("enter").text("selam(");
    assert_eq!(t.body(), "fn main() {\n    selam()\n}\n");
    assert!(t.screen().contains("●"));
    t.keys("ctrl+s");
    assert_eq!(t.read("src/main.rs"), "fn main() {\n    selam()\n}\n");
    t.keys("ctrl+z ctrl+z");
    assert_ne!(t.body(), t.read("src/main.rs"));
}

/// Kelime tuşları ve Tab beklendiği gibi çalışır.
#[test]
fn word_keys_and_tab() {
    let mut t = T::new(&[("a.txt", "bir iki uc dort")], 100, 30);
    t.a.open(&t.path("a.txt"), None);
    t.draw();
    t.keys("ctrl+right ctrl+right ctrl+backspace");
    assert_eq!(t.body(), "bir  uc dort");
    t.keys("ctrl+delete delete");
    assert_eq!(t.body(), "bir dort");
    t.keys("ctrl+a tab");
    assert_eq!(t.body(), "    bir dort");
    t.keys("shift+tab ctrl+h");
    assert_eq!(t.body(), "");
}

/// Seçilen girinti dosya başına hatırlanır.
#[test]
fn remembers_indent_per_file() {
    let mut t = T::new(&[("a.rs", "fn a() {\n    b();\n}\n")], 120, 30);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    t.click_on("Boşluk: 4");
    t.text("Dönüştür: 2 b").keys("enter");
    assert_eq!(t.body(), "fn a() {\n  b();\n}\n");
    assert!(t.screen().contains("Boşluk: 2"));
    t.keys("ctrl+s ctrl+q");
    let p = t.path("a.rs");
    assert_eq!(State::load().indents[&p].width, 2);
}

/// Beş pencere boyutunda çizim çökmez, imleç ve sekmeler korunur.
#[test]
fn draws_in_five_sizes_and_keeps_state() {
    let long: String = (0..200).map(|i| format!("satır {i}\n")).collect();
    let mut t = repo(&[("src/a.rs", &long), ("b.md", "# B\n- [ ] iş\n")], 200, 50);
    t.a.open(&t.path("src/a.rs"), Some((150, 3)));
    let caret = |t: &mut T| t.a.current_doc().unwrap().d.buffer.primary().head;
    let c = caret(&mut t);
    for (w, h) in [(40, 12), (45, 40), (80, 24), (100, 70), (200, 50), (30, 8), (200, 50)] {
        t.term = ratatui::Terminal::new(TestBackend::new(w, h)).unwrap();
        t.a.handle(Msg::Input(Event::Resize(w, h)));
        for p in
            [Panel::Files, Panel::Search, Panel::Git, Panel::Graph, Panel::Changes, Panel::Problems]
        {
            t.a.panel = p;
            t.draw();
        }
        t.a.panel = Panel::Files;
        t.draw();
        assert_eq!((caret(&mut t), t.a.focus), (c, Focus::Editor));
        if w >= 45 {
            assert!(t.screen().contains("satır 150"), "{w}x{h}\n{}", t.screen());
        }
    }
}

/// Ekranın son satırı.
fn last_line(t: &T) -> String {
    t.screen().lines().last().unwrap().to_string()
}

/// Dikey pencerede alttaki Menü düğmesi panelleri açar ve kapatır.
#[test]
fn alt_menu() {
    for (w, h) in [(96, 64), (56, 60), (45, 40), (40, 14)] {
        let mut t = repo(&[("a.rs", "fn a() {}\n"), ("b.rs", "fn b() {}\n")], w, h);
        let row = |t: &mut T, s: &str| {
            let (x, y) = t.find(&format!("  {s}"));
            t.click(x + 3, y);
        };
        // Altta yalnızca Menü vardır; panel adları panelin üstündedir.
        let last = last_line(&t);
        assert!(last.starts_with(" Menü  ") && !last.contains("Proje"), "{w}x{h}\n{}", t.screen());
        assert!(last.contains("Terminal") && last.ends_with(">_"), "{w}x{h}\n{last}");
        assert!(!t.screen().contains(['«', '»', '≡']));
        assert!(t.screen().contains("Graf") && t.screen().contains("Değişim"), "{}", t.screen());
        row(&mut t, "a.rs");
        assert!(!t.a.side() && t.screen().contains("fn a()"), "{w}x{h}\n{}", t.screen());
        // Menü açar, kapatır; panel editörün altındadır.
        t.click(1, h - 1);
        assert_eq!(t.screen().contains("fn a()"), h >= layout::SHORT);
        assert!(t.screen().starts_with(" Dosya  Düzen  Görünüm"), "{w}x{h}\n{}", t.screen());
        t.click(1, h - 1);
        assert!(!t.a.side());
        // Sekme değişince kendiliğinden kapanır; panel içinde gezinmek kapatmaz.
        for k in ["ctrl+t", "alt+,", "ctrl+q"] {
            t.keys("alt+4 down alt+1");
            assert!(t.a.side(), "{k}");
            t.keys(k);
            assert!(!t.a.side() && t.a.focus == Focus::Editor, "{w}x{h} {k}\n{}", t.screen());
        }
        // Zaten önde olan dosyaya tıklamak da kapatır.
        t.click(1, h - 1);
        row(&mut t, "a.rs");
        assert!(!t.a.side());
    }
}

/// Tam ekran menüde panel bütün pencereyi kaplar, sekme değişince kapanır.
#[test]
fn full_screen_menu_mode() {
    for (w, h) in [(96, 64), (45, 40), (40, 14)] {
        let mut t = repo(&[("a.rs", "fn a() {}\n"), ("b.rs", "fn b() {}\n")], w, h);
        t.a.state.update(|s| s.full_menu = Some(true));
        t.a.open(&t.path("a.rs"), None);
        t.draw();
        assert!(t.screen().starts_with(" » ") && !last_line(&t).contains("Menü"), "{}", t.screen());
        t.click(1, 0);
        // Panel, üst ve alt satır dışında her yerdedir; düğme yerinde durur.
        assert_eq!(t.a.layout.as_ref().unwrap().sidebar.unwrap(), Rect::new(0, 1, w, h - 2));
        assert!(t.screen().starts_with(" «  Dosya  Düzen"), "{w}x{h}\n{}", t.screen());
        t.click(1, 0);
        assert!(!t.a.side() && t.screen().contains("fn a()"));
        for k in ["ctrl+t", "alt+,", "ctrl+q", "esc"] {
            t.keys("alt+1");
            assert!(t.a.layout.as_ref().unwrap().covered, "{k}");
            t.keys(k);
            assert!(!t.a.side(), "{w}x{h} {k}\n{}", t.screen());
        }
        // Yataya dönünce kenar paneli yerindedir.
        t.term = ratatui::Terminal::new(TestBackend::new(140, 40)).unwrap();
        t.a.handle(Msg::Input(Event::Resize(140, 40)));
        t.draw();
        assert!(t.a.layout.as_ref().unwrap().sidebar.is_some());
    }
}

/// Menü tipi hem menüden hem ayar dosyasından seçilir.
#[test]
fn menu_style_can_be_chosen() {
    let mut t = T::new(&[("a.rs", "")], 96, 64);
    t.click_on("Görünüm");
    t.click_on("Tam ekran menü");
    assert!(State::load().full_menu == Some(true) && t.screen().starts_with(" « "));
    // Ayar dosyasında değişen değer menüdeki seçimin önüne geçer.
    let p = crate::config::config_path();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    for on in [true, false] {
        t.a.state.update(|s| s.full_menu = Some(!on));
        std::fs::write(&p, format!("tam_ekran_menu = {on}")).unwrap();
        t.a.load_config();
        assert_eq!((State::load().full_menu, t.a.full_menu()), (None, on));
    }
}

/// Dikey pencerede bölme alt alta olur ve kenar sürüklenir.
#[test]
fn tall_split_and_dragging() {
    let mut t = repo(&[("a.rs", "fn a() {}\n"), ("b.md", "# Başlık\n")], 96, 64);
    t.a.open(&t.path("a.rs"), None);
    t.a.open(&t.path("b.md"), None);
    t.draw();
    let last = last_line(&t);
    assert!(last.contains("⎇ ana") && last.contains("1:1"), "{}", t.screen());
    // Bölme ve sekmenin önizlemesi alt alta açılır.
    t.keys("alt+v");
    let l = t.a.layout.clone().unwrap();
    assert!(l.panes.len() == 2 && l.panes[0].body.x == l.panes[1].body.x);
    t.keys("alt+v alt+1 f4");
    assert_eq!(t.a.layout.as_ref().unwrap().panes.len(), 1);
    assert!(t.a.panes[0].geom.text.bottom() < t.a.panes[0].peek.y);
    t.keys("f4 f4 alt+1");
    // Panel üst kenarından sürüklenir.
    let y = t.a.layout.as_ref().unwrap().sidebar.unwrap().y;
    let (down, drag, up) = (
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    );
    t.mouse(down, 60, y, KeyModifiers::NONE);
    t.mouse(drag, 60, y + 10, KeyModifiers::NONE);
    t.mouse(up, 60, y + 10, KeyModifiers::NONE);
    assert_eq!(t.a.layout.as_ref().unwrap().sidebar.unwrap().y, y + 10);
}

/// Durum satırındaki düğmeler sırasında durur ve çalışır.
#[test]
fn status_bar_buttons() {
    let mut t = T::new(&[("a.rs", "fn a() {}\n")], 120, 30);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    // Terminal, komut düğmesinin hemen solundadır.
    assert!(last_line(&t).ends_with(" ▶ ▾   Terminal   >_"), "{}", last_line(&t));
    t.click_on(">_");
    assert!(matches!(t.a.overlay, Some(Overlay::Pick(_))));
    t.keys("esc");
    let hit = |a: &Act| t.a.hits.iter().any(|h| h.1 == Hit::Act(a.clone()) && h.0.y == 29);
    assert!(hit(&Act::Cmd(Command::Terminal)) && hit(&Act::Cmd(Command::Palette)));
}

/// Kök satırına basınca ağaç kapanır ve açılır.
#[test]
fn root_row_folds_tree() {
    let mut t = T::new(&[("a.rs", "")], 120, 30);
    let name = format!("▾ {}", shell::name(&t.a.root));
    t.a.spaces = vec![(0, shell::name(&t.a.root), t.a.root.clone())];
    t.draw();
    t.click_on(&name);
    assert!(t.a.overlay.is_none() && !t.screen().contains("a.rs"), "{}", t.screen());
    t.click_on(&name.replace('▾', "▸"));
    assert!(t.screen().contains("a.rs"));
}

/// Sekmeler tuşla ve sürüklenerek taşınır.
#[test]
fn moving_tabs() {
    let mut t = T::new(&[("a.rs", ""), ("b.rs", ""), ("c.rs", "")], 160, 30);
    for f in ["a.rs", "b.rs", "c.rs"] {
        t.a.open(&t.path(f), None);
    }
    t.draw();
    let names = |t: &T, k: usize| -> String {
        (0..t.a.panes[k].tabs.len()).map(|i| t.a.tab_title(k, i).replace(".rs", "")).collect()
    };
    t.keys("alt+pageup alt+pageup alt+pageup");
    assert_eq!((names(&t, 0).as_str(), t.a.panes[0].active), ("cab", 0));
    t.keys("alt+pagedown");
    assert_eq!((names(&t, 0).as_str(), t.a.panes[0].active), ("acb", 1));
    // Bölme yokken karşıya taşımak bölmeyi açar; metin ve kaydedilmemişlik korunur.
    t.text("kirli").keys("alt+w");
    assert_eq!((names(&t, 0), names(&t, 1), t.a.pane), ("ab".into(), "c".into(), 1));
    assert_eq!(t.body(), "kirli");
    // Sürükleyerek: a sekmesi ikinci bölmenin sonuna.
    let (down, drag, up) = (
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    );
    let tab = |t: &T, k: usize, i: usize| {
        t.a.hits
            .iter()
            .find(|h| h.1 == Hit::Act(Act::SelectTab(k, i)))
            .map(|h| (h.0.x + 1, h.0.y))
            .unwrap()
    };
    let go = |t: &mut T, from: (u16, u16), to: (u16, u16)| {
        t.mouse(down, from.0, from.1, KeyModifiers::NONE);
        t.mouse(drag, to.0, to.1, KeyModifiers::NONE);
        assert!(t.screen().contains('▎'), "{}", t.screen());
        t.mouse(up, to.0, to.1, KeyModifiers::NONE);
    };
    let (a, body) = (tab(&t, 0, 0), t.a.layout.as_ref().unwrap().panes[1].body);
    go(&mut t, a, (body.x + 20, body.y + 9));
    assert_eq!((names(&t, 0), names(&t, 1)), ("b".into(), "ca".into()));
    let (a, c) = (tab(&t, 1, 1), tab(&t, 1, 0));
    go(&mut t, a, c);
    assert_eq!(names(&t, 1), "ac");
    // Son sekmesi giden bölme kapanır.
    let (b, end) = (tab(&t, 0, 0), t.a.layout.as_ref().unwrap().panes[1].tabs);
    go(&mut t, b, (end.right() - 4, end.y));
    assert_eq!((t.a.panes.len(), names(&t, 0).as_str(), t.a.pane), (1, "acb", 0));
    // Aynı dosya iki bölmedeyken taşımak kopya üretmez.
    t.keys("alt+v alt+w");
    assert_eq!((t.a.panes.len(), names(&t, 0).as_str()), (1, "acb"));
    // Pencere dışında bırakılan sürükleme sonraki tıklamayı etkilemez.
    let (a, end) = (tab(&t, 0, 0), t.a.layout.as_ref().unwrap().panes[0].tabs.right() - 1);
    t.mouse(down, a.0, a.1, KeyModifiers::NONE);
    t.mouse(drag, end, a.1, KeyModifiers::NONE);
    assert!(t.a.drop.is_some());
    t.click(a.0, a.1);
    assert_eq!(names(&t, 0), "acb");
    // Yerinden oynamayan basış yalnızca seçer.
    let a = tab(&t, 0, 0);
    t.click(a.0, a.1);
    assert_eq!((names(&t, 0).as_str(), t.a.panes[0].active, t.a.drop), ("acb", 0, None));
}

/// Dışarıdan değişen temiz belge yenilenir, değişen satırlar işaretlenir.
#[test]
fn disk_change_reloads_clean_document() {
    let mut t = repo(&[("a.rs", "bir\niki\nüç\n"), ("b.rs", "x\n")], 120, 30);
    t.a.open(&t.path("a.rs"), Some((2, 1)));
    t.settle();
    std::fs::write(t.path("a.rs"), "bir\nARA\niki\nüç\n").unwrap();
    std::fs::write(t.path("b.rs"), "y\n").unwrap();
    std::fs::write(t.path("yeni dosya.rs"), "z\n").unwrap();
    t.until("üç değişiklik", |t| t.a.changes.len() == 3);
    assert_eq!(t.body(), "bir\nARA\niki\nüç\n");
    let d = t.a.current_doc().unwrap();
    assert_eq!(d.d.buffer.line_col(d.d.buffer.primary().head), (3, 1));
    assert_eq!(d.d.marks, vec![1..2]);
    assert!(!d.d.is_dirty());
    assert!(t.screen().contains("◆ 3 dosya değişti"));
    // Farkı aç, parçayı geri al.
    t.keys("alt+6");
    t.click_on("◆ a.rs");
    t.until("fark", |t| t.screen().contains("Parça 1/1"));
    t.click_on("Geri al");
    t.settle();
    assert_eq!(t.read("a.rs"), "bir\niki\nüç\n");
    // Açık olmayan dosyada taban son commit'tir.
    t.click_on("◆ b.rs");
    t.until("b farkı", |t| t.screen().contains("+ y"));
    t.keys("g");
    t.settle();
    assert_eq!(t.read("b.rs"), "x\n");
}

/// Dışarıdan değişen dosya, kaydedilmemiş metnin üstüne yazmaz.
#[test]
fn disk_change_keeps_dirty_document() {
    let mut t = T::new(&[("a.rs", "bir\n")], 120, 30);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    t.text("benim ");
    std::fs::write(t.path("a.rs"), "onun\n").unwrap();
    t.until("çubuk", |t| t.screen().contains("Dosya dışarıdan değişti"));
    assert_eq!(t.body(), "benim bir\n");
    t.keys("ctrl+s");
    assert_eq!(t.read("a.rs"), "onun\n");
    t.click_on("Karşılaştır");
    t.until("fark", |t| t.screen().contains("+ onun"));
    t.keys("ctrl+q");
    t.click_on("Benimki");
    t.keys("ctrl+s");
    assert_eq!(t.read("a.rs"), "benim bir\n");
    // Diskteki sürümü seçmek geri alınabilir.
    t.text("X");
    std::fs::write(t.path("a.rs"), "yine\n").unwrap();
    t.until("çubuk 2", |t| t.screen().contains("Dosya dışarıdan değişti"));
    t.click_on("Diskteki");
    assert_eq!(t.body(), "yine\n");
    t.keys("ctrl+z");
    assert_eq!(t.body(), "benim Xbir\n");
}

/// Dosyaya hızlı yazan program yont'u bozmaz.
#[test]
fn fast_repeated_writes() {
    let mut t = T::new(&[("a.txt", "0\n")], 100, 30);
    t.a.open(&t.path("a.txt"), None);
    t.settle();
    for i in 0..60 {
        std::fs::write(t.path("a.txt"), format!("{i}\n").repeat(i % 7)).unwrap();
        while let Ok(m) = t.rx.try_recv() {
            t.a.handle(m);
        }
        t.draw();
    }
    std::fs::write(t.path("a.txt"), "son\n").unwrap();
    t.until("son hal", |t| t.body() == "son\n");
}

/// Dosyada ve projede arama ile değiştirme.
#[test]
fn find_replace_and_project_search() {
    let mut t = T::new(&[("a.txt", "elma armut elma\nElma\n"), ("d/b ğ.txt", "elma\n")], 120, 30);
    t.a.open(&t.path("a.txt"), None);
    t.draw();
    t.keys("ctrl+f").text("elma");
    assert!(t.screen().contains("1/3"), "{}", t.screen());
    t.keys("enter");
    assert!(t.screen().contains("2/3"));
    // Metne tıklayınca klavye metne döner, arama açık kalır.
    t.click_on("armut");
    t.text("Z").keys("ctrl+z");
    assert_eq!(
        (t.body().as_str(), t.a.find.as_ref().unwrap().query.text().as_str()),
        ("elma armut elma\nElma\n", "elma")
    );
    t.keys("ctrl+r").keys("tab").text("muz");
    t.keys("alt+a");
    assert_eq!(t.body(), "muz armut muz\nmuz\n");
    t.keys("esc ctrl+s alt+f").text("elma");
    t.until("sonuç", |t| t.screen().contains("1 dosyada 1 sonuç"));
    t.keys("tab").text("kiraz").keys("enter");
    assert!(t.screen().contains("değiştirilsin mi"));
    t.keys("right enter");
    t.settle();
    assert_eq!(t.read("d/b ğ.txt"), "kiraz\n");
}

/// Aynı kutu dosya, komut ve satır numarası bulur.
#[test]
fn palette_file_line() {
    let mut t = T::new(&[("src/bir.rs", "a\nb\nc\n"), ("src/iki.rs", "x\n")], 100, 30);
    t.keys("ctrl+p").text("bir").keys("enter");
    assert_eq!(t.a.current_path().unwrap(), t.path("src/bir.rs"));
    t.keys("ctrl+p").text(":3").keys("enter");
    assert_eq!(t.a.current_doc().unwrap().d.buffer.primary().head, 4);
    t.keys("alt+v");
    assert_eq!(t.a.panes.len(), 2);
    t.keys("alt+v f1");
    assert!(t.screen().contains("yont kısayolları"));
}

/// Kaydedilmemiş dosya kapatılırken ve çıkarken sorulur.
#[test]
fn asks_on_close_and_quit() {
    let mut t = T::new(&[("a.txt", "a")], 100, 30);
    t.a.open(&t.path("a.txt"), None);
    t.draw();
    t.text("x").keys("ctrl+q");
    assert!(t.screen().contains("kaydedilmedi"));
    t.keys("esc f10");
    assert!(!t.a.quit && t.screen().contains("Kaydedilmemiş 1 dosya"));
    t.keys("enter");
    assert!(t.a.quit);
    assert_eq!(t.read("a.txt"), "xa");
}

/// Kaydedilmemiş metin çökme sonrası geri gelir.
#[test]
fn recovery_round_trip() {
    let mut t = T::new(&[("a.txt", "eski")], 100, 30);
    t.a.open(&t.path("a.txt"), None);
    t.draw();
    t.text("yeni ");
    let root = t.a.root.clone();
    t.a.docs[0].d.write_recovery(&root).unwrap();
    #[cfg(unix)]
    for e in std::fs::read_dir(crate::config::state_dir().join("recovery")).unwrap() {
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&e.unwrap().metadata().unwrap().permissions())
                & 0o777,
            0o600
        );
    }
    // Çöken sürecin yerine: kayıt başka bir süreç numarasıyla yazılmış gibi okunur.
    let mut t = T::at(t.dir, 100, 30);
    assert!(t.screen().contains("kaydedilmemiş metin kaldı"), "{}", t.screen());
    t.keys("enter");
    assert_eq!(t.body(), "yeni eski");
    assert!(t.a.docs[0].d.is_dirty());
    assert_eq!(t.read("a.txt"), "eski");
    t.keys("ctrl+s");
    assert_eq!(t.read("a.txt"), "yeni eski");
    assert!(Recovery::list(&t.a.root).is_empty());
}

/// Görev kutusu, bağlantı ve tablo komutları.
#[test]
fn markdown_actions() {
    let mut t = T::new(
        &[
            ("a.md", "# Baş\n\n- [ ] iş\n\nbak [[Hedef Not#Alt]]\n"),
            ("n/Hedef Not.md", "# X\n\n## Alt\n"),
        ],
        120,
        30,
    );
    t.a.open(&t.path("a.md"), None);
    t.draw();
    t.click_on("[ ]");
    assert!(t.body().contains("- [x] iş"));
    t.keys("f4");
    assert!(t.screen().contains("• [x] iş"), "{}", t.screen());
    t.click_on("• [x]");
    let (x, y) = t.find("• [x]");
    t.click(x + 3, y);
    assert!(t.body_of("a.md").contains("- [ ] iş"), "{}", t.body_of("a.md"));
    let (x, y) = t.find("[[Hedef");
    t.mouse(MouseEventKind::Down(MouseButton::Left), x + 4, y, KeyModifiers::CONTROL);
    assert_eq!(t.a.current_path().unwrap(), t.path("n/Hedef Not.md"));
    let d = t.a.current_doc().unwrap();
    assert_eq!(d.d.buffer.line_col(d.d.buffer.primary().head).0, 2);
    t.keys("alt+o ctrl+end").text("[[");
    assert!(t.screen().contains("n/Hedef Not.md"));
    t.text("hed").keys("enter").text("]]\n- a\nb");
    assert!(t.body().ends_with("[[Hedef Not]]\n- a\n- b"), "{:?}", t.body());
}

/// Git panelinde fark, hazırlama, geri alma ve commit.
#[test]
fn git_panel() {
    let mut t = repo(&[("a b.rs", "1\n2\n3\n4\n5\n6\n7\n8\n9\n")], 140, 40);
    std::fs::write(t.path("a b.rs"), "BİR\n2\n3\n4\n5\n6\n7\n8\nDOKUZ\n").unwrap();
    t.keys("alt+4");
    t.until("değişen", |t| t.screen().contains("Değişen (1)"));
    t.click_on("a b.rs");
    t.until("fark", |t| t.screen().contains("Parça 2/2"));
    t.keys("end h");
    t.until("hazır", |t| t.screen().contains("Hazır (1)"));
    t.keys("alt+4 up up up up up").text("ilk commit denemesi").keys("enter");
    t.until("commit", |t| t.toast().starts_with("Commit:"));
    assert_eq!(git::head_text(&t.a.root, "a b.rs").unwrap(), "1\n2\n3\n4\n5\n6\n7\n8\nDOKUZ\n");
    assert_eq!(t.read("a b.rs"), "BİR\n2\n3\n4\n5\n6\n7\n8\nDOKUZ\n");
    t.keys("ctrl+e").text("dal değ").keys("enter");
    t.until("dallar", |t| t.screen().contains("Dal seç"));
    t.text("deneme").keys("enter");
    t.until("dal", |t| t.screen().contains("⎇ deneme"));
}

/// Graf komşuları bulur; gizli dosya AI bağlamına girmez.
#[test]
fn graph_and_context() {
    let mut t = T::new(
        &[
            ("src/main.rs", "mod yardim;\nfn main() { hesapla(); }\n"),
            ("src/yardim.rs", "pub fn hesapla() {}\n"),
            (".env", "GIZLI=1\n"),
        ],
        140,
        40,
    );
    t.a.want_graph();
    t.until("graf", |t| !t.a.graph.edges.is_empty());
    t.a.open(&t.path("src/main.rs"), None);
    t.keys("alt+b");
    let c = t.a.clip.get();
    assert!(
        c.contains("### src/yardim.rs") && c.contains("pub fn hesapla()") && !c.contains("GIZLI"),
        "{c}"
    );
    t.keys("alt+5");
    t.click_on(" Aç ");
    assert!(t.screen().contains("Bunun kullandıkları (1)"), "{}", t.screen());
    t.a.sidebar = false;
    t.draw();
    t.click_on("src/yardim.rs");
    assert_eq!(t.a.graph_center.as_deref(), Some("src/yardim.rs"));
    // Sunucu yokken tanım graftan bulunur.
    t.a.open(&t.path("src/main.rs"), Some((1, 14)));
    t.keys("f12");
    assert_eq!(t.a.current_path().unwrap(), t.path("src/yardim.rs"));
}

/// Gömülü terminal çalışır, değiştirdiği dosya izlenir.
#[cfg(unix)]
#[test]
fn terminal_panel() {
    let mut t = T::new(&[("a.txt", "bir\n")], 120, 40);
    t.a.cfg.shell = Some("/bin/sh".into());
    t.a.open(&t.path("a.txt"), None);
    t.keys("alt+t");
    assert_eq!(t.a.focus, Focus::Terminal);
    t.text("printf 'bir\\niki\\n' > a.txt; echo tamam$((1+1))\n");
    t.until("çıktı", |t| t.screen().contains("tamam2"));
    t.until("yenileme", |t| t.body_of("a.txt") == "bir\niki\n");
    assert_eq!(t.a.docs[0].d.marks, vec![1..2]);
    t.keys("f6");
    assert_eq!(t.a.focus, Focus::Editor);
    t.keys("alt+t").text("exit\n");
    t.until("kapanış", |t| t.a.terms.is_empty());
    assert!(!t.a.term_open);
}

impl T {
    /// Açık olması gerekmeyen belgenin metni.
    fn body_of(&self, p: &str) -> String {
        self.a
            .docs
            .iter()
            .find(|d| d.d.path.as_deref() == Some(&self.a.root.join(p)))
            .unwrap()
            .d
            .buffer
            .text()
    }
}

/// Menü, panel düğmesi ve sekmeler tek satırdadır.
#[test]
fn single_row_menu() {
    let mut t = T::new(&[("a.rs", "fn a() {}\n")], 120, 40);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    // Menü, düğme ve sekmeler aynı satırdadır.
    let top = t.screen().lines().next().unwrap().to_string();
    for s in ["«", "Dosya", "Düzen", "Görünüm", "a.rs"] {
        assert!(top.contains(s), "{s}: {top}");
    }
    t.click_on("Düzen");
    assert!(t.screen().contains("Geri al") && t.screen().contains("Ctrl+Z"), "{}", t.screen());
    // Fare komşu menüye geçince o açılır; tekrar basınca kapanır.
    let (x, y) = t.find("Görünüm");
    t.mouse(MouseEventKind::Moved, x + 2, y, KeyModifiers::NONE);
    assert!(t.screen().contains("Tema…") && !t.screen().contains("Geri al"), "{}", t.screen());
    t.click_on("Görünüm");
    assert!(t.a.overlay.is_none());
    // Klavye: menü, sağa geç, ayraçlar atlanır.
    t.keys("alt+m right");
    assert!(t.screen().contains("Geri al"));
    // İki aşağı: Yinele, ayracı atla, Kes. Satır kesilir.
    t.keys("down down enter");
    assert_eq!(t.body(), "");
    t.keys("ctrl+z");
    // Panel düğmesi açıp kapatır; sekmeler menüye kadar sola kayabilir.
    let before = t.find("a.rs  ×").0;
    t.click_on("«");
    assert!(!t.a.sidebar && t.find("a.rs  ×").0 <= before);
    t.click_on("»");
    assert!(t.a.sidebar);
}

/// Listede gezinirken tema denenir, Esc eskisine döndürür.
#[test]
fn theme_preview_and_cancel() {
    let mut t = T::new(&[], 120, 40);
    let first = t.a.theme.id;
    t.keys("ctrl+e").text("tema").keys("enter");
    t.keys("down down");
    assert_ne!(t.a.theme.id, first);
    t.keys("esc");
    assert_eq!(t.a.theme.id, first);
    t.keys("ctrl+e").text("tema").keys("enter").text("gruvbox light").keys("enter");
    assert_eq!(
        (t.a.theme.id, State::load().theme.as_deref()),
        ("gruvbox-light", Some("gruvbox-light"))
    );
}

/// Farenin altındaki düğme parlar.
#[test]
fn mouse_glow() {
    let mut t = T::new(&[("a.rs", "fn a() {}\n")], 120, 40);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    let bg = |t: &T, p: (u16, u16)| t.term.backend().buffer()[p].bg;
    let (x, y) = t.find("Dosya");
    let plain = bg(&t, (x, y));
    t.mouse(MouseEventKind::Moved, x, y, KeyModifiers::NONE);
    assert_ne!(bg(&t, (x, y)), plain);
    // Aynı düğmenin üstünde gezinmek yeniden çizim istemez.
    t.a.redraw = true;
    t.mouse(MouseEventKind::Moved, x + 1, y, KeyModifiers::NONE);
    assert!(!t.a.redraw);
    let (ex, ey) = t.find("fn a()");
    t.mouse(MouseEventKind::Moved, ex, ey, KeyModifiers::NONE);
    assert_eq!((bg(&t, (x, y)), t.a.glow), (plain, None));
}

/// Minimap'e basınca oraya gidilir.
#[test]
fn minimap_click() {
    let long: String = (0..1000).map(|i| format!("fn f{i}() {{}}\n")).collect();
    let mut t = T::new(&[("a.rs", &long)], 140, 40);
    t.a.open(&t.path("a.rs"), None);
    t.settle();
    let (r, _) = t.a.panes[0].mini;
    assert!(r.width >= 8, "{r:?}");
    t.click(r.x + 2, r.bottom() - 1);
    assert!(t.screen().contains("fn f150()"), "{}", t.screen());
    t.keys("ctrl+e").text("minimap").keys("enter");
    assert!(!t.a.minimap);
    t.draw();
    assert_eq!(State::load().minimap, Some(false));
}

/// HTML, CSV ve görsel önizlemesi açılır.
#[test]
fn html_and_image_preview() {
    let mut t = T::new(
        &[
            ("a.html", "<h1>Baş</h1>\n<p>bir <a href='b.html'>bağ</a></p>\n"),
            ("b.html", "<p>iki</p>"),
            ("t.csv", "ad;yaş\nAli;3\n"),
        ],
        140,
        40,
    );
    t.a.open(&t.path("a.html"), None);
    t.keys("f4");
    assert!(
        t.screen().contains("Tarayıcıda aç") && t.screen().contains("bir bağ"),
        "{}",
        t.screen()
    );
    let (x, y) = t.find("bir bağ");
    t.click(x + 5, y);
    assert_eq!(t.a.current_path().unwrap(), t.path("b.html"));
    t.a.open(&t.path("t.csv"), None);
    let img = t.path("r.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 10, 10, 255])).save(&img).unwrap();
    t.a.open(&img, None);
    t.until("görsel", |t| t.screen().contains("8 × 8"));
    assert!(t.screen().contains("▀▀▀▀"));
    t.keys("ctrl+q");
    assert!(!t.screen().contains("▣ r.png"));
}

/// Birden çok çalışma alanlı pencere.
struct S {
    /// Sınanan pencere.
    sh: shell::Shell,
    /// Alan kimliğiyle gelen mesajlar.
    rx: std::sync::mpsc::Receiver<(u64, Msg)>,
}

impl S {
    /// Bekleyen bütün mesajları işler.
    fn pump(&mut self) {
        while let Ok((i, m)) = self.rx.recv_timeout(Duration::from_millis(200)) {
            self.sh.handle(i, m);
        }
        self.sh.tick();
    }
    /// Öndeki alanda iş yaptırır.
    fn act(&mut self, a: Act) {
        self.sh.app().act(a);
        self.sh.handle(self.sh.apps[self.sh.active].0, Msg::Done(Box::new(|_| {})));
    }
    /// Ekrandaki yazılar.
    fn screen(&mut self) -> String {
        let mut t = ratatui::Terminal::new(TestBackend::new(120, 30)).unwrap();
        t.draw(|f| self.sh.draw(f)).unwrap();
        let b = t.backend().buffer().clone();
        (0..30).map(|y| (0..120).map(|x| b[(x, y)].symbol()).collect::<String>() + "\n").collect()
    }
}

/// Alanlar eklenir, geçilir, kapatılır; belgeleri birbirine karışmaz.
#[test]
fn workspaces() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ra, rb) =
        (strip_unc(a.path().canonicalize().unwrap()), strip_unc(b.path().canonicalize().unwrap()));
    std::fs::write(ra.join("bir.txt"), "1\n").unwrap();
    std::fs::write(rb.join("iki.txt"), "2\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.add(Some(ra.clone()), (120, 30));
    s.sh.app().open(&ra.join("bir.txt"), None);
    s.pump();
    s.act(Act::AddSpace(rb.clone()));
    s.pump();
    assert_eq!((s.sh.apps.len(), s.sh.app().root.clone()), (2, rb.clone()));
    let scr = s.screen();
    assert!(
        scr.contains("iki.txt")
            && scr.contains(&format!("▸ {}", shell::name(&ra)))
            && !scr.contains("bir.txt"),
        "{scr}"
    );
    // Arka plandaki alan dış değişikliği görmeyi sürdürür.
    std::fs::write(ra.join("bir.txt"), "yeni\n").unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    while s.sh.apps[0].1.docs[0].d.buffer.text() != "yeni\n" && Instant::now() < end {
        s.pump();
    }
    assert_eq!(s.sh.apps[0].1.docs[0].d.buffer.text(), "yeni\n");
    // Aynı klasör ikinci kez eklenmez, ona geçilir.
    s.act(Act::AddSpace(ra.clone()));
    assert_eq!((s.sh.apps.len(), s.sh.active), (2, 0));
    // Kaydedilmemiş dosya diğer alandan çıkarken de sorulur.
    s.sh.app().docs[0].d.buffer.insert("kirli ");
    s.act(Act::Cmd(Command::NextWorkspace));
    assert_eq!(s.sh.active, 1);
    s.act(Act::Cmd(Command::Quit));
    assert!(!s.sh.quit && s.screen().contains("bir.txt"));
    s.sh.app().overlay = None;
    // Kapatma önce sorar, kaydeder, sonra kaldırır.
    let id = s.sh.apps[0].0;
    s.act(Act::CloseSpace(id));
    assert!(s.screen().contains("Kaydedilmemiş: bir.txt"), "{}", s.screen());
    s.act(Act::CloseSpaceNow(true));
    assert_eq!(
        (s.sh.apps.len(), std::fs::read_to_string(ra.join("bir.txt")).unwrap()),
        (1, "kirli yeni\n".into())
    );
    // Son alan kapanınca başlangıç ekranı kalır, oradan yenisi açılır.
    let id = s.sh.apps[0].0;
    s.act(Act::CloseSpace(id));
    assert!(s.sh.app().empty);
    s.sh.app().overlay = None;
    let scr = s.screen();
    assert!(scr.contains("Açık klasör yok") && scr.contains("Klasör aç"), "{scr}");
    s.act(Act::AddSpace(ra.clone()));
    s.pump();
    assert_eq!((s.sh.apps.len(), s.sh.app().empty), (1, false));
    assert!(s.screen().contains("bir.txt"));
    s.act(Act::Cmd(Command::Quit));
    assert!(s.sh.quit);
}

/// Klasör seçici alt klasöre girer ve klasörü açar.
#[test]
fn folder_picker() {
    let mut t = T::new(&[("alt/x", ""), ("diger/y", "")], 120, 40);
    let root = t.a.root.clone();
    t.a.browse(&root, false);
    t.draw();
    assert!(t.screen().contains("✓ Bu klasörü aç") && t.screen().contains("diger"));
    t.text("dig").keys("enter");
    assert!(t.screen().contains("diger"));
    t.keys("enter");
    assert_eq!(t.a.request, Some(SpaceReq::Add(root.join("diger"))));
    for sep in ['/', std::path::MAIN_SEPARATOR] {
        t.a.request = None;
        t.a.browse(&root, false);
        t.text(&format!("{}{sep}al", root.display()));
        t.keys("enter enter");
        assert_eq!(t.a.request, Some(SpaceReq::Add(root.join("alt"))));
    }
    // Kök klasörün içi listelenir.
    let top = root.ancestors().last().unwrap().display().to_string();
    assert!(super::menus::typed_folders(&top).len() > 1);
}

/// Geçici klasörün bağlardan arınmış yolu.
fn real(d: &tempfile::TempDir) -> PathBuf {
    strip_unc(d.path().canonicalize().unwrap())
}

/// Oturum kaydedilir, açılır, üzerine yazılır ve silinir.
#[test]
fn sessions_flow() {
    use crate::sessions::Sessions;
    let (a, b, c) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ra, rb, rc) = (real(&a), real(&b), real(&c));
    for (p, t) in [
        (ra.join("a.md"), "# A\nmetin\n"),
        (ra.join("b.rs"), "fn b() {}\n"),
        (rb.join("c.txt"), "c\n"),
        (rc.join("d.txt"), "d\n"),
    ] {
        std::fs::write(p, t).unwrap();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    let size = (120, 30);
    s.sh.add(Some(ra.clone()), size);
    s.sh.app().open(&ra.join("b.rs"), None);
    s.sh.app().open(&ra.join("a.md"), Some((1, 2)));
    s.screen();
    s.act(Act::Cmd(Command::Preview));
    s.act(Act::AddSpace(rb.clone()));
    s.sh.app().open(&rb.join("c.txt"), None);
    s.act(Act::SaveSession("iş".into(), false));
    s.sh.app().toast = None;
    assert!(s.screen().contains("◈ iş"), "{}", s.screen());
    // Aynı düzen: iki alan, sekmedeki önizleme, imleç, öndeki alan.
    let saved = Sessions::load().named["iş"].clone();
    assert_eq!((saved.spaces.len(), saved.active), (2, 1));
    // Değişiklik kendiliğinden yazılır.
    s.act(Act::SwitchSpace(s.sh.apps[0].0));
    assert!(s.sh.deadline().is_some());
    std::thread::sleep(Duration::from_millis(2100));
    s.sh.tick();
    assert_eq!(Sessions::load().named["iş"].active, 0);

    // Başka oturuma geçerken kaydedilmemiş metin sorulur.
    Sessions::update(|x| {
        let v = crate::sessions::Saved {
            spaces: vec![(rc.clone(), Default::default()), (rc.join("yok"), Default::default())],
            ..Default::default()
        };
        x.named.insert("öbür".into(), v);
    })
    .unwrap();
    s.sh.apps[1].1.docs[0].d.buffer.insert("kirli ");
    s.act(Act::OpenSession("öbür".into(), None));
    assert!(s.screen().contains("Kaydedilmemiş: c.txt"), "{}", s.screen());
    assert_eq!(s.sh.apps.len(), 2);
    s.sh.app().overlay = None;
    s.act(Act::OpenSession("ÖBÜR".into(), Some(true)));
    assert_eq!(std::fs::read_to_string(rb.join("c.txt")).unwrap(), "kirli c\n");
    assert_eq!((s.sh.apps.len(), s.sh.app().root.clone()), (1, rc.clone()));
    assert!(s.sh.app().toast.as_ref().unwrap().0.contains("Klasör bulunamadı"));
    // Bulunamayan klasör kayıtta kalır.
    assert_eq!(Sessions::load().named["öbür"].spaces.len(), 2);
    // Klasör geri gelip açılınca kayıtta bir kez durur.
    std::fs::create_dir(rc.join("yok")).unwrap();
    s.act(Act::AddSpace(rc.join("yok")));
    s.sh.persist();
    assert_eq!(Sessions::load().named["öbür"].spaces.len(), 2);

    s.act(Act::OpenSession("iş".into(), None));
    s.pump();
    assert_eq!((s.sh.apps.len(), s.sh.active), (2, 0));
    let app = s.sh.app();
    assert_eq!((app.panes.len(), app.panes[0].tabs.len()), (1, 2));
    assert_eq!(app.tab().unwrap().peek(), PeekMode::Half);
    assert_eq!(app.current_path().unwrap(), ra.join("a.md"));
    let d = app.current_doc().unwrap();
    assert_eq!(d.d.buffer.line_col(d.d.buffer.primary().head), (1, 2));
    // Var olan ada kaydetmek sorar.
    s.act(Act::SaveSession("öbür".into(), false));
    assert!(s.screen().contains("Üzerine yaz") && s.sh.session.as_deref() == Some("iş"));
    s.sh.app().overlay = None;
    // Silmek yalnızca kaydı siler.
    s.act(Act::DeleteSession("iş".into()));
    let l = Sessions::load();
    assert!(!l.named.contains_key("iş") && s.sh.session.is_none() && s.sh.apps.len() == 2);
}

/// 0.2'nin oturum biçimi okunur.
#[test]
fn old_session_format() {
    let mut t = T::new(&[("a.rs", "bir\n"), ("b.rs", "iki\n")], 120, 30);
    let old = serde_json::json!({
        "files": [[t.path("a.rs"), 2], [t.path("b.rs"), 1], [t.path("yok.rs"), 0]],
        "active": 1
    });
    let s: Session = serde_json::from_value(old).unwrap();
    t.a.restore(&s);
    assert_eq!((t.a.panes[0].tabs.len(), t.a.panes[0].active), (2, 1));
    assert_eq!(t.a.current_doc().unwrap().d.buffer.primary().head, 1);
    // Dikey pencerede geri açılan dosyayı panel örtmez.
    assert!(t.a.sidebar);
    let mut t = T::new(&[("a.rs", "bir\n"), ("a.md", "# A\n")], 45, 20);
    let tab =
        |k: &str, f: &str| SavedTab { kind: k.into(), path: Some(t.path(f)), ..Default::default() };
    let (tab, peeks) = (
        tab("dosya", "a.rs"),
        [vec![tab("file", "a.md"), tab("file", "a.rs")], vec![tab("preview", "a.md")]],
    );
    let s = Session {
        panes: vec![SavedPane { tabs: vec![tab], active: 0 }],
        sidebar: Some(true),
        ..Default::default()
    };
    t.a.restore(&s);
    t.draw();
    assert!(t.screen().contains("bir"), "{}", t.screen());
    // Ayrı sekmede duran önizleme dosyanın kendi sekmesine taşınır.
    let panes = peeks.map(|tabs| SavedPane { tabs, active: 0 }).into();
    t.a.restore(&Session { panes, pane: 1, ..Default::default() });
    assert_eq!((t.a.panes.len(), t.a.panes[0].tabs.len()), (1, 2));
    assert_eq!(t.a.tab().unwrap().peek(), PeekMode::Half);
}

/// Sekme içindeki önizleme: `F4` ile yarım, tam ve metin; yazma, kaydırma, arama, dar alan.
#[test]
fn preview_inside_tab() {
    let long: String = (1..=80).map(|i| format!("- madde {i}\n")).collect();
    let md = format!("# Başlık\n\n- [ ] görev\n\n[git](b.md#son)\n\n{long}");
    let b = format!("# İlk\n\n{}\n# Son\n\nbitti\n", "satır\n\n".repeat(60));
    let mut t = T::new(&[("a.md", &md), ("b.md", &b), ("c.rs", "fn c() {}\n")], 140, 40);
    t.a.open(&t.path("a.md"), None);
    t.keys("f4");
    // Yeni sekme ya da bölme açılmaz; metin solda, önizleme sağdadır.
    assert_eq!((t.a.panes.len(), t.a.panes[0].tabs.len()), (1, 1));
    let (text, peek) = (t.a.panes[0].geom.text, t.a.panes[0].peek);
    assert!(text.right() <= peek.x && text.y == peek.y && peek.width >= 50, "{text} {peek}");
    assert!(t.screen().contains("◫ a.md") && t.screen().contains("• madde 1"), "{}", t.screen());
    t.text("yeni");
    assert!(t.body().starts_with("yeni# Başlık"));
    t.keys("ctrl+z");
    // Tekerlek farenin altındaki yarıyı kaydırır.
    let line = |t: &T| match t.a.tab() {
        Some(Tab::Doc { scroll, peek, .. }) => (scroll.line, peek.top),
        _ => panic!("sekme"),
    };
    let wheel = |t: &mut T, x, y| {
        t.mouse(MouseEventKind::ScrollDown, x, y, KeyModifiers::NONE);
    };
    wheel(&mut t, peek.x + 5, peek.y + 5);
    assert!(line(&t).0 == 0 && line(&t).1 > 0);
    // Metin kayınca önizleme aynı çizimde izler.
    (0..4).for_each(|_| wheel(&mut t, text.x + 5, text.y + 5));
    let (l, top) = line(&t);
    assert_eq!(l, 12);
    assert_eq!(t.a.panes[0].preview.as_ref().unwrap().3[top].src, 12);
    // Çubuklar kendi yarısını kaydırır.
    let down = MouseEventKind::Down(MouseButton::Left);
    t.mouse(down, peek.right() - 1, peek.bottom() - 1, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Up(MouseButton::Left), 0, 0, KeyModifiers::NONE);
    assert!(line(&t).0 == 12 && line(&t).1 > 40, "{:?}", line(&t));

    // Tıklanan önizlemeyi oklar kaydırır, imleç yerinde kalır; yazınca klavye metne döner.
    let head = |t: &mut T| t.a.current_doc().unwrap().d.buffer.primary().head;
    t.keys("ctrl+home");
    let at = head(&mut t);
    t.click(peek.x + 20, peek.y + 1);
    let top = line(&t).1;
    t.keys("down down up down");
    assert_eq!((line(&t).1, head(&mut t)), (top + 2, at));
    t.text("z").keys("ctrl+z down");
    assert!(head(&mut t) != at && line(&t).1 <= top + 2);
    t.keys("ctrl+home");

    // Tam önizleme: metin görünmez, yazılan tuş metne gitmez, oklar kaydırır.
    let body = t.body();
    t.keys("f4");
    assert_eq!(t.a.panes[0].peek, t.a.panes[0].area);
    assert!(!t.screen().contains("- madde"), "{}", t.screen());
    t.keys("home").text("x").keys("down");
    assert_eq!(line(&t).1, 1);
    t.keys("up");
    t.click_on("[ ] görev");
    t.keys("f4");
    assert_eq!(t.body(), body.replace("[ ]", "[x]"));
    assert!(t.a.tab().unwrap().peek() == PeekMode::Off && !t.screen().contains('◫'));
    // Arama tam önizlemeden metne döner; önizlemeyi kapatmaz.
    t.keys("f4 f4 ctrl+f").text("madde 70").keys("enter esc");
    assert!(t.a.tab().unwrap().peek() == PeekMode::Half && t.screen().contains("- madde 70"));
    // Bağlantı hedefi aynı kipte ve başlığında açar.
    t.keys("f4 home");
    t.click_on("git");
    t.draw();
    assert_eq!(t.a.current_path().unwrap(), t.path("b.md"));
    assert!(t.a.tab().unwrap().peek() == PeekMode::Full && t.screen().contains("bitti"));
    // Önizlemesi olmayan dosyada yalnızca söyler.
    t.a.open(&t.path("c.rs"), None);
    t.keys("f4");
    assert!(t.a.tab().unwrap().peek() == PeekMode::Off && t.toast().contains("Önizleme"));

    // Dar ve dikeyde üst üste durur; iki yarı da ekrandadır.
    for (w, h) in [(50, 30), (80, 60)] {
        let mut t = T::new(&[("a.md", &md)], w, h);
        t.a.open(&t.path("a.md"), None);
        t.keys("f4");
        let (text, peek) = (t.a.panes[0].geom.text, t.a.panes[0].peek);
        assert!(text.bottom() < peek.y && peek.height >= 8, "{w}x{h} {text} {peek}");
        assert!(text.height.abs_diff(peek.height) <= 2, "{text} {peek}");
        // İmleç küçülen yarıda görünür kalır.
        t.keys("f4 f4 ctrl+end f4");
        assert!(t.a.panes[0].geom.rows.iter().any(|r| r.line >= 85), "{}", t.screen());
        t.keys("f4");
        assert!(t.a.panes[0].peek.height > text.height * 3 / 2);
    }
}

/// Tek dosyayla açılan pencerede kenar paneli kapalıdır.
#[test]
fn single_file_window() {
    let d = tempfile::tempdir().unwrap();
    let r = real(&d);
    std::fs::write(r.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(r.join("b.txt"), "b\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx.clone()), rx };
    std::fs::write(r.join("c.bin"), b"\0\x01").unwrap();
    let hex = s.sh.add(None, (120, 30));
    hex.open_alone(vec![(r.join("c.bin"), None)]);
    assert!(!hex.side() && matches!(hex.tab(), Some(Tab::Hex(_))));
    s.sh = shell::Shell::new(tx);
    s.sh.add(None, (120, 30)).open_alone(vec![(r.join("a.rs"), Some((0, 3)))]);
    s.pump();
    // Proje açılmaz, kenar paneli gizlidir, güven sorusu gelmez.
    let scr = s.screen();
    assert!(scr.contains("fn a()") && !scr.contains("Proje") && !scr.contains("b.txt"), "{scr}");
    assert!(s.sh.app().empty && s.sh.app().overlay.is_none() && !s.sh.app().side());
    s.act(Act::Panel(Panel::Graph));
    assert!(s.screen().contains("Klasör aç"), "{}", s.screen());
    s.act(Act::Cmd(Command::Sidebar));
    // Dosya dışarıdan değişince yenilenir; komşu dosya listeye girmez.
    std::fs::write(r.join("b.txt"), "yeni\n").unwrap();
    std::fs::write(r.join("a.rs"), "fn yeni() {}\n").unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    while s.sh.app().docs[0].d.buffer.text() != "fn yeni() {}\n" && Instant::now() < end {
        s.pump();
    }
    assert_eq!(s.sh.app().docs[0].d.buffer.text(), "fn yeni() {}\n");
    assert_eq!(s.sh.app().changes.len(), 1);
    // Çöken pencerenin metni dosya yeniden açılınca ve projesi açılınca bulunur.
    s.sh.app().docs[0].d.buffer.insert("kirli ");
    let home = s.sh.app().root.clone();
    s.sh.app().docs[0].d.write_recovery(&home).unwrap();
    assert_eq!(Recovery::list(&r).len(), 1);
    let (tx, _rx) = crate::test_channel();
    let mut a = App::new(None, tx);
    a.open_alone(vec![(r.join("b.txt"), None)]);
    assert!(a.recoveries.is_empty());
    a.open_alone(vec![(r.join("a.rs"), None)]);
    assert!(a.recoveries.len() == 1 && a.overlay.is_some());
    // Klasör eklenince açık dosya oraya taşınır.
    s.act(Act::Cmd(Command::Save));
    s.act(Act::AddSpace(r.clone()));
    s.pump();
    let a = s.sh.app();
    assert!(!a.empty && a.current_path() == Some(r.join("a.rs")) && a.side());
    assert_eq!(s.sh.apps.len(), 1);
}

/// Graf istenmeden kurulmaz.
#[test]
fn graph_builds_on_request() {
    let files = [("a.rs", "fn a() { hesapla_iki(); }\n"), ("b.rs", "pub fn hesapla_iki() {}\n")];
    let mut t = T::new(&files, 120, 30);
    t.a.open(&t.path("a.rs"), Some((0, 12)));
    t.settle();
    // Kullanılmayan graf bellekte yer tutmaz.
    assert!(!t.a.graph_ready && t.a.graph.facts.is_empty());
    // İlk kullanım kurdurur ve iş hazır olunca kendiliğinden tamamlanır.
    t.keys("f12");
    t.until("tanım", |t| t.a.current_path() == Some(t.path("b.rs")));
    assert_eq!(t.a.graph.edges.len(), 1);
    let mut t = T::new(&files, 120, 30);
    t.a.open(&t.path("a.rs"), None);
    t.keys("alt+b");
    t.until("bağlam", |t| t.toast().contains("Bağlam kopyalandı"));
    // Paneli açmak başlatmaz; düğmesi başlatır.
    let mut t = T::new(&files, 120, 30);
    t.keys("alt+5");
    t.settle();
    assert!(!t.a.graph_started() && t.screen().contains("2 dosya taranacak"), "{}", t.screen());
    t.click_on("Grafı kur");
    t.until("panel", |t| t.screen().contains("En bağlantılı"));
    // Graf sekmesinde de düğme vardır, klavyeyle Enter başlatır.
    let mut t = T::new(&files, 120, 30);
    t.a.sidebar = false;
    t.a.act(Act::GraphOpen);
    t.settle();
    assert!(!t.a.graph_started() && t.screen().contains("Grafı kur"), "{}", t.screen());
    t.keys("enter");
    t.until("sekme", |t| t.a.graph_ready);
}

/// Commit sayfası mesajı ve dosya farklarını gösterir.
#[test]
fn commit_page() {
    let body: String = (1..40).map(|i| format!("satır {i}\n")).collect();
    let mut t = repo(&[("src/a.rs", &body), ("b.txt", "1\n"), ("sil.txt", "x\n")], 140, 40);
    std::fs::write(t.path("src/a.rs"), body.replace("satır 20\n", "yirmi\nek\n")).unwrap();
    std::fs::write(t.path("b.txt"), "2\n").unwrap();
    std::fs::remove_file(t.path("sil.txt")).unwrap();
    t.git(&["add", "-A"]);
    t.git(&["commit", "-qm", "başlık satırı\n\nuzun açıklama"]);
    t.a.refresh_git();
    t.keys("alt+4");
    t.until("commit listesi", |t| t.screen().contains("başlık satırı"));
    t.click_on("başlık satırı");
    // Durum satırı da "3 dosya değişti" yazar; sayfanın kendi sözü beklenir.
    t.until("sayfa", |t| t.screen().contains("uzun açıklama"));
    let scr = t.screen();
    assert!(scr.contains("uzun açıklama") && scr.contains("+3") && scr.contains("−3"), "{scr}");
    assert!(scr.contains("M src/a.rs") && scr.contains("D sil.txt"), "{scr}");
    // Dosya aynı sekmede açılır; sekme sayısı artmaz.
    let tabs = t.a.panes[0].tabs.len();
    t.click_on("src/a.rs");
    t.until("fark", |t| t.screen().contains("yirmi"));
    assert!(t.screen().contains("‹ Commit") && t.a.panes[0].tabs.len() == tabs);
    // Commit farkında parça düğmesi yoktur, tuşu da iş yapmaz.
    assert!(!t.screen().contains("(h)") && !t.screen().contains("(g)"));
    t.keys("g h right");
    t.until("sonraki", |t| t.screen().contains("3/3 "));
    t.keys("left left");
    t.until("ilk", |t| t.screen().contains("1/3 "));
    t.keys("backspace");
    assert!(t.screen().contains("uzun açıklama") && t.a.panes[0].tabs.len() == tabs);
    // Fark yüklenirken geri dönülürse geç gelen sonuç listeyi kapatmaz.
    t.a.act(Act::CommitFile(Some(0)));
    t.a.act(Act::CommitFile(None));
    t.settle();
    assert!(t.screen().contains("uzun açıklama"), "{}", t.screen());
    // Silinen dosyada açma düğmesi yoktur.
    t.click_on("sil.txt");
    t.until("silinen", |t| t.screen().contains("2/3 "));
    assert!(!t.screen().contains("Dosyayı aç"));
    // Dar pencerede satırlar taşmaz, dosya adı görünür.
    t.click_on("‹ Commit");
    t.term = ratatui::Terminal::new(TestBackend::new(42, 40)).unwrap();
    t.a.handle(Msg::Input(Event::Resize(42, 40)));
    t.draw();
    assert!(t.screen().contains("src/a.rs") && t.screen().contains("+2"), "{}", t.screen());
}

/// Özet paneli tanımları gösterir, süzer ve imleci izler.
#[test]
fn outline_panel() {
    let code =
        "struct Kutu;\nimpl Kutu {\n    fn aç(&self) {}\n    fn kapat(&self) {}\n}\nfn son() {}\n";
    let md = "# Giriş\nmetin\n## Kurulum\nmetin\n";
    let mut t = T::new(&[("a.rs", code), ("b.md", md)], 120, 30);
    t.a.open(&t.path("a.rs"), Some((3, 0)));
    t.keys("alt+2");
    t.until("özet", |t| t.screen().contains("ƒ kapat"));
    let scr = t.screen();
    assert!(
        scr.contains("S Kutu") && scr.contains("I impl Kutu") && scr.contains("▏ ƒ aç"),
        "{scr}"
    );
    assert!(!t.a.graph_started());
    // Tıklamak satıra gider; imleç gezince seçim izler.
    t.click_on("ƒ son");
    let line = |t: &mut T| {
        let b = &t.a.current_doc().unwrap().d.buffer;
        b.line_col(b.primary().head).0
    };
    assert_eq!((line(&mut t), t.a.focus), (5, Focus::Editor));
    t.keys("up up up");
    assert_eq!(t.a.lists[&Panel::Outline].sel, 3);
    // Yazınca süzer, Enter gider, Esc süzgeci temizler.
    t.keys("alt+2").text("kap");
    assert!(t.screen().contains("⌕ kap") && !t.screen().contains("ƒ aç"), "{}", t.screen());
    t.keys("enter");
    assert_eq!(line(&mut t), 3);
    t.keys("alt+2 esc");
    assert!(t.a.outline_query.is_empty() && t.screen().contains("ƒ aç"));
    // Düzenleme durulunca yenilenir.
    t.keys("esc ctrl+end").text("fn yeni_is() {}\n");
    t.until("yeni", |t| t.screen().contains("ƒ yeni_is"));
    // Markdown başlıkları; önizlemeden tıklamak kaynağa gider.
    t.a.open(&t.path("b.md"), None);
    t.until("başlık", |t| t.screen().contains("▏ Kurulum"));
    t.keys("f4 ctrl+w");
    let (x, y) = t.find("▏ Kurulum");
    t.click(x + 3, y);
    assert_eq!(line(&mut t), 2);
}

/// Sığmayan panel adları `⋯` altında toplanır.
#[test]
fn panel_names_collapse_when_narrow() {
    let mut t = T::new(&[("a.rs", "")], 120, 30);
    let head = |t: &T| t.screen().lines().nth(1).unwrap().to_string();
    assert!(head(&t).contains("Proje Özet Ara Git Graf Değişim"), "{}", t.screen());
    t.a.state.sidebar_width = Some(20);
    t.draw();
    assert!(head(&t).contains('⋯') && !head(&t).contains("Değişim"), "{}", t.screen());
    let (x, y) = t.find("⋯");
    t.click(x, y);
    t.click_on("Değişim");
    assert_eq!(t.a.panel, Panel::Changes);
    assert!(head(&t).contains("Değişim") && head(&t).contains('⋯'), "{}", t.screen());
    for w in 18..40 {
        t.a.state.sidebar_width = Some(w);
        for p in [Panel::Files, Panel::Outline, Panel::Changes, Panel::Problems] {
            t.a.panel = p;
            t.draw();
            assert!(head(&t).contains(super::panels::name(p)), "{w} {p:?}\n{}", head(&t));
        }
    }
}

/// Çalıştırma: seçim, kaydetme sorusu, bitiş, hata ve durdurma.
#[cfg(unix)]
#[test]
fn run_button_flow() {
    let mut t = T::new(
        &[
            (
                "p/Makefile",
                "run:\n\t@cat a.txt; sleep 0.1; echo bitti$$((40+2))\nkal:\n\t@echo basladi; sleep 60\nhata:\n\t@exit 3\n",
            ),
            ("p/a.txt", "eski\n"),
            ("b.xyz", ""),
        ],
        140,
        40,
    );
    let term = |t: &T| t.a.terms.first().map(|x| x.screen().contents()).unwrap_or_default();
    // Tanınmayan dosyada öneri yoktur ama komut yazılabilir; hiçbir şey sormadan çalışmaz.
    t.a.open(&t.path("b.xyz"), None);
    t.keys("f5");
    assert!(t.a.terms.is_empty() && t.screen().contains("Süz ya da komut yaz"), "{}", t.screen());
    t.keys("esc");
    // İlk basış seçtirir, komut tam görünür.
    t.a.open(&t.path("p/a.txt"), None);
    t.keys("f5");
    assert!(t.a.terms.is_empty() && t.screen().contains("make run"), "{}", t.screen());
    t.keys("enter");
    t.until("çıktı", |t| term(t).contains("bitti42") && term(t).contains("Bitti ·"));
    assert!(term(&t).contains("eski") && t.a.focus == Focus::Editor && !t.a.is_running());
    // Hatırlanır: ikinci basış sormaz ve aynı sekmeyi yeniler. Kaydedilmemiş dosyayı sorar.
    t.text("yeni ").keys("f5");
    assert!(t.screen().contains("Kaydedilmemiş dosya var") && t.read("p/a.txt") == "eski\n");
    t.keys("right enter");
    t.until("kaydetmeden", |t| term(t).contains("Bitti ·"));
    assert!(!term(&t).contains("yeni eski") && t.a.terms.len() == 1);
    t.keys("f5 enter");
    t.until("kaydederek", |t| term(t).contains("yeni eski") && term(t).contains("Bitti ·"));
    assert_eq!(t.read("p/a.txt"), "yeni eski\n");
    // Vazgeçince ne kaydeder ne çalıştırır.
    t.text("x").keys("f5 esc");
    assert!(!t.a.is_running() && t.read("p/a.txt") == "yeni eski\n");
    t.keys("ctrl+z");
    // Başka komut seçmek, durdurmak ve hata kodu.
    t.a.run(Command::RunPick);
    t.text("make kal").keys("enter");
    t.until("başladı", |t| term(t).contains("basladi"));
    assert!(t.a.is_running() && last_line(&t).contains("■"));
    t.a.ask_quit();
    assert!(!t.a.quit && matches!(t.a.overlay, Some(Overlay::Confirm(_))));
    t.a.overlay = None;
    t.click_on("■");
    t.until("durdu", |t| !t.a.is_running());
    assert!(term(&t).contains("Hata kodu"), "{}", term(&t));
    t.a.run(Command::RunPick);
    t.draw();
    t.text("exit 7").keys("enter");
    t.until("hata", |t| term(t).contains("Hata kodu 7"));
    // Biten sekmede Enter yeniden çalıştırır; sekme kapanınca panel de kapanır.
    t.a.focus = Focus::Terminal;
    t.keys("enter");
    t.until("yeniden", |t| !t.a.is_running() && term(t).contains("Hata kodu 7"));
    t.a.act(Act::TermClose(0));
    assert!(t.a.terms.is_empty() && !t.a.term_open);
}

/// Dil paketi uygulanır, elle girilen program yolu hatırlanır.
#[cfg(unix)]
#[test]
fn language_pack_and_program_path() {
    let mut t = T::new(&[("x.blt", "tip A\n  islev b\n")], 140, 40);
    // Araç kendi betiğimiz: aldığı dosyanın adını yazar.
    let tool = t.path("benim balta.sh");
    std::fs::write(&tool, "#!/bin/sh\necho calisti: \"$1\"\n").unwrap();
    std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    t.a.run(Command::AddLanguage);
    t.text("Balta").keys("enter");
    let p = crate::packs::dir().join("balta.toml");
    assert_eq!(t.a.current_path().unwrap(), p.canonicalize().map(strip_unc).unwrap());
    let d = &mut t.a.current_doc().unwrap().d.buffer;
    d.reload("ad = \"Balta\"\nuzantilar = [\"blt\"]\nyorum = \";\"\ntanimlar = '^\\s*(islev|tip)\\s+(\\w+)'\n[[calistir]]\nkomut = \"{program} {dosya}\"\n");
    d.mark_unsaved();
    t.keys("ctrl+s");
    assert_eq!(t.a.packs.len(), 1, "{}", t.toast());
    // Yorum ve özet paketten gelir.
    t.a.open(&t.path("x.blt"), Some((0, 0)));
    t.keys("ctrl+k");
    let line = t.body().lines().next().unwrap().to_string();
    t.a.run(Command::ToggleComment);
    assert!(t.body().contains(";") || line.contains(';'), "{}", t.body());
    t.a.run(Command::ToggleComment);
    t.keys("ctrl+s alt+2");
    t.until("özet", |t| t.a.current_doc().is_some_and(|d| !d.outline.is_empty()));
    // Araç bulunamaz: yol sorulur, yanlış yol kabul edilmez, doğru yol hatırlanır.
    t.keys("esc f5");
    assert!(t.screen().contains("kurulu değil"), "{}", t.screen());
    t.keys("enter").text("/yok/boyle").keys("enter");
    assert!(t.toast().contains("Dosya bulunamadı") && t.a.terms.is_empty());
    t.keys("ctrl+a").text(&tool.display().to_string()).keys("enter");
    t.until("çalıştı", |t| {
        t.a.terms.first().is_some_and(|x| x.screen().contents().contains("calisti: "))
    });
    let s = State::load();
    assert_eq!(s.programs.values().next(), Some(&tool));
    assert_eq!(s.runs.values().next().unwrap().program.as_ref(), Some(&tool));
    // Bozuk paket bildirilir, açık dosyalar etkilenmez.
    std::fs::write(&p, "ad = 3\n").unwrap();
    t.a.reload_config();
    assert!(t.toast().contains("balta.toml") && t.a.packs.is_empty());
}

/// Boşluklu klasörde komut her sistemde çalışır.
#[test]
fn runs_on_every_system() {
    let mut t = T::new(&[("iki söz/a.txt", "x")], 120, 30);
    t.a.open(&t.path("iki söz/a.txt"), None);
    t.keys("f5").text("echo merhaba && exit 5").keys("enter");
    t.until("bitti", |t| {
        let s = t.a.terms.first().map(|x| x.screen().contents()).unwrap_or_default();
        s.contains("merhaba") && s.contains("Hata kodu 5")
    });
    assert!(!t.a.is_running() && t.a.terms.len() == 1);
}

/// Baytları dosyaya yazıp hex olarak açar.
fn hexed(name: &str, b: &[u8], w: u16, h: u16) -> T {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(name), b).unwrap();
    std::fs::write(dir.path().join("a.txt"), "metin\n").unwrap();
    let mut t = T::at(dir, w, h);
    t.a.open(&t.path(name), None);
    t.draw();
    t
}

/// Baytlar değiştirilir, geri alınır, aranır ve kaydedilir.
#[test]
fn hex_editing() {
    let body: Vec<u8> = (0..=255).cycle().take(4096).collect();
    let mut t = hexed("v.bin", &body, 130, 30);
    let raw = |t: &T| std::fs::read(t.path("v.bin")).unwrap();
    let scr = t.screen();
    assert!(
        scr.contains("00000000  00 01 02") && scr.contains("▦ v.bin") && scr.contains("4.0 KB"),
        "{scr}"
    );
    // Bayt yazılır, imleç ilerler, geri alınır ve yinelenir.
    t.text("ff");
    t.keys("tab").text("Z");
    assert!(
        t.screen().contains("00000000  ff 5a 02") && t.screen().contains("2 bayt değişti"),
        "{}",
        t.screen()
    );
    t.keys("ctrl+z ctrl+z");
    assert!(t.screen().contains("00000000  00 01 02") && !t.screen().contains("bayt değişti"));
    t.keys("ctrl+y");
    assert_eq!(raw(&t), body);
    // Kaydetmeden önce sorar; yalnızca değişen bayt yazılır.
    t.keys("ctrl+s");
    assert!(t.screen().contains("v.bin içinde 1 bayt değişecek"), "{}", t.screen());
    t.click_on("Yaz");
    assert!(raw(&t)[0] == 0xff && raw(&t)[1..] == body[1..]);
    t.settle();
    // Adrese gitme ve arama.
    t.keys("ctrl+l").text("0x7f0").keys("enter");
    assert!(t.screen().contains("Adres 0x7f0 (2032)"), "{}", t.screen());
    t.keys("ctrl+f").text("01 02 03").keys("enter");
    t.until("bulundu", |t| t.screen().contains("Adres 0x801 "));
    t.keys("f3");
    t.until("sonraki", |t| t.screen().contains("Adres 0x901 "));
    t.keys("shift+f3");
    t.until("önceki", |t| t.screen().contains("Adres 0x801 "));
    t.keys("ctrl+f").text("yok böyle").keys("enter");
    t.until("yok", |t| t.toast().contains("Bulunamadı"));
    // Fare: bayt ve karakter sütunu.
    t.keys("ctrl+home");
    let (x, y) = t.find("10 11 12 13");
    t.click(x + 3, y);
    assert!(t.screen().contains("Adres 0x11 "), "{}", t.screen());
    t.text("ab");
    // Dışarıdan değişen dosyada durur.
    std::fs::write(t.path("v.bin"), b"\0baska").unwrap();
    t.keys("ctrl+s");
    t.click_on("Yaz");
    assert!(t.screen().contains("başka bir program tarafından değiştirildi"), "{}", t.screen());
    assert_eq!(raw(&t), b"\0baska");
    t.click_on("Diskteki sürümü aç");
    assert!(t.screen().contains("00 62 61 73 6b 61") && !t.screen().contains("bayt değişti"));
    // Değişiklik yokken dışarıdaki yazım kendiliğinden görünür.
    t.settle();
    std::fs::write(t.path("v.bin"), b"\0yeni").unwrap();
    t.until("yenilendi", |t| t.screen().contains("00 79 65 6e 69"));
}

/// Kaydedilmemiş bayt kapatırken sorulur; hex sekmesi oturumda saklanır.
#[test]
fn hex_close_and_session() {
    let mut t = hexed("v.bin", b"\0\x01\x02\x03", 60, 24);
    // Dar pencerede satır 8 ya da 4 bayta iner.
    t.keys("down down end pagedown up").text("7");
    t.a.act(Act::HexMode(hexview::Mode::Bytes));
    assert_eq!(t.a.dirty_names(), ["v.bin"]);
    t.keys("ctrl+q");
    assert!(t.screen().contains("v.bin kaydedilmedi"), "{}", t.screen());
    t.click_on("Vazgeç");
    t.keys("ctrl+q");
    t.click_on("Kaydetmeden kapat");
    assert!(t.a.tab().is_none() || !matches!(t.a.tab(), Some(Tab::Hex(_))), "{}", t.screen());
    assert_eq!(std::fs::read(t.path("v.bin")).unwrap(), b"\0\x01\x02\x03");
    // Kaydedip kapatma.
    t.a.open(&t.path("v.bin"), None);
    t.draw();
    t.text("aa").keys("ctrl+q");
    t.click_on("Kaydet");
    assert_eq!(std::fs::read(t.path("v.bin")).unwrap(), b"\xaa\x01\x02\x03");
    assert!(!matches!(t.a.tab(), Some(Tab::Hex(_))));
    // Metin dosyası da hex açılır; oturumda sekme ve yer korunur.
    t.a.open(&t.path("a.txt"), None);
    t.a.run(Command::OpenHex);
    t.draw();
    t.keys("right right");
    assert!(t.screen().contains("6d 65 74 69"), "{}", t.screen());
    // Aynı dosya metin olarak da açıksa hex kaydı oraya yansır.
    t.text("4b").keys("ctrl+s");
    t.click_on("Yaz");
    t.until("metin yenilendi", |t| t.a.docs[0].d.buffer.text() == "meKin\n");
    t.keys("ctrl+home right right");
    let s = t.a.session();
    let mut u = T::new(&[], 100, 24);
    u.a.restore(&s);
    u.draw();
    assert!(u.screen().contains("Adres 0x2 "), "{}", u.screen());
    // Boş ve salt okunur dosya.
    std::fs::write(t.path("bos"), "").unwrap();
    t.a.open_hex(t.path("bos"));
    t.draw();
    t.text("41").keys("down end pagedown ctrl+end tab").text("x");
    assert!(t.screen().contains("Dosya boş"), "{}", t.screen());
    let p = t.path("v.bin");
    let mut m = std::fs::metadata(&p).unwrap().permissions();
    m.set_readonly(true);
    std::fs::set_permissions(&p, m.clone()).unwrap();
    // Kök kullanıcı salt okunur dosyaya da yazabilir.
    if std::fs::OpenOptions::new().write(true).open(&p).is_err() {
        t.a.open_hex(p.clone());
        t.draw();
        t.text("bb").keys("ctrl+s");
        t.click_on("Yaz");
        assert!(
            t.toast().contains("kaydedilemedi") && t.a.dirty_names() == ["v.bin"],
            "{}",
            t.toast()
        );
    }
    #[allow(clippy::permissions_set_readonly_false)]
    m.set_readonly(false);
    std::fs::set_permissions(&p, m).unwrap();
}

/// Metinler ve Bilgi listeleri açılır, satırları adrese götürür.
#[test]
fn hex_strings_and_info() {
    let exe = std::env::current_exe().unwrap();
    let mut b = std::fs::read(&exe).unwrap();
    // Aranan yazı dosyanın sonunda bir kez geçer.
    let at = b.len();
    b.extend(["\0benzersiz", " yazı\0"].concat().as_bytes());
    let mut t = hexed("prog", &b, 130, 30);
    t.click_on("Bilgi");
    t.until("bilgi", |t| t.screen().contains("Bölümler ("));
    assert!(t.screen().contains("Mimari: "), "{}", t.screen());
    t.text("text").keys("enter");
    assert!(
        t.screen().contains("Adres 0x") && !t.screen().contains("Adres 0x0 "),
        "{}",
        t.screen()
    );
    // Tarama sürerken panel değişse de iki liste de gelir.
    let mut t = hexed("prog", &b[at - 4000..], 130, 30);
    t.click_on("Metinler");
    t.click_on("Bilgi");
    t.until("tür", |t| t.screen().contains("Tür: tanınmadı"));
    t.click_on("Metinler");
    t.until("yazı", |t| !t.screen().contains("Taranıyor"));
    t.text("BENZERSİZ").keys("esc").text("benzersiz");
    let scr = t.screen();
    assert!(scr.contains("⌕ benzersiz") && scr.contains("benzersiz yazı"), "{scr}");
    t.click_on("benzersiz yazı");
    assert!(t.screen().contains(&format!("({})", 4001)), "{}", t.screen());
}

/// Çalıştırmanın yanındaki `▾` ve kısayollar.
#[test]
fn run_arrow_and_new_keys() {
    let mut t = T::new(&[("Makefile", "run:\n\t@echo a\nikinci:\n\t@echo b\n")], 120, 30);
    t.a.open(&t.path("Makefile"), None);
    t.draw();
    let (x, y) = t.find("▶ ▾");
    t.click(x + 2, y);
    assert!(t.screen().contains("make ikinci"), "{}", t.screen());
    t.keys("esc shift+f5");
    assert!(t.screen().contains("make ikinci"), "{}", t.screen());
    t.keys("esc");
    // Komut düğmesi, panel düğmesiyle aynı renktedir.
    let look = |t: &T, s: &str| {
        let (x, y) = t.find(s);
        let c = &t.term.backend().buffer()[(x, y)];
        (c.fg, c.bg)
    };
    assert_eq!(look(&t, ">_"), look(&t, "«"));
    // Alt çubuktaki düğmeler aynı zemindedir; farenin parlattığı düğme sayılmaz.
    t.a.mouse = None;
    t.draw();
    assert!(["▶", "▾   Terminal", "Terminal"].iter().all(|s| look(&t, s).1 == look(&t, ">_").1));
    // Kısayollar soldan sağa sıralıdır.
    for (i, p) in PANELS.iter().enumerate() {
        t.keys(&format!("alt+{}", i + 1));
        assert_eq!(t.a.panel, p.2);
    }
}

/// Yan menü yalnızca klavyeyle gezilir ve açık dosyayı değiştirmez.
#[test]
fn sidebar_by_keyboard() {
    let mut t = repo(&[("a.rs", "bir\n"), ("b.rs", "iki\n")], 120, 30);
    t.a.spaces = vec![
        (0, shell::name(&t.a.root), t.a.root.clone()),
        (7, "diger".into(), t.a.root.join("yok")),
    ];
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    // Tab bütün panelleri dolaşıp başa döner.
    t.keys("alt+1");
    let mut seen = vec![t.a.panel];
    while seen.len() < 20 {
        t.keys("tab");
        if t.a.panel == Panel::Files {
            break;
        }
        if seen.last() != Some(&t.a.panel) {
            seen.push(t.a.panel);
        }
    }
    assert_eq!(seen, PANELS.map(|p| p.2));
    t.keys("shift+tab");
    assert_eq!(t.a.panel, Panel::Debug);
    // Düzenleme tuşları dosyaya gitmez.
    t.keys("tab backspace ctrl+k alt+up shift+down esc");
    assert_eq!(t.body(), "bir\n");
    // Ağacın üstünde çalışma alanları seçilir.
    t.keys("home up");
    assert_eq!(t.a.space_sel, Some((2, 0)));
    t.keys("enter");
    assert_eq!(t.a.request.take(), Some(SpaceReq::Switch(7)));
    t.keys("up right right");
    assert_eq!(t.a.space_sel, Some((1, 2)));
    t.keys("left enter");
    assert!(t.a.overlay.is_some(), "{}", t.screen());
    t.keys("esc down down");
    assert_eq!(t.a.space_sel, None);
    // Sağ tık menüsü klavyeyle açılır.
    t.keys("shift+f10");
    assert!(matches!(t.a.overlay, Some(Overlay::Pick(_))), "{}", t.screen());
    t.keys("esc");
    // Satırdaki düğmeye sağ okla girilir.
    std::fs::write(t.path("b.rs"), "üç\n").unwrap();
    t.keys("alt+4");
    t.until("değişen", |t| t.screen().contains("Değişen (1)"));
    // Dal, düğmeler, "Değişen" başlığı.
    t.keys("home down down");
    let s = t.a.lists[&Panel::Git].sel;
    assert!(!t.a.rows(Panel::Git)[s].right.is_empty());
    t.keys("right enter");
    t.until("hazır", |t| t.a.git.as_ref().unwrap().entries[0].staged());
    t.keys("esc esc");
    assert_eq!(t.a.focus, Focus::Editor);
}

/// Python sürümü durum satırında görünür, ortam oluşturulur, seçilir ve çalıştırmada kullanılır.
#[test]
fn python_environments() {
    let have = crate::python::installed(&crate::run::Env::system(), &crate::config::home());
    if !have.iter().any(|p| p.env.is_none() && p.version.starts_with("3.")) {
        return;
    }
    let files = [
        ("a.py", "import sys\nprint('ortam', sys.prefix != sys.base_prefix)\n"),
        ("requirements.txt", ""),
    ];
    let mut t = T::new(&files, 140, 30);
    t.a.open(&t.path("a.py"), None);
    t.draw();
    t.until("sürüm", |t| {
        t.draw();
        last_line(t).contains("Python 3.")
    });
    t.a.run(Command::PythonEnv);
    t.within(30, "liste", |t| t.a.overlay.is_some());
    t.draw();
    t.text("Sanal ortam ol").keys("enter");
    // Birden çok sürüm kuruluysa önce hangisi olduğu sorulur.
    if matches!(t.a.overlay, Some(Overlay::Pick(_))) {
        t.keys("enter");
    }
    assert!(t.screen().contains(".venv"), "{}", t.screen());
    t.keys("enter");
    // pip'in kurulması yavaş bilgisayarda uzun sürer.
    t.within(90, "oluştu", |t| {
        t.a.python_chosen().is_some() || t.toast().contains("oluşturulamadı")
    });
    if t.a.python_chosen().is_none() {
        // Debian ve Ubuntu'da `venv` ayrı pakettir.
        return assert!(t.toast().contains("venv"), "{}", t.toast());
    }
    t.draw();
    assert!(t.screen().contains("requirements.txt içindeki"), "{}", t.screen());
    t.keys("esc");
    t.until("etiket", |t| {
        t.draw();
        last_line(t).contains("(.venv)")
    });
    let vars = t.a.python_vars();
    assert!(vars.iter().any(|v| v.0 == "VIRTUAL_ENV") && vars.iter().any(|v| v.0 == "PATH"));
    t.keys("f5 enter");
    t.until("çalıştı", |t| {
        let s = t.a.terms.first().map(|x| x.screen().contents()).unwrap_or_default();
        s.contains("ortam True")
    });
    // Seçim kaldırılınca bulunan ortam, güvenilmeyen klasörde terminale karışmaz.
    t.a.act(Act::PythonSet(None));
    assert!(t.a.python_path().is_some() && t.a.python_vars().is_empty());
}

/// Vim kipleri arayüzle birlikte: durum satırı, arama, `:` komutları, pano ve yont tuşları.
#[test]
fn vim_mode() {
    let files = [("a.rs", "fn a() {\n    bir(iki);\n    iki();\n}\n"), ("b.txt", "b\n")];
    let mut t = T::new(&files, 120, 30);
    t.a.open(&t.path("a.rs"), None);
    t.draw();
    // Kapalıyken tuşlar yazıdır.
    assert!(!last_line(&t).contains("NORMAL") && !t.a.block_cursor());
    t.a.run(Command::VimMode);
    t.draw();
    assert!(last_line(&t).contains("NORMAL") && t.a.block_cursor());
    t.text("2d");
    assert!(last_line(&t).contains(" 2d "), "{}", last_line(&t));
    t.text("d");
    assert_eq!(t.body(), "    iki();\n}\n");
    t.text("u");
    assert!(t.body().starts_with("fn a() {\n    bir"));
    // Yazarken yont'un parantez kapatması sürer, Esc tek adımda Normal'e döner.
    t.text("jwi");
    assert!(last_line(&t).contains("INSERT") && !t.a.block_cursor());
    t.text("yeni_");
    t.keys("esc");
    assert!(t.body().contains("    yeni_bir(iki);") && last_line(&t).contains("NORMAL"));
    t.text("u");
    assert!(t.body().contains("    bir(iki);"));
    // Arama: Enter metne döner, n ve N gezer, * sözcüğü arar.
    let at = |t: &mut T| {
        let b = &t.a.current_doc().unwrap().d.buffer;
        assert!(!b.has_selection());
        b.line_col(b.primary().head)
    };
    t.text("gg/iki").keys("enter");
    assert_eq!(at(&mut t), (1, 8));
    t.text("n");
    assert_eq!(at(&mut t), (2, 4));
    t.text("nN");
    assert_eq!(at(&mut t), (2, 4));
    t.keys("esc").text("n");
    assert_eq!(at(&mut t), (1, 8));
    t.text("gg?iki").keys("enter");
    assert_eq!(at(&mut t), (2, 4));
    t.text("n");
    assert_eq!(at(&mut t), (1, 8));
    t.keys("esc").text("*");
    assert_eq!(at(&mut t), (2, 4));
    t.keys("esc");
    // Kopyalanan metin panoya gider, panodan yapıştırılır.
    t.text("yiw");
    assert_eq!(t.a.clip.get(), "iki");
    t.a.copy("dış");
    t.text("P");
    assert!(t.body().contains("    dışiki();"), "{}", t.body());
    t.text("u");
    // Yorum, girinti ve değiştirme.
    t.text("gcc");
    assert!(t.body().contains("    // iki();"), "{}", t.body());
    t.text("u:%s/iki/üç/g").keys("enter");
    assert!(t.body().contains("bir(üç)") && t.body().contains("üç();"), "{}", t.body());
    t.text("u");
    assert!(t.body().contains("bir(iki)"));
    t.text("ggVG>");
    assert!(t.body().starts_with("    fn a() {\n        bir"), "{}", t.body());
    t.text("u:3").keys("enter");
    assert_eq!(at(&mut t).0, 2);
    // yont tuşları ve dosya komutları.
    t.text("x").keys("ctrl+s");
    assert_eq!(t.read("a.rs"), t.body());
    t.text(":w kopya.rs").keys("enter");
    assert!(t.path("kopya.rs").is_file());
    t.text(":w b.txt").keys("enter");
    assert!(t.read("b.txt") == "b\n" && t.toast().contains("b.txt"), "{}", t.toast());
    t.text(":e b.txt").keys("enter");
    assert!(t.a.current_path().unwrap().ends_with("b.txt"));
    t.text("xZQ");
    assert!(t.read("b.txt") == "b\n" && !t.a.current_path().unwrap().ends_with("b.txt"));
    t.text(":olmayan").keys("enter");
    assert!(t.toast().contains("olmayan"));
    // Yan menüde j ve k gezer.
    t.keys("alt+1 home");
    let s = t.a.lists[&Panel::Files].sel;
    t.text("jjk");
    assert_eq!(t.a.lists[&Panel::Files].sel, s + 1);
    t.keys("esc").text(":q!").keys("enter").text(":q").keys("enter");
    t.a.run(Command::VimMode);
    assert!(!t.a.vim_on());
}

/// Fareyle seçim Vim'in Visual kipine geçirir; ayar dosyası menüdeki seçimin önüne geçer.
#[test]
fn vim_with_mouse_and_settings() {
    let mut t = T::new(&[("a.txt", "bir iki üç\n")], 100, 30);
    let p = crate::config::config_path();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "vim = true").unwrap();
    t.a.reload_config();
    t.a.open(&t.path("a.txt"), None);
    t.draw();
    let (x, y) = t.find("iki");
    t.click(x, y);
    t.mouse(MouseEventKind::Down(MouseButton::Left), x, y, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Drag(MouseButton::Left), x + 3, y, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Up(MouseButton::Left), x + 3, y, KeyModifiers::NONE);
    t.text("d");
    assert_eq!(t.body(), "bir  üç\n");
    std::fs::write(&p, "vim = false").unwrap();
    t.a.reload_config();
    assert!(!t.a.vim_on());
}

/// Sürüm düğmesine basınca yalnızca düğme değişir; alt çubuğun geri kalanı aynı kalır.
#[test]
fn python_button_leaves_bar_alone() {
    let mut t = T::new(&[("a.py", "x = 1\n")], 140, 30);
    t.a.open(&t.path("a.py"), None);
    t.a.pythons = vec![crate::python::Python {
        path: t.path("yok"),
        version: "3.1".into(),
        env: None,
        missing: None,
    }];
    t.settle();
    let act = Hit::Act(Act::Cmd(Command::PythonEnv));
    let button = t.a.hits.iter().find(|h| h.1 == act).unwrap().0;
    let bar = |t: &T| -> Vec<_> {
        let b = t.term.backend().buffer();
        (0..140)
            .filter(|x| !(button.x..button.right()).contains(x))
            .map(|x| b[(x, 29)].clone())
            .collect()
    };
    // Tıklama alanı yazının kendisi kadardır.
    let row: String = (button.x..button.right())
        .map(|x| t.term.backend().buffer()[(x, 29)].symbol().to_string())
        .collect();
    assert!(row.trim().starts_with("Python") && button.height == 1 && button.width < 40, "{row}");
    let before = bar(&t);
    t.click(button.x + 1, button.y);
    assert_eq!(bar(&t), before);
}

/// `.venv` kendiliğinden bulunur; terminal için bir kez sorulur ve yanıt hatırlanır.
#[test]
fn venv_is_found_and_offered() {
    let exe = if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" };
    let (py, cfg) = (format!("arka/.venv/{exe}"), "version = 3.12.4\n");
    let mut t = T::new(&[(&py, ""), ("arka/.venv/pyvenv.cfg", cfg), ("a.py", "x = 1\n")], 140, 30);
    let root = t.a.root.clone();
    t.a.state.update(|s| {
        s.trusted.remove(&root);
    });
    t.a.cfg.servers.insert("py".into(), vec!["olmayan-sunucu".into()]);
    t.a.open(&t.path("a.py"), None);
    t.a.overlay = None;
    t.until("etiket", |t| {
        t.draw();
        last_line(t).contains("Python 3.12.4 (.venv)")
    });
    t.a.cfg.shell = cfg!(unix).then(|| "/bin/sh".into());
    // Hayır: terminal ortam olmadan açılır, bir daha sorulmaz.
    t.keys("alt+t");
    assert!(t.screen().contains(".venv bulundu") && t.a.terms.is_empty(), "{}", t.screen());
    t.keys("right enter");
    assert!(t.a.terms.len() == 1 && t.a.python_vars().is_empty());
    t.a.new_terminal(None);
    assert!(t.a.terms.len() == 2 && t.a.overlay.is_none());
    // Kullan: seçilir ve terminale eklenir.
    t.a.state.update(|s| s.pythons_declined.clear());
    t.a.new_terminal(None);
    t.keys("enter");
    assert!(t.a.terms.len() == 3 && t.a.python_chosen().is_some_and(|p| p.ends_with(exe)));
    assert!(t.a.python_vars().iter().any(|v| v.0 == "VIRTUAL_ENV"));
}

/// Tema ve dil yönetimi: ekleme, canlı düzenleme, bozuk dosya, silme.
#[test]
fn manage_themes_and_languages() {
    let mut t = T::new(&[("a.txt", "x\n")], 120, 30);
    t.keys("alt+m");
    t.click_on("Temalar, diller ve notlar");
    assert!(t.screen().contains("+ Yeni tema…") && t.screen().contains("+ Yeni dil"));
    t.keys("enter").text("Gece Mavisi").keys("enter");
    // Yeni tema açık temanın kopyasıdır, seçilir ve düzenlemeye açılır.
    assert_eq!((t.a.theme.id, t.a.theme.name), ("gece-mavisi", "Gece Mavisi"));
    assert_eq!(t.a.theme.bg, crate::theme::DARK.bg);
    let p = t.a.current_path().unwrap();
    assert!(p.ends_with("themes/gece-mavisi.toml"));
    let edit = |t: &mut T, from: &str, to: &str| {
        let s = t.body().replace(from, to);
        let d = t.a.current_doc().unwrap();
        d.d.buffer.reload(&s);
        d.d.buffer.mark_unsaved();
        t.keys("ctrl+s");
    };
    edit(&mut t, "bg = \"#24273a\"", "bg = \"#102030\"");
    let bg = ratatui::style::Color::Rgb(0x10, 0x20, 0x30);
    assert_eq!(t.a.theme.bg, bg);
    // Yarım kalan düzenleme ekranı bozmaz, nedenini söyler.
    edit(&mut t, "#102030", "#1020");
    assert!(t.a.theme.bg == bg && t.toast().contains("#rrggbb"), "{}", t.toast());
    t.a.run(Command::Manage);
    t.draw();
    assert!(t.screen().contains("Tema · Gece Mavisi") && t.screen().contains("⚠ okunamıyor"));
    t.keys("esc");
    edit(&mut t, "\"#1020\"", "\"#102030\"");
    t.a.run(Command::AddLanguage);
    t.text("Balta").keys("enter");
    t.a.run(Command::Manage);
    t.draw();
    let s = t.screen();
    assert!(s.contains("Dil · Balta") && s.contains("gece-mavisi.toml · kullanımda"), "{s}");
    // Delete ve menüdeki Sil aynı soruyu sorar.
    t.text("Gece").keys("delete");
    assert!(t.screen().contains("çöp kutusuna"), "{}", t.screen());
    t.keys("esc");
    t.a.run(Command::Manage);
    t.text("Gece").keys("enter");
    assert!(t.screen().contains("Düzenle") && t.screen().contains("Sil…"), "{}", t.screen());
    t.keys("esc");
    // Dosya silinince ayardaki temaya dönülür.
    std::fs::remove_file(&p).unwrap();
    t.a.reload_config();
    assert!(t.a.theme == crate::theme::DARK && t.a.state.theme.is_none());
}

/// Proje çubuğu: oturum düğmesi, yeni dosya ve klasör, hepsini kapatma, dar panel.
#[test]
fn project_bar() {
    let files = [("src/iç/a.rs", ""), ("src/b.rs", ""), ("c.txt", "")];
    let mut t = T::new(&files, 120, 30);
    let bar = |t: &T| t.screen().lines().nth(2).unwrap().to_string();
    assert!(bar(&t).contains("+Oturum") && bar(&t).contains(" +▫  +▸  ○  −  ⌕ │"), "{}", bar(&t));
    t.click_on("+Oturum");
    assert!(t.screen().contains("Oturumu kaydet") || t.screen().contains("Oturumun adı"));
    t.keys("esc");
    t.a.session = Some("taş ev".into());
    t.draw();
    assert!(bar(&t).contains("◈ taş ev") && !last_line(&t).contains("taş ev"));
    // Seçili klasörün içine ekler.
    t.click_on("src");
    // Bir genişlikteki simgelerin tıklama alanı da tam simge kadardır.
    let area = |t: &mut T, s: &str| {
        let (x, y) = t.find(s);
        t.a.hit(x, y).unwrap().0
    };
    assert_eq!((area(&mut t, "○").width, area(&mut t, "−").width), (3, 3));
    let (x, y) = t.find("+▫");
    t.click(x, y);
    assert!(t.screen().contains("Yeni dosya · src/"), "{}", t.screen());
    t.text("yeni.rs").keys("enter");
    assert!(t.path("src/yeni.rs").is_file());
    // Fare düğmenin üstündeyken ne yaptığı yazar.
    let (x, y) = t.find("−");
    t.mouse(MouseEventKind::Moved, x, y, KeyModifiers::NONE);
    assert!(last_line(&t).contains("Tüm klasörleri kapat"), "{}", last_line(&t));
    assert!(t.screen().contains("b.rs"));
    t.click(x, y);
    assert!(!t.screen().contains("b.rs") && t.screen().contains("▸ src"), "{}", t.screen());
    // Klavyeyle de ulaşılır.
    t.keys("alt+1 home up right right");
    assert_eq!(t.a.space_sel, Some((0, 2)));
    t.keys("enter").text("kls").keys("enter");
    assert!(t.path("src/kls").is_dir() || t.path("kls").is_dir());
    // Gizliler düğmesi seçimi hatırlar.
    std::fs::create_dir(t.path(".gizli")).unwrap();
    t.a.tree.refresh();
    t.draw();
    assert!(!t.screen().contains(".gizli"));
    t.click_on_exact("○");
    assert!(t.screen().contains(".gizli") && t.screen().contains("●"), "{}", t.screen());
    assert!(State::load().show_hidden);
    t.click_on_exact("●");
    assert!(!t.screen().contains(".gizli"));
    // Dar panelde hiçbir düğme kaybolmaz.
    t.a.state.sidebar_width = Some(22);
    t.draw();
    assert!(bar(&t).contains(" +▫  +▸  ○  −  ⌕ "), "{}", bar(&t));
}

/// Python'u silinmiş ortam durum satırında uyarıyla durur, listede nedeni yazar ve onarılır.
#[cfg(unix)]
#[test]
fn broken_venv_in_menu() {
    let mut t = T::new(&[("a.py", "x = 1\n"), (".venv/pyvenv.cfg", "version = 3.0.9\n")], 140, 30);
    std::fs::create_dir(t.path(".venv/bin")).unwrap();
    std::os::unix::fs::symlink("/yok/python3.0", t.path(".venv/bin/python")).unwrap();
    t.a.open(&t.path("a.py"), None);
    t.until("uyarı", |t| {
        t.draw();
        last_line(t).contains("⚠ Python 3.0.9 (.venv)")
    });
    // Bozuk ortam çalıştırmada ve terminalde kullanılmaz.
    assert!(t.a.python_path().is_none() && t.a.python_vars().is_empty());
    t.a.run(Command::PythonEnv);
    t.within(30, "liste", |t| t.a.overlay.is_some());
    t.draw();
    assert!(t.screen().contains("bozuk: /yok/python3.0 yok"), "{}", t.screen());
    t.keys("enter");
    // 3.0 kurulu olamaz: ne gerektiği yazar, yeni ortam yolu açık kalır.
    let s = t.screen();
    assert!(s.contains("Python 3.0 kurulmalı") && s.contains("Sanal ortam oluştur"), "{s}");
}

/// Hata ayıklanan satır ve breakpoint'ler; ekranda beklenen yazı görünene kadar bekler.
fn stopped_at(t: &mut T, line: usize) {
    // Derleme ile oturumun açılması arasında kısa bir boşluk olur; uzunu oturumun bittiğini gösterir.
    let idle = std::cell::Cell::new(0);
    t.within(60, &format!("{line}. satırda durma"), |t| {
        let at = t.a.debug_stopped() && {
            let p = t.a.current_path().unwrap();
            t.a.debug_signs(&p).contains(&(line - 1, 2))
        };
        let on = t.a.debugging() || t.a.is_running() || at;
        idle.set(if on { 0 } else { idle.get() + 1 });
        assert!(idle.get() < 60, "oturum bitti: {}\n{}", t.toast(), t.screen());
        at
    });
}

/// Panelde yazı görünene kadar bekler.
fn shows(t: &mut T, s: &str) {
    t.within(20, s, |t| {
        t.draw();
        t.screen().contains(s)
    });
}

/// Breakpoint'ler: tıklama, F9, metinle kayma, saklama ve sürükleyerek satır seçimi.
#[test]
fn breakpoints() {
    let mut t = T::new(&[("a.py", "a = 1\nb = 2\nc = 3\nd = 4\n"), ("n.md", "x\ny\n")], 120, 30);
    let p = t.path("a.py");
    t.a.open(&p, None);
    t.draw();
    let (x, y) = t.find("b = 2");
    t.click(x - 3, y);
    assert_eq!(t.a.debug_signs(&p), [(1, 0)]);
    assert!(t.screen().lines().nth(y as usize).unwrap().contains("● 2"), "{}", t.screen());
    assert!(!t.a.current_doc().unwrap().d.buffer.has_selection());
    // Üstüne satır eklenince satırıyla kayar; satır silinince gider.
    t.keys("ctrl+home").text("\n\n");
    assert_eq!(t.a.debug_signs(&p), [(3, 0)]);
    t.keys("down down f9");
    assert_eq!(t.a.debug_signs(&p), [(3, 0), (4, 0)]);
    // Satır silinince altındaki yerine geçer; aradan silinenler gider.
    t.keys("up ctrl+k");
    assert_eq!(t.a.debug_signs(&p), [(3, 0)]);
    t.a.toggle_breakpoint(&p, 1);
    t.keys("ctrl+home shift+down shift+down shift+down delete");
    assert_eq!(t.a.debug_signs(&p), [(0, 0)]);
    t.keys("ctrl+z");
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&p, 3);
    t.keys("ctrl+s");
    assert_eq!(State::load().breakpoints[&p].iter().copied().collect::<Vec<_>>(), [3]);
    // Panelde listelenir, Delete kaldırır.
    t.keys("alt+8");
    shows(&mut t, "a.py:4");
    t.keys("end delete");
    assert!(t.a.breakpoints.is_empty() && State::load().breakpoints.is_empty());
    // Sürüklemek satır seçer.
    t.keys("esc");
    let (x, y) = t.find("c = 3");
    t.mouse(MouseEventKind::Down(MouseButton::Left), x - 3, y, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Drag(MouseButton::Left), x - 3, y + 1, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Up(MouseButton::Left), x - 3, y + 1, KeyModifiers::NONE);
    assert!(t.a.current_doc().unwrap().d.buffer.selected_text().unwrap().starts_with("c = 3\nd"));
    assert!(t.a.breakpoints.is_empty());
    // Hata ayıklanamayan dosyada numara satır seçer.
    t.a.open(&t.path("n.md"), None);
    t.draw();
    t.keys("f9");
    assert!(t.toast().contains("ayıklanamıyor") && t.a.breakpoints.is_empty());
}

/// C programı gerçek gdb ile: durma, adım, içine girme, değişkenler, bitiş.
#[cfg(target_os = "linux")]
#[test]
fn debug_c_program() {
    let env = crate::run::Env::system();
    let src = "#include <stdio.h>\nstruct P { int x, y; };\nstatic int kare(int n) {\n    int r = n * n;\n    return r;\n}\nint main(void) {\n    struct P p = {3, 4};\n    int t = kare(p.x);\n    t += p.y;\n    printf(\"sonuc %d\\n\", t);\n    return 0;\n}\n";
    let mut t = T::new(&[("a.c", src)], 140, 40);
    t.a.open(&t.path("a.c"), None);
    t.draw();
    let probe = crate::debug::Plan {
        dir: t.a.root.clone(),
        kind: crate::debug::Kind::Native {
            build: String::new(),
            find: crate::debug::Find::Path("x".into()),
            args: Vec::new(),
        },
    };
    let ready =
        crate::debug::native(&probe, Path::new("x"), None, &env).is_ok_and(|l| l.name == "gdb");
    if !ready || env.which("cc").is_none() {
        return;
    }
    let p = t.path("a.c");
    t.a.toggle_breakpoint(&p, 8);
    let side = (t.a.panel, t.a.side());
    t.keys("ctrl+f5");
    stopped_at(&mut t, 9);
    assert!(t.a.panel == Panel::Debug && t.a.focus == Focus::Editor);
    // Yapının içi açılır; sonraki duruşlarda açık kalır.
    shows(&mut t, "▸ p");
    t.click_on("▸ p");
    shows(&mut t, "y = 4");
    t.keys("f11");
    stopped_at(&mut t, 4);
    shows(&mut t, "n = 3");
    assert!(t.screen().contains("kare") && t.screen().contains("main"), "{}", t.screen());
    t.keys("shift+f11");
    stopped_at(&mut t, 9);
    t.keys("f10");
    stopped_at(&mut t, 10);
    t.keys("f10");
    stopped_at(&mut t, 11);
    shows(&mut t, "t = 13");
    shows(&mut t, "y = 4");
    // Açıklama göster, sözcüğün değerini yazar.
    t.a.goto_line(11, 27);
    t.keys("alt+h");
    t.within(10, "değer", |t| t.a.hover.as_ref().is_some_and(|h| h.contains(&"13".into())));
    t.keys("esc f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    t.within(10, "çıktı", |t| t.a.terms.last().unwrap().screen().contents().contains("Bitti"));
    let out = t.a.terms.last().unwrap().screen().contents();
    assert!(out.contains("sonuc 13"), "{out}");
    // Fazladan basılan F10 yont'u kapatmaz; panel eski hâline döner.
    t.keys("f10");
    assert!(!t.a.quit && t.a.overlay.is_none());
    assert_eq!((t.a.panel, t.a.side()), side);
    // Dar pencerede panel kodu örteceği için kendiliğinden açık kalmaz; kısayolla açılır.
    t.settle();
    t.a.handle(Msg::Input(Event::Resize(64, 44)));
    t.term.backend_mut().resize(64, 44);
    t.keys("ctrl+f5");
    stopped_at(&mut t, 9);
    t.draw();
    assert!(t.screen().contains("▶ 9"), "{}", t.screen());
    t.keys("alt+8");
    shows(&mut t, "▸ p");
    t.keys("esc shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
    t.a.handle(Msg::Input(Event::Resize(140, 40)));
    t.term.backend_mut().resize(140, 40);
    // Yorum satırındaki breakpoint, programın gerçekten duracağı satıra geçer ve öyle saklanır.
    t.settle();
    let d = t.a.current_doc().unwrap();
    d.d.buffer.reload(&src.replace("    t += p.y;", "    // yorum\n    t += p.y;"));
    d.d.buffer.mark_unsaved();
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&p, 9);
    t.keys("ctrl+s ctrl+f5");
    stopped_at(&mut t, 11);
    assert_eq!(State::load().breakpoints[&p].iter().copied().collect::<Vec<_>>(), [10]);
    t.keys("shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
    // Sonsuz döngü durdurulur.
    t.settle();
    t.a.breakpoints.clear();
    let d = t.a.current_doc().unwrap();
    d.d.buffer.reload(&src.replace("t += p.y;", "for (;;) t = p.y;"));
    d.d.buffer.mark_unsaved();
    t.keys("ctrl+s ctrl+f5");
    t.keys("alt+8");
    shows(&mut t, "Çalışıyor");
    t.settle();
    t.keys("f5");
    t.within(20, "duraklama", |t| t.a.debug_stopped());
    t.keys("shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
}

/// Python gerçek `debugpy` ile: indirme sorusu, terminalde girdi, değişkenler, hatada durma.
/// İnternetten indirdiği için elle çalıştırılır: `cargo test --lib debug_python -- --ignored`.
#[test]
#[ignore]
fn debug_python_program() {
    let src = "def topla(v):\n    s = 0\n    for x in v:\n        s += x\n    return s\n\nad = input('ad? ')\nd = {'a': [1, 2], 'ad': ad}\nprint('sonuc', topla([1, 2, 3]), d['ad'])\nprint(d['yok'])\n";
    let mut t = T::new(&[("iki söz/a.py", src)], 140, 40);
    let p = t.path("iki söz/a.py");
    t.a.open(&p, None);
    t.draw();
    t.a.toggle_breakpoint(&p, 3);
    t.keys("ctrl+f5");
    t.within(20, "indirme sorusu", |t| t.a.overlay.is_some());
    t.draw();
    assert!(t.screen().contains("debugpy") && t.screen().contains("PyPI"), "{}", t.screen());
    t.keys("enter");
    t.within(90, "soru", |t| {
        t.a.terms.first().is_some_and(|x| x.screen().contents().contains("ad?"))
    });
    // Girdi programın terminaline yazılır.
    t.a.focus = Focus::Terminal;
    t.text("Ayşe").keys("enter");
    stopped_at(&mut t, 4);
    shows(&mut t, "s = 0");
    assert!(t.screen().contains("topla  a.py:4"), "{}", t.screen());
    t.a.breakpoints.clear();
    t.keys("f10");
    stopped_at(&mut t, 3);
    t.a.act(Act::Breakpoint(p.clone(), 9));
    t.keys("f5");
    stopped_at(&mut t, 10);
    shows(&mut t, "▸ d");
    t.click_on("▸ d");
    shows(&mut t, "'Ayşe'");
    assert!(t.a.terms[0].screen().contents().contains("sonuc 6 Ayşe"));
    // Boş satıra konan breakpoint kodlu satıra geçer.
    t.a.act(Act::Breakpoint(p.clone(), 5));
    t.within(10, "kayma", |t| !t.a.breakpoints[&p].contains(&5));
    // Yakalanmayan hatada durur ve nedenini yazar.
    t.keys("f5");
    shows(&mut t, "KeyError: 'yok'");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    t.within(20, "çıktı", |t| {
        t.a.terms.first().unwrap().screen().contents().contains("Hata kodu")
    });
}

/// Rust programı: derleme terminalde görünür, `Vec` okunur gösterilir. Uzun sürdüğü için elle çalıştırılır.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn debug_rust_program() {
    let toml = "[package]\nname = \"ana\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    let src = "fn main() {\n    let v = vec![1, 2, 3];\n    let s = String::from(\"merhaba\");\n    let t: i32 = v.iter().sum();\n    println!(\"{t} {s}\");\n}\n";
    let mut t = T::new(&[("Cargo.toml", toml), ("src/main.rs", src)], 140, 40);
    let p = t.path("src/main.rs");
    t.a.open(&p, None);
    t.draw();
    t.a.toggle_breakpoint(&p, 3);
    t.keys("ctrl+f5");
    stopped_at(&mut t, 4);
    shows(&mut t, "size=3");
    shows(&mut t, "\"merhaba\"");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    // Derlenmeyen kodda oturum başlamaz, hata terminalde durur.
    let d = t.a.current_doc().unwrap();
    d.d.buffer.reload("fn main() { bozuk }\n");
    d.d.buffer.mark_unsaved();
    t.keys("ctrl+s ctrl+f5");
    t.within(40, "derleme hatası", |t| {
        t.a.terms.last().is_some_and(|x| x.screen().contents().contains("Hata kodu"))
    });
    assert!(!t.a.debugging() && !t.a.is_running());
}

/// Godot projesi: penceresiz düzenleyiciyle başlar, GDScript değişkenleri okunur. Godot kurulu olan
/// bilgisayarda elle çalıştırılır.
#[test]
#[ignore]
fn debug_godot_project() {
    let _one = GODOT.lock().unwrap_or_else(|e| e.into_inner());
    // Kullanıcının düzenleyicisi önce başka bir projede, sonra bu projede açık.
    godot_flow(false);
    godot_flow(true);
}

/// Godot oturumunun tamamı; `same` ise açık olan düzenleyici de bu projededir ve o kullanılır.
fn godot_flow(same: bool) {
    let project = "config_version=5\n[application]\nconfig/name=\"t\"\nrun/main_scene=\"res://m.tscn\"\nconfig/features=PackedStringArray(\"4.7\")\n[rendering]\nrenderer/rendering_method=\"gl_compatibility\"\n";
    let scene = "[gd_scene load_steps=2 format=3]\n[ext_resource type=\"Script\" path=\"res://m.gd\" id=\"1\"]\n[node name=\"M\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";
    let src = "extends Node\nvar can = 7\nfunc kare(n):\n\tvar r = n * n\n\treturn r\nfunc _ready():\n\tvar x = 41\n\tvar l = [1, 2]\n\tx += kare(3)\n\tprint(\"sonuc \", x, l)\n\tawait get_tree().create_timer(0.3).timeout\n\tget_tree().quit()\n";
    let files = [("project.godot", project), ("m.tscn", scene), ("m.gd", src)];
    let mut t = T::new(&files, 140, 40);
    let p = t.path("m.gd");
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("project.godot"), project).unwrap();
    let godot = crate::run::Env::system().from_menu("godot").pop().unwrap();
    let port = crate::godot::DAP_PORT;
    let busy = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
    assert!(!busy(), "{port} kapısını kullanan bir Godot açık");
    let mut c = std::process::Command::new(godot);
    c.args(["--headless", "-e", "--dap-port", &port.to_string(), "--lsp-port", "16005", "--path"]);
    for k in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        c.env(k, other.path().join(k));
    }
    let null = std::process::Stdio::null;
    let at = if same { t.a.root.as_path() } else { other.path() };
    let mut editor = c.arg(at).stdout(null()).stderr(null()).spawn().unwrap();
    t.within(20, "öteki düzenleyici", |_| busy());
    t.a.open(&p, None);
    t.draw();
    t.a.toggle_breakpoint(&p, 8);
    t.keys("shift+f5").text("Hata ayıkla");
    t.keys("enter");
    stopped_at(&mut t, 9);
    shows(&mut t, "x = 41");
    shows(&mut t, "can = 7");
    t.keys("f11");
    stopped_at(&mut t, 4);
    shows(&mut t, "n = 3");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    let out = t.a.terms.last().unwrap().screen().contents();
    let running = editor.try_wait().unwrap().is_none();
    let _ = editor.kill();
    let _ = editor.wait();
    assert!(out.contains("sonuc 50") && running, "{out}");
}

/// İndirme sorulunca onaylar; araç önceden indirilmişse soru gelmez.
fn accept_download(t: &mut T) {
    t.within(20, "indirme sorusu ya da başlangıç", |t| {
        t.a.overlay.is_some() || t.a.debugging() || t.a.is_running()
    });
    if t.a.overlay.is_some() {
        t.draw();
        assert!(t.screen().contains("GitHub"), "{}", t.screen());
        t.keys("enter");
        assert!(t.a.overlay.is_none());
        t.within(60, "indirme", |t| {
            assert!(t.a.overlay.is_none(), "{}", t.screen());
            t.a.debugging() || t.a.is_running()
        });
    }
}

/// TypeScript gerçek js-debug ile: girdi, yerel değişkenler, hatada durma, çıkış kodu; npm betiği ve
/// alt süreç. İndirdiği için elle çalıştırılır.
#[test]
#[ignore]
fn debug_typescript_program() {
    let src = "function topla(v: number[]): number {\n    let s = 0;\n    for (const x of v) s += x;\n    return s;\n}\nconst kutu: { ad: string } = { ad: \"taş\" };\nconsole.log(\"sonuc\", topla([1, 2, 3]), kutu.ad);\nthrow new Error(\"bilerek\");\n";
    let main = "const { fork } = require('child_process');\nfork(__dirname + '/alt.js').on('exit', (k) => {\n    console.log('alt bitti', k);\n});\n";
    let child = "const sayi = 42, $ret1 = 7;\nconsole.log('altta', sayi, $ret1);\n";
    let files = [
        ("tek/a.ts", src),
        ("npm/package.json", "{\"scripts\": {\"start\": \"node ana.js\"}}"),
        ("npm/ana.js", main),
        ("npm/alt.js", child),
    ];
    let mut t = T::new(&files, 140, 40);
    let p = t.path("tek/a.ts");
    t.a.open(&p, None);
    t.draw();
    t.a.toggle_breakpoint(&p, 3);
    t.keys("ctrl+f5");
    accept_download(&mut t);
    stopped_at(&mut t, 4);
    shows(&mut t, "s = 6");
    assert!(t.screen().contains("topla"), "{}", t.screen());
    t.keys("f5");
    shows(&mut t, "Error: bilerek");
    stopped_at(&mut t, 8);
    let out = t.a.terms[0].screen().contents();
    assert!(out.contains("sonuc 6 taş"), "{out}");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    t.within(10, "çıktı", |t| t.a.terms[0].screen().contents().contains("Hata kodu 1"));
    // npm betiği: hem programda hem başlattığı alt süreçte durur.
    let (ana, alt) = (t.path("npm/ana.js"), t.path("npm/alt.js"));
    t.a.open(&ana, None);
    t.settle();
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&ana, 2);
    t.a.toggle_breakpoint(&alt, 1);
    t.keys("shift+f5").text("Hata ayıkla · npm");
    t.keys("enter");
    t.within(30, "alt süreç", |t| {
        t.a.debug_stopped() && !t.a.debug_signs(&alt).iter().all(|s| s.1 != 2)
    });
    shows(&mut t, "sayi = 42");
    shows(&mut t, "$ret1 = 7");
    t.keys("f5");
    t.within(20, "ana süreç", |t| t.a.debug_signs(&ana).contains(&(2, 2)));
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    t.within(10, "çıktı", |t| t.a.terms.last().unwrap().screen().contents().contains("Bitti"));
    // Derlenmiş TypeScript: breakpoint kaynakta, çalışan dosya `dist` içindedir.
    let dir = t.path("derli");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("package.json"), "{\"scripts\": {\"start\": \"node dist/a.js\"}}")
        .unwrap();
    std::fs::create_dir_all(dir.join("dist")).unwrap();
    let p = dir.join("src/a.ts");
    let source = "interface A {\n    b: number;\n}\nconst a: A = { b: 7 };\nconsole.log(a.b);\n";
    let map =
        "{\"version\":3,\"sources\":[\"../src/a.ts\"],\"names\":[],\"mappings\":\";AAGA;AACA\"}";
    let js =
        "\"use strict\";\nconst a = { b: 7 };\nconsole.log(a.b);\n//# sourceMappingURL=a.js.map\n";
    std::fs::write(&p, source).unwrap();
    std::fs::write(dir.join("dist/a.js"), js).unwrap();
    std::fs::write(dir.join("dist/a.js.map"), map).unwrap();
    t.a.breakpoints.clear();
    t.a.open(&p, None);
    t.a.toggle_breakpoint(&p, 4);
    t.keys("shift+f5").text("Hata ayıkla · npm");
    t.keys("enter");
    t.within(30, "kaynakta durma", |t| t.a.debug_signs(&p).contains(&(4, 2)));
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    // Sonsuz döngü duraklatılır ve durdurulur.
    t.a.breakpoints.clear();
    let p = t.path("tek/b.js");
    std::fs::write(&p, "let n = 0;\nsetInterval(() => {\n    n++;\n}, 5);\n").unwrap();
    t.a.open(&p, None);
    t.keys("ctrl+f5 alt+8");
    shows(&mut t, "Çalışıyor");
    t.settle();
    t.keys("f5");
    t.within(20, "duraklama", |t| t.a.debug_stopped());
    t.keys("shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
}

/// C# gerçek netcoredbg ile: tek dosya, girdi, adım, hata; proje ve başlatma profili. Elle çalıştırılır.
#[test]
#[ignore]
fn debug_csharp_program() {
    let src = "using System.Collections.Generic;\nint Topla(List<int> v) {\n    int s = 0;\n    foreach (var x in v) s += x;\n    return s;\n}\nvar ad = Console.ReadLine();\nvar toplam = Topla([1, 2, 3]);\nConsole.WriteLine($\"sonuc {toplam} {ad}\");\nthrow new InvalidOperationException(\"bilerek\");\n";
    let project = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework><ImplicitUsings>enable</ImplicitUsings></PropertyGroup></Project>";
    let profile = "{\"profiles\": {\"a\": {\"commandName\": \"Project\", \"environmentVariables\": {\"TAS\": \"mermer\"}}}}";
    let files = [
        ("tek/a.cs", src),
        ("proje/P.csproj", project),
        (
            "proje/Program.cs",
            "var t = Environment.GetEnvironmentVariable(\"TAS\");\nConsole.WriteLine(t);\n",
        ),
        ("proje/Properties/launchSettings.json", profile),
    ];
    let mut t = T::new(&files, 140, 40);
    let p = t.path("tek/a.cs");
    t.a.open(&p, None);
    t.draw();
    t.a.toggle_breakpoint(&p, 4);
    t.keys("ctrl+f5");
    accept_download(&mut t);
    t.within(60, "derleme", |t| t.a.debugging());
    t.settle();
    t.a.focus = Focus::Terminal;
    t.text("Ayşe").keys("enter");
    stopped_at(&mut t, 5);
    shows(&mut t, "s = 6");
    assert!(t.screen().contains("a.cs:8"), "{}", t.screen());
    t.keys("shift+f11");
    t.within(20, "dışarı", |t| t.a.debug_signs(&p).contains(&(7, 2)));
    t.keys("f5");
    shows(&mut t, "bilerek");
    stopped_at(&mut t, 10);
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    let out = t.a.terms.last().unwrap().screen().contents();
    assert!(out.contains("sonuc 6 Ayşe") && out.contains("Hata kodu"), "{out}");
    let p = t.path("proje/Program.cs");
    t.a.open(&p, None);
    t.a.toggle_breakpoint(&p, 1);
    t.keys("ctrl+f5");
    t.within(60, "derleme", |t| t.a.debugging());
    stopped_at(&mut t, 2);
    shows(&mut t, "\"mermer\"");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
}

/// Bu bilgisayarda derleyicisi, öykünücüsü ve gdb'si bulunan işlemci mi.
#[cfg(target_os = "linux")]
fn asm_ready(id: &str) -> bool {
    let env = crate::run::Env::system();
    let a = crate::asm::by_id(id).unwrap();
    let r = a.recipe("s", ".globl _start\n_start:\n", &env);
    let cmd = format!("{} && {}", r.build, r.run);
    let ok = env.which(&r.tool).is_some() && crate::asm::missing(&cmd, &env).is_none();
    ok && env.which("gdb").is_some()
}

/// x86 assembly gerçek gdb ile: yazmaçlar, tek komut adım, değer değiştirme, yığın, makine kodu.
#[cfg(target_os = "linux")]
#[test]
fn debug_nasm_program() {
    let env = crate::run::Env::system();
    if !asm_ready("x86-64") || env.which("nasm").is_none() || cfg!(not(target_arch = "x86_64")) {
        return;
    }
    let src = "global _start\nsection .text\nkare:\n    imul rdi, rdi\n    ret\n_start:\n    mov rdi, 3\n    push rdi\n    call kare\n    add rdi, 3\n    mov rax, 60\n    syscall\n";
    let mut t = T::new(&[("a.asm", src)], 140, 44);
    let p = t.path("a.asm");
    t.a.open(&p, None);
    t.draw();
    // İşlemci durum çubuğunda yazar; F5 derleyip çalıştırır.
    assert!(last_line(&t).contains("x86 64"), "{}", last_line(&t));
    t.keys("f5 enter");
    t.within(20, "çalışma", |t| {
        t.a.terms.last().is_some_and(|x| x.screen().contents().contains("Hata kodu 12"))
    });
    t.a.toggle_breakpoint(&p, 6);
    t.keys("ctrl+f5");
    stopped_at(&mut t, 7);
    shows(&mut t, "Yazmaçlar");
    t.keys("f11");
    stopped_at(&mut t, 8);
    shows(&mut t, "rdi    0x3");
    t.keys("f11");
    stopped_at(&mut t, 9);
    // F10 çağrıyı tek adımda geçer.
    t.keys("f10");
    stopped_at(&mut t, 10);
    shows(&mut t, "rdi    0x9");
    t.a.act(Act::DebugReg("rdi".into()));
    t.keys("ctrl+a").text("0x20").keys("enter");
    shows(&mut t, "rdi    0x20");
    t.a.act(Act::DebugReg("rdi".into()));
    t.keys("ctrl+a").text("5; shell id").keys("enter");
    assert!(t.toast().contains("sayı"), "{}", t.toast());
    // Makine kodu görünümü: adres breakpoint'i ve komut komut ilerleme.
    t.keys("esc");
    t.a.run(Command::MachineCode);
    shows(&mut t, "syscall");
    assert!(t.screen().contains("▶ 0x"), "{}", t.screen());
    t.within(10, "yığın", |t| {
        t.a.debug_rows()
            .iter()
            .any(|r| r.left.iter().map(|x| x.0.as_str()).collect::<String>().contains("+0   0x3"))
    });
    let pc = t.a.debug.session.as_ref().unwrap().machine.pc.clone();
    t.keys("f11");
    t.within(10, "komut adımı", |t| {
        let d = t.a.debug.session.as_ref().unwrap();
        t.a.debug_stopped() && d.machine.pc != pc
    });
    t.settle();
    assert!(t.a.code_focused());
    t.keys("down f9");
    shows(&mut t, "● 0x");
    t.keys("f5");
    t.within(20, "adreste durma", |t| t.a.debug_stopped());
    shows(&mut t, "rax    0x3c");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    assert!(!t.a.panes[0].tabs.iter().any(|x| matches!(x, Tab::View(_))));
    t.within(10, "sonuç", |t| t.a.terms[0].screen().contents().contains("Hata kodu 35"));
}

/// Satır bilgisi olmayan FASM programı makine kodunda gezilir.
#[cfg(target_os = "linux")]
#[test]
fn debug_fasm_program() {
    if !asm_ready("x86-64") || crate::run::Env::system().which("fasm").is_none() {
        return;
    }
    let src = "format ELF64 executable 3\nentry a\nsegment readable executable\na:\n    mov edi, 5\n    add edi, 7\n    mov eax, 60\n    syscall\n";
    let mut t = T::new(&[("f.asm", src)], 140, 44);
    t.a.open(&t.path("f.asm"), None);
    t.draw();
    t.keys("ctrl+f5");
    t.within(20, "başta durma", |t| t.a.debug_stopped());
    shows(&mut t, "$0x7,%edi");
    t.keys("f11");
    t.within(10, "adım", |t| t.a.debug_stopped());
    shows(&mut t, "rdi    0x5");
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
}

/// Tablodaki her işlemcide oturum: breakpoint'te durma, yazmaç, tek komut, çıkış kodu. Aracı olmayan
/// işlemci atlanır.
#[cfg(target_os = "linux")]
#[test]
fn debug_every_processor() {
    for (id, body) in crate::asm::tests::PROGRAMS {
        if !asm_ready(id) {
            eprintln!("{id}: araçları yok");
            continue;
        }
        let mut t = T::new(&[("a.s", &crate::asm::tests::program(body))], 140, 60);
        let p = t.path("a.s");
        t.a.open(&p, None);
        t.a.asm_set(id.to_string());
        t.a.toggle_breakpoint(&p, 4);
        t.keys("ctrl+f5");
        stopped_at(&mut t, 5);
        t.within(10, id, |t| {
            t.draw();
            t.screen().contains("Yazmaçlar") && t.screen().contains("0x")
        });
        t.keys("f11");
        stopped_at(&mut t, 6);
        t.within(10, &format!("{id}: 12"), |t| {
            t.draw();
            let s = t.screen();
            s.contains("0xc ") || s.contains("0x0000000c") || s.contains("000000000c")
        });
        t.keys("f5");
        t.within(20, "bitiş", |t| !t.a.debugging());
        t.within(10, "sonuç", |t| t.a.terms[0].screen().contents().contains("Hata kodu 12"));
    }
}

/// Kart öykünücüsündeki Cortex-M ve AVR programları; sonsuz döngü duraklatılır ve durdurulur.
#[cfg(target_os = "linux")]
#[test]
fn debug_boards() {
    let arm = ".syntax unified\n.cpu cortex-m3\n.thumb\n.section .vectors,\"a\"\n.word 0x20001000\n.word _start\n.text\n.thumb_func\n.globl _start\n_start:\n    movs r4, #5\n    adds r4, #7\nson:\n    b son\n";
    let avr =
        ".globl _start\n.text\n_start:\n    ldi r16, 5\n    subi r16, -7\nson:\n    rjmp son\n";
    for (id, src, line, reg) in [("cortex-m", arm, 12, "r4     0x5"), ("avr", avr, 5, "r16    0x5")]
    {
        if !asm_ready(id) {
            eprintln!("{id}: araçları yok");
            continue;
        }
        let mut t = T::new(&[("a.s", src)], 140, 60);
        let p = t.path("a.s");
        t.a.open(&p, None);
        t.draw();
        assert_eq!(t.a.asm_seen()[0].id, id);
        t.a.toggle_breakpoint(&p, line - 1);
        t.keys("ctrl+f5");
        stopped_at(&mut t, line);
        shows(&mut t, reg);
        t.keys("f5");
        shows(&mut t, "Çalışıyor");
        t.settle();
        t.keys("f5");
        t.within(20, "duraklama", |t| t.a.debug_stopped());
        t.keys("shift+f5");
        t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
    }
}

/// Makefile projesi: assembly ve C dosyası, kendi işlemcimizde ve öykünücüde.
#[cfg(target_os = "linux")]
#[test]
fn debug_makefile_project() {
    if !asm_ready("riscv64") || crate::run::Env::system().which("make").is_none() {
        return;
    }
    let make = "prog: a.s\n\tclang --target=riscv64 -march=rv64gc -g -c a.s -o a.o && ld.lld a.o -o prog\n";
    let src =
        ".globl _start\n_start:\n    li a0, 5\n    addi a0, a0, 7\n    li a7, 93\n    ecall\n";
    let c = "int main(void) {\n    int t = 5;\n    t += 7;\n    return t;\n}\n";
    let files = [
        ("rv/Makefile", make),
        ("rv/a.s", src),
        ("c/Makefile", "prog: a.c\n\tcc -g a.c -o prog\n"),
        ("c/a.c", c),
    ];
    let mut t = T::new(&files, 140, 50);
    // Klasördeki ilgisiz ve daha yeni bir program başlatılmaz.
    let other = t.path("c/baska");
    std::fs::copy("/bin/true", &other).unwrap();
    let soon = std::time::SystemTime::now() - Duration::from_secs(5);
    std::fs::File::options().write(true).open(&other).unwrap().set_modified(soon).unwrap();
    for (f, line, want) in [("rv/a.s", 4, "0x5"), ("c/a.c", 3, "t = 5")] {
        let p = t.path(f);
        t.a.open(&p, None);
        t.a.breakpoints.clear();
        t.a.toggle_breakpoint(&p, line - 1);
        t.keys("shift+f5").text("Hata ayıkla · make");
        t.keys("enter");
        stopped_at(&mut t, line);
        shows(&mut t, want);
        t.keys("f5");
        t.within(20, "bitiş", |t| !t.a.debugging());
        t.within(10, "sonuç", |t| {
            t.a.terms.last().unwrap().screen().contents().contains("Hata kodu 12")
        });
    }
}

/// Seri monitör gerçek `pio` ile, sanal bir seri kapıda: karttan gelen görünür, yazılan karta gider.
#[cfg(target_os = "linux")]
#[test]
fn serial_monitor() {
    use std::io::{Read, Write};
    if crate::run::Env::system().which("pio").is_none() {
        return;
    }
    let board =
        portable_pty::native_pty_system().openpty(portable_pty::PtySize::default()).unwrap();
    let port = board.master.tty_name().unwrap().to_string_lossy().into_owned();
    let mut t = T::new(
        &[("platformio.ini", "[env:uno]\nmonitor_speed = 57600\n"), ("src/a.cpp", "")],
        120,
        30,
    );
    t.a.open(&t.path("src/a.cpp"), None);
    t.a.act(Act::SerialPort(port.clone()));
    t.draw();
    // Projede yazan hız başta durur.
    assert!(t.screen().contains("platformio.ini"), "{}", t.screen());
    t.keys("enter");
    assert_eq!(State::load().serial, Some((port.clone(), 57600)));
    t.within(20, "bağlantı", |t| t.a.terms[0].screen().contents().contains("Quit"));
    let mut w = board.master.take_writer().unwrap();
    w.write_all(b"sicaklik 21\r\n").unwrap();
    t.within(10, "karttan gelen", |t| t.a.terms[0].screen().contents().contains("sicaklik 21"));
    let mut r = board.master.try_clone_reader().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0u8; 64];
        while let Ok(n) = r.read(&mut b) {
            if n == 0 || tx.send(b[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    t.text("led").keys("enter");
    let end = Instant::now() + Duration::from_secs(10);
    let mut got = Vec::new();
    while !String::from_utf8_lossy(&got).contains("led") {
        assert!(Instant::now() < end, "karta gitmedi: {got:?}");
        got.extend(rx.recv_timeout(Duration::from_millis(100)).unwrap_or_default());
        t.settle();
    }
    // Takılı kapı yükleme komutuna eklenir; yeni çalıştırma monitörü kapatıp kapıyı boşaltır.
    assert_eq!(t.a.serial_target(), format!(" -p {port}"));
    let old = t.a.terms[0].id;
    let dir = t.a.root.clone();
    t.a.run_start("true", &dir);
    assert!(t.a.terms.iter().all(|x| x.id != old));
    drop(board.slave);
}

/// Hatırlanan komut yalnızca uyduğu dosyada kullanılır; Makefile'ın bilmediği assembly dosyasında
/// kendi seçenekleri başa gelir.
#[test]
fn remembered_command_fits_file() {
    let files = [
        ("Makefile", "all:\n\ttrue\n"),
        ("a.s", ".globl _start\n_start:\n    ecall\n"),
        ("b.py", "print(1)\n"),
    ];
    let mut t = T::new(&files, 120, 30);
    t.a.open(&t.path("a.s"), None);
    let list = t.a.run_find().unwrap();
    assert!(list.choices[0].label.starts_with("RISC-V"), "{:?}", list.choices[0]);
    let c = &list.choices[0];
    let s = run::Saved { cmd: c.cmd.clone(), tool: c.tool.clone(), ..Default::default() };
    assert!(t.a.run_fits(&list, &s));
    t.a.open(&t.path("b.py"), None);
    let list = t.a.run_find().unwrap();
    assert!(!t.a.run_fits(&list, &s));
    let py = list.choices.iter().find(|c| c.tool == "python").unwrap();
    let s = run::Saved { cmd: py.cmd.clone(), tool: py.tool.clone(), ..Default::default() };
    assert!(t.a.run_fits(&list, &s));
}

/// Hatırlatma notu: imleçteki sözcük, sayfalar, süzme, ekleme, kopyalama, sürüm, düzenleme.
#[test]
fn quick_notes() {
    let files = [
        ("a.asm", "section .text\n_start:\n    mov rdi, 5\n    syscall\n"),
        ("b.rs", "fn main() {}\n"),
        ("Cargo.toml", "[package]\nname = \"a\"\nrust-version = \"1.70\"\n"),
        ("c.txt", "x\n"),
    ];
    let mut t = T::new(&files, 100, 28);
    t.a.open(&t.path("a.asm"), None);
    t.a.goto_line(3, 9);
    let body = t.body();
    t.keys("shift+f1");
    t.draw();
    let s = t.screen();
    assert!(s.contains("Assembly x86 64 · Yazmaçlar") && s.contains("1/5"), "{s}");
    // İmleç `rdi` üstündeyken onun satırı seçilidir.
    let code = |t: &mut T| {
        t.keys("enter");
        t.a.clip.get()
    };
    assert_eq!(code(&mut t), "rdi");
    // Sağ ok sayfa çevirir, yazmak bütün sayfalarda süzer, Esc önce süzgeci siler.
    t.keys("shift+f1 right");
    t.draw();
    assert!(t.screen().contains("2/5"));
    t.text("kalan");
    t.draw();
    assert!(t.screen().contains("⌕ kalan") && t.screen().contains("idiv rcx"), "{}", t.screen());
    t.keys("tab");
    assert!(t.a.overlay.is_none() && t.body().contains("idiv rcx"));
    t.keys("ctrl+z");
    assert_eq!(t.body(), body);
    t.keys("shift+f1").text("yokboyle");
    t.draw();
    assert!(t.screen().contains("Notlarda yok"));
    t.keys("enter esc");
    assert!(t.a.overlay.is_some());
    t.keys("esc");
    assert!(t.a.overlay.is_none());
    // Fareyle satır seçilir, tekerlek kaydırır, dışına basınca kapanır.
    t.keys("shift+f1");
    t.draw();
    t.click_on("rbx");
    assert!(t.a.overlay.is_some());
    assert_eq!(code(&mut t), "rbx");
    // Projenin sürümü başlıkta yazar.
    t.a.open(&t.path("b.rs"), None);
    t.keys("alt+q left");
    t.draw();
    assert!(t.screen().contains("Rust 1.70") && t.screen().contains("1.86+"), "{}", t.screen());
    // Düzenlenen gömülü not kullanıcının klasörüne kopyalanır ve öne geçer.
    t.keys("f2");
    let p = t.a.current_path().unwrap();
    let own = crate::app::strip_unc(crate::notes::dir().canonicalize().unwrap());
    assert!(p.starts_with(own) && p.ends_with("rust.md"));
    t.keys("ctrl+a").text("# Benim").keys("enter").text("kendi notum").keys("ctrl+s");
    t.a.open(&t.path("b.rs"), None);
    t.keys("shift+f1");
    t.draw();
    assert!(t.screen().contains("kendi notum"), "{}", t.screen());
    // Delete yont'un notuna dönmeyi sorar; aynı not yönetim listesindedir.
    assert!(t.screen().contains("Del ilk hâli"), "{}", t.screen());
    t.keys("delete");
    assert!(t.screen().contains("yont'un kendi notu geri gelir"), "{}", t.screen());
    t.keys("esc");
    t.a.run(Command::Manage);
    t.text("rust");
    assert!(t.screen().contains("rust.md · yont'un notunun yerine"), "{}", t.screen());
    t.keys("enter");
    assert!(t.screen().contains("Notu göster") && t.screen().contains("Yont'un notuna dön"));
    t.keys("esc");
    std::fs::remove_file(&p).unwrap();
    t.a.open(&t.path("b.rs"), None);
    t.keys("shift+f1");
    assert!(!t.screen().contains("kendi notum") && !t.screen().contains(" Del "));
    t.keys("esc");
    // Yeni not açık dosyanın türüne bağlanır; gömülü notu gizlemez, silinince geri gelen yoktur.
    t.a.run(Command::AddNote);
    t.text("Rust").keys("enter");
    let p = t.a.current_path().unwrap();
    assert!(p.ends_with("rust-2.md") && t.body().contains("for: [rs]"), "{}", t.body());
    t.a.open(&t.path("b.rs"), None);
    t.keys("shift+f1").text("açıklaması");
    assert!(t.screen().contains("örnek") && t.screen().contains("Del sil"), "{}", t.screen());
    t.keys("delete");
    assert!(t.screen().contains("çöp kutusuna") && !t.screen().contains("geri gelir"));
    t.keys("esc");
    std::fs::remove_file(&p).unwrap();
    // Notu olmayan dosyada bütün notlar listelenir.
    t.a.open(&t.path("c.txt"), None);
    t.keys("shift+f1").text("git");
    t.keys("enter");
    t.draw();
    assert!(t.screen().contains("Git · Her gün"), "{}", t.screen());
    // Dar ve kısa pencerede taşmaz, seçim görünür kalır.
    t.keys("esc");
    t.term.backend_mut().resize(40, 12);
    t.a.handle(Msg::Input(Event::Resize(40, 12)));
    t.a.open(&t.path("a.asm"), None);
    t.keys("shift+f1 end down down down down down down down down down down down down");
    t.draw();
    assert!(t.screen().contains("xmm0–7"), "{}", t.screen());
}

/// Go programı kurulu derleyiciyle: durma, dilimin öğeleri, metin, adım, girdi ve çıkış kodu.
#[cfg(target_os = "linux")]
#[test]
fn debug_go_program() {
    let env = crate::run::Env::system();
    if env.which("go").is_none() || env.which("gdb").is_none() {
        return;
    }
    let src = "package main\n\nimport (\n\t\"fmt\"\n\t\"os\"\n)\n\ntype Tas struct {\n\tAd  string\n\tBoy int\n}\n\nfunc topla(v []int, t Tas) int {\n\ts := t.Boy\n\tfor _, x := range v {\n\t\ts += x\n\t}\n\treturn s\n}\n\nfunc main() {\n\tvar ad string\n\tfmt.Scanln(&ad)\n\tn := topla([]int{10, 20, 30}, Tas{ad, 3})\n\tfmt.Println(\"sonuc\", n, ad)\n\tos.Exit(n - 60)\n}\n";
    let files =
        [("tek/a.go", src), ("proje/go.mod", "module deneme\n\ngo 1.18\n"), ("proje/main.go", src)];
    let mut t = T::new(&files, 140, 44);
    for f in ["tek/a.go", "proje/main.go"] {
        let p = t.path(f);
        t.a.open(&p, None);
        t.a.breakpoints.clear();
        t.a.toggle_breakpoint(&p, 17);
        t.keys("ctrl+f5");
        t.within(60, "oturum", |t| t.a.debugging());
        t.settle();
        t.a.focus = Focus::Terminal;
        t.text("mermer").keys("enter");
        stopped_at(&mut t, 18);
        shows(&mut t, "s = 63");
        assert!(!t.screen().contains("$ret"), "{}", t.screen());
        t.click_on("▸ v");
        shows(&mut t, "[1] = 20");
        t.click_on("▸ t");
        shows(&mut t, "\"mermer\"");
        t.keys("f5");
        t.within(20, "bitiş", |t| !t.a.debugging());
        t.within(10, "sonuç", |t| {
            let s = t.a.terms.last().unwrap().screen().contents();
            s.contains("sonuc 63 mermer") && s.contains("Hata kodu 3")
        });
    }
}

/// Tamamlama menüsü: sunucusu olmayan dilde kurma önerisi, elle kurulan araçta komut, boşta kapanma.
#[cfg(unix)]
#[test]
fn completion_server_menu() {
    use std::os::unix::fs::PermissionsExt;
    let mut t = T::new(&[("a.sh", "echo a\n"), ("b.lua", "x = 1\n"), ("c.txt", "")], 120, 30);
    let missing = crate::run::Env::system().which("bash-language-server").is_none();
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    t.a.open(&t.path("a.sh"), None);
    t.draw();
    if missing {
        // Dosya açılınca kutu çıkmaz; durum çubuğundaki dil adına basınca seçenekler gelir.
        assert!(t.a.overlay.is_none());
        t.click_on("Bourne Again Shell");
        t.draw();
        let s = t.screen();
        assert!(s.contains("Tamamlamayı kur: bash-language-server") && s.contains("18 MB"), "{s}");
        t.keys("enter");
        t.draw();
        let s = t.screen();
        assert!(s.contains("indirilsin mi?") && s.contains("npm · MIT"), "{s}");
        t.keys("esc");
        assert!(t.a.overlay.is_none() && t.a.installing.is_empty());
    }
    // Projenin kendi kopyası kendiliğinden kullanılır; dosya kapanınca süresi dolunca kapanır.
    let own = t.path("node_modules/.bin/bash-language-server");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o755)).unwrap();
    t.a.server_restart();
    assert_eq!(t.a.lsp.len(), 1);
    t.a.run(Command::Server);
    t.draw();
    assert!(t.screen().contains("projenin kendi kopyası"), "{}", t.screen());
    t.keys("esc");
    // Açık dosyası olan sunucuyu yalnızca uzun süre dokunulmaması kapatır.
    let far = Instant::now() + Duration::from_secs(300);
    assert!(t.a.server_deadline().is_some_and(|d| d > far));
    let id = t.a.current().unwrap();
    t.a.lsp.values_mut().for_each(|c| c.close(&own));
    let p = t.path("a.sh");
    t.a.lsp.values_mut().for_each(|c| c.close(&p));
    let _ = id;
    t.a.server_tick();
    assert!(t.a.server_deadline().is_some() && t.a.lsp.len() == 1);
    t.a.lsp.values_mut().for_each(|c| c.age(Duration::from_secs(181)));
    t.a.server_tick();
    assert!(t.a.lsp.is_empty());
    // Bilinen sunucusu olmayan dosyada açıklama yazar.
    t.a.open(&t.path("c.txt"), None);
    t.a.run(Command::Server);
    assert!(t.a.overlay.is_none() && t.toast().contains("sunucu"), "{}", t.toast());
}

/// Bash sunucusunun gerçekten indirilmesi, tamamlaması, tanıma gitmesi ve kaldırılması. İnternet
/// ister; elle çalıştırılır.
#[test]
#[ignore]
fn install_bash_server() {
    let src = "selamla() { echo \"a $1\"; }\nselamla dunya\nselam\n";
    let mut t = T::new(&[("a.sh", src)], 120, 30);
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    t.a.open(&t.path("a.sh"), None);
    t.a.run(Command::Server);
    t.keys("enter enter");
    t.within(60, "kurulum", |t| t.a.client().is_some_and(|c| c.ready));
    assert!(crate::servers::downloads().len() == 1);
    // Sunucu dosyayı okuyana kadar tamamlama boş dönebilir.
    t.a.goto_line(3, 6);
    t.within(20, "tamamlama", |t| {
        t.keys("ctrl+space");
        t.settle();
        t.a.completion.as_ref().is_some_and(|c| c.items.iter().any(|i| i.label == "selamla"))
    });
    t.keys("esc");
    t.a.goto_line(2, 3);
    t.keys("f12");
    t.within(10, "tanım", |t| {
        let b = &t.a.current_doc().unwrap().d.buffer;
        b.line_col(b.primary().head).0 == 0
    });
    t.a.run(Command::Tools);
    t.draw();
    assert!(t.screen().contains("bash-language-server-5.8.1"), "{}", t.screen());
    t.keys("enter enter");
    assert!(crate::servers::downloads().is_empty() && t.a.lsp.is_empty(), "{}", t.toast());
}

/// Bir sunucu denemesi: dosya, beklenen hatanın bir parçası, tamamlama yeri ve beklenen öneri.
#[cfg(unix)]
type ServerCase = (&'static str, &'static str, (usize, usize), &'static str);

/// Dosyaların sunucusunu menüden kurar, hatasını ve önerisini bekler.
#[cfg(unix)]
fn install_servers(files: &[(&str, &str)], cases: &[ServerCase]) -> T {
    // Şema kalıpları adı noktayla başlayan klasörleri atlar; geçici klasöre düz ad verilir.
    let dir = tempfile::Builder::new().prefix("yont").tempdir().unwrap();
    for (f, s) in files {
        std::fs::write(dir.path().join(f), s).unwrap();
    }
    let mut t = T::at(dir, 120, 40);
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    for &(f, problem, at, want) in cases {
        let p = t.path(f);
        t.a.open(&p, None);
        if t.a.client().is_none() {
            t.a.run(Command::Server);
            t.keys("enter enter");
            t.within(90, &format!("{f}: kurulum"), |t| t.a.client().is_some_and(|c| c.ready));
        }
        t.within(30, &format!("{f}: {problem}"), |t| {
            t.a.problems.get(&p).is_some_and(|v| v.iter().any(|d| d.message.contains(problem)))
        });
        // Engellenen şema dosyada uyarı çıkarmaz.
        assert!(!t.a.problems[&p].iter().any(|d| d.message.contains("load schema")));
        if want.is_empty() {
            continue;
        }
        t.a.goto_line(at.0, at.1);
        t.within(20, &format!("{f}: {want}"), |t| {
            t.keys("ctrl+space");
            t.settle();
            let hit = |c: &Completion| c.items.iter().any(|i| i.label == want);
            t.a.completion.as_ref().is_some_and(hit)
        });
        t.keys("esc");
    }
    t
}

/// İndirilenler yüzlerce MB tutar; geçici klasörde bırakılmaz.
#[cfg(unix)]
fn remove_servers(t: &mut T) {
    t.a.lsp.clear();
    for d in crate::servers::downloads() {
        crate::servers::remove(&d).unwrap();
    }
}

/// npm'den gelen sunucular gerçekten kurulur, hata gösterir ve tamamlar. İnternet ister.
#[cfg(unix)]
#[test]
#[ignore]
fn install_npm_servers() {
    let files = [
        ("a.py", "import os\nos.pa\n"),
        ("a.ts", "const t: string = 5;\nconst tas = { boy: 1 };\ntas.\n"),
        ("package.json", "{\"dependencies\": {\"lodash\": \"*\"}}\n"),
        ("b.js", "const _ = require('lodash');\n"),
        ("a.html", "<h1>a</h1>\n<style>.a { col }</style>\n<\n"),
        ("a.css", ".b { color: re }\n.a { col }\n"),
        ("a.json", "{\"$schema\": \"https://json.schemastore.org/package\", \"x\": 1,}\n"),
        ("a.yaml", "a: 1\n b: 2\n"),
        ("docker-compose.yml", "\n"),
    ];
    let cases = [
        ("a.py", "not a known attribute", (2, 6), "path"),
        ("a.ts", "not assignable", (3, 5), "boy"),
        ("a.html", "colon expected", (3, 2), "div"),
        ("a.css", "colon expected", (1, 15), "red"),
        ("a.json", "Trailing comma", (1, 1), ""),
        ("a.yaml", "mapping", (1, 1), ""),
    ];
    let mut t = install_servers(&files, &cases);
    t.a.open(&t.path("b.js"), None);
    t.settle();
    // HTML, CSS ve JSON aynı paketi paylaşır.
    assert_eq!(crate::servers::downloads().len(), 4);
    // Şemalar açılınca docker-compose alanları önerilir.
    t.a.open(&t.path("docker-compose.yml"), None);
    if std::env::var_os("YONT_TEST_OFFLINE").is_none() {
        t.a.act(Act::Schemas(true));
        t.within(40, "şema", |t| {
            t.keys("ctrl+space");
            t.settle();
            let hit = |c: &Completion| c.items.iter().any(|i| i.label == "services");
            t.a.completion.as_ref().is_some_and(hit)
        });
    }
    remove_servers(&mut t);
}

/// Yayın sayfasından ve rubygems.org'dan gelen sunucular: Zig, PHP, Ruby. İnternet ister.
#[cfg(unix)]
#[test]
#[ignore]
fn install_other_servers() {
    let files = [
        ("a.zig", "const std = @import(\"std\");\nfn f() void {\n    std.debug.pr\n}\n"),
        ("a.php", "<?php\nclass Tas { public int $boy = 1; }\n$t = new Tas();\n$t->\nfoo(;\n"),
        ("a.rb", "class Tas\n  def kes(a)\n    a\n  end\nend\nTas.new.k\ndef x(\n"),
    ];
    let cases = [
        ("a.zig", "expected ';'", (3, 17), "print"),
        ("a.php", "syntax error", (4, 5), "boy"),
        ("a.rb", "expected a `)`", (6, 10), "kes"),
    ];
    let mut t = install_servers(&files, &cases);
    assert_eq!(crate::servers::downloads().len(), 3);
    // Ruby sunucusu projeye klasör açmaz.
    assert!(!t.path(".ruby-lsp").exists() && !t.path("Gemfile.lock").exists());
    remove_servers(&mut t);
}

/// Hata ayıklanan programa girdi yazar, breakpoint'te değerleri denetler, programı bitirir.
#[cfg(unix)]
fn input_flow(t: &mut T, file: &str, line: usize, values: &[&str], end: &[&str]) {
    let p = t.path(file);
    t.a.open(&p, None);
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&p, line - 1);
    t.draw();
    t.keys("ctrl+f5");
    t.within(60, "indirme sorusu ya da oturum", |t| {
        t.a.overlay.is_some() || t.a.debugging() || t.a.is_running()
    });
    if t.a.overlay.is_some() {
        t.draw();
        let from =
            if file.ends_with(".rb") { "(rubygems.org, 0.1 MB)" } else { "(GitHub, 1.8 MB)" };
        assert!(t.screen().contains(&format!("İndirilsin mi {from}")), "{}", t.screen());
        t.keys("enter");
    }
    t.within(90, "oturum", |t| {
        assert!(t.a.overlay.is_none(), "{}", t.screen());
        t.a.debugging() && t.a.is_running() && !t.a.terms.is_empty()
    });
    t.settle();
    t.a.focus = Focus::Terminal;
    t.text("mermer").keys("enter");
    stopped_at(t, line);
    for v in values {
        shows(t, v);
    }
    t.keys("f10");
    t.within(20, "adım", |t| t.a.debug_stopped());
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    t.within(10, "sonuç", |t| {
        let s = t.a.terms.last().unwrap().screen().contents();
        end.iter().all(|e| s.contains(e))
    });
}

/// Kurulu olmayan araç için kurma komutu gösterilir ve kopyalanır; bilinmeyen araçta yol sorulur.
#[test]
fn missing_tool_dialog() {
    let mut t = T::new(&[("a.txt", "x\n")], 110, 30);
    t.a.tool_missing("csharp-ls", None);
    t.draw();
    let s = t.screen();
    let cmd = crate::tools::install("csharp-ls").unwrap();
    assert!(s.contains("csharp-ls kurulu değil") && s.contains(&cmd), "{s}");
    assert!(s.contains("Komutu kopyala") && !s.contains("Yolunu yaz"), "{s}");
    t.keys("enter");
    assert_eq!(t.a.clip.get(), cmd);
    assert!(t.a.overlay.is_none());
    t.a.tool_missing("yokboyle", None);
    assert!(t.a.overlay.is_none() && t.toast().contains("yokboyle kurulu değil"), "{}", t.toast());
}

/// Zig programı gerçek gdb ile: dilim, metin, adım; `build.zig` projesi.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn debug_zig_program() {
    let src = "const std = @import(\"std\");\n\nconst Tas = struct { ad: []const u8, boy: u32 };\n\nfn topla(v: []const u32, t: Tas) u32 {\n    var s: u32 = t.boy;\n    for (v) |x| s += x;\n    return s;\n}\n\npub fn main() u8 {\n    const v = [_]u32{ 10, 20, 30 };\n    const n = topla(&v, .{ .ad = \"mermer\", .boy = 3 });\n    std.debug.print(\"sonuc {d}\\n\", .{n});\n    return @intCast(n - 60);\n}\n";
    let build = "const std = @import(\"std\");\npub fn build(b: *std.Build) void {\n    const exe = b.addExecutable(.{ .name = \"deneme\", .root_module = b.createModule(.{\n        .root_source_file = b.path(\"src/main.zig\"),\n        .target = b.standardTargetOptions(.{}),\n        .optimize = b.standardOptimizeOption(.{}),\n    }) });\n    b.installArtifact(exe);\n    const run = b.addRunArtifact(exe);\n    b.step(\"run\", \"\").dependOn(&run.step);\n}\n";
    let files = [("iki söz/a.zig", src), ("proje/build.zig", build), ("proje/src/main.zig", src)];
    let mut t = T::new(&files, 140, 44);
    for f in ["iki söz/a.zig", "proje/src/main.zig"] {
        let p = t.path(f);
        t.a.open(&p, None);
        t.draw();
        t.a.breakpoints.clear();
        t.a.toggle_breakpoint(&p, 7);
        t.keys("ctrl+f5");
        // Projede hangi komut olduğu sorulur; ilki `zig build run`.
        if f.starts_with("proje") {
            t.keys("enter");
        }
        stopped_at(&mut t, 8);
        shows(&mut t, "s = 63");
        t.click_on("▸ v");
        shows(&mut t, "[1] = 20");
        t.click_on("▸ t");
        shows(&mut t, "ad = \"mermer\"");
        t.keys("f10");
        t.within(20, "adım", |t| t.a.debug_stopped());
        t.keys("f5");
        t.within(20, "bitiş", |t| !t.a.debugging());
        t.within(10, "sonuç", |t| {
            let s = t.a.terms.last().unwrap().screen().contents();
            s.contains("sonuc 63") && s.contains("Hata kodu 3")
        });
    }
}

/// Ruby programı `debug` paketiyle: indirme, girdi, değişken, adım, çıktı. İnternet ister.
#[cfg(unix)]
#[test]
#[ignore]
fn debug_ruby_program() {
    let src = "def topla(v, ad)\n  s = 0\n  v.each { |x| s += x }\n  s\nend\n\nad = gets.chomp\nputs \"sonuc #{topla([1, 2, 3], ad)} #{ad}\"\nexit 3\n";
    let mut t = T::new(&[("iki söz/a.rb", src)], 140, 44);
    input_flow(
        &mut t,
        "iki söz/a.rb",
        4,
        &["s = 6", "ad = \"mermer\""],
        &["sonuc 6 mermer", "Hata kodu 3"],
    );
    let s = t.a.terms.last().unwrap().screen().contents();
    assert!(!s.contains("DEBUGGER"), "{s}");
    // Sonsuz döngü duraklatılır ve durdurulur.
    let p = t.path("b.rb");
    std::fs::write(&p, "n = 0\nloop do\n  n += 1\n  sleep 0.01\nend\n").unwrap();
    t.a.open(&p, None);
    t.keys("ctrl+f5 alt+8");
    shows(&mut t, "Çalışıyor");
    t.settle();
    t.keys("shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
}

/// PHP programı Xdebug ile: indirme, girdi, değişken, adım, çıktı. İnternet ister.
#[cfg(unix)]
#[test]
#[ignore]
fn debug_php_program() {
    let src = "<?php\nfunction topla(array $v, string $ad): int {\n    $s = 0;\n    foreach ($v as $x) {\n        $s += $x;\n    }\n    return $s;\n}\n$ad = trim(fgets(STDIN));\necho \"sonuc \", topla([1, 2, 3], $ad), \" $ad\\n\";\nexit(3);\n";
    let mut t = T::new(&[("iki söz/a.php", src)], 140, 44);
    input_flow(
        &mut t,
        "iki söz/a.php",
        7,
        &["$s = 6", "$ad = \"mermer\""],
        &["sonuc 6 mermer", "Hata kodu 3"],
    );
    // Geliştirme sunucusu: her istekte Xdebug yeniden bağlanır.
    if std::net::TcpListener::bind("127.0.0.1:8000").is_err() {
        return;
    }
    let p = t.path("site/index.php");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "<?php\n$q = $_GET['q'] ?? '';\n$n = strlen($q);\necho \"boy $n\";\n")
        .unwrap();
    t.a.open(&p, None);
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&p, 3);
    t.keys("ctrl+f5");
    // İlk seçenek siteyi açmak.
    t.keys("enter");
    t.within(20, "sunucu", |_| std::net::TcpStream::connect("127.0.0.1:8000").is_ok());
    for q in ["mermer", "tas"] {
        let ask = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut s = std::net::TcpStream::connect("127.0.0.1:8000").unwrap();
            write!(s, "GET /?q={q} HTTP/1.0\r\n\r\n").unwrap();
            let mut all = String::new();
            s.read_to_string(&mut all).unwrap();
            all
        });
        stopped_at(&mut t, 4);
        shows(&mut t, &format!("$n = {}", q.len()));
        t.keys("f5");
        t.within(20, "yanıt", |_| ask.is_finished());
        assert!(ask.join().unwrap().ends_with(&format!("boy {}", q.len())));
        assert!(t.a.debugging(), "{}", t.screen());
    }
    t.keys("shift+f5");
    t.within(20, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
}

/// Godot testleri aynı varsayılan kapıları kullanır; sırayla çalışırlar.
static GODOT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Kullanıcının düzenleyicisi gibi, varsayılan dil sunucusu kapısında Godot açar.
#[cfg(target_os = "linux")]
fn user_godot(dir: &Path) -> std::process::Child {
    let exe = crate::godot::exe(dir).unwrap();
    let link = crate::godot::Link { dap: 16006, ..crate::godot::Link::open() };
    let (cmd, env) = crate::godot::editor(&exe, dir, link);
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(&cmd[0]);
    c.args(&cmd[1..]).envs(env).stdout(null()).stderr(null()).spawn().unwrap()
}

/// GDScript tamamlaması gerçek Godot ile: izin, hata, öneri, kaydetme, açık düzenleyiciye geçme,
/// başka projedeki düzenleyici, hata ayıklamayla ortak kullanım, kapatma.
#[cfg(target_os = "linux")]
fn godot_completion(version: &str) {
    let project = |v: &str| {
        format!(
            "config_version=5\n[application]\nconfig/name=\"t\"\nrun/main_scene=\"res://m.tscn\"\nconfig/features=PackedStringArray(\"{v}\")\n[rendering]\nrenderer/rendering_method=\"gl_compatibility\"\n"
        )
    };
    let scene = "[gd_scene load_steps=2 format=3]\n[ext_resource type=\"Script\" path=\"res://m.gd\" id=\"1\"]\n[node name=\"M\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";
    let main = "extends Node\nfunc _ready():\n\tvar x = 41\n\tx += 1\n\tprint(\"sonuc \", x)\n\tget_tree().quit()\n";
    let src = "extends Node\nfunc f() -> void:\n\tvar t := Tas.new()\n\tt.kes(1)\n\tyok(1)\n";
    let own = project(version);
    let files = [
        ("oyun/project.godot", own.as_str()),
        ("oyun/m.tscn", scene),
        ("oyun/m.gd", main),
        ("oyun/a.gd", src),
        (
            "oyun/tas.gd",
            "class_name Tas\nextends RefCounted\nfunc kes(a: int) -> int:\n\treturn a\n",
        ),
        ("dis.gd", "extends Node\n"),
    ];
    let mut t = T::new(&files, 130, 40);
    assert!(!crate::godot::listening(crate::godot::LSP_PORT), "açık bir Godot var");
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    let link = |t: &mut T| t.a.client().filter(|c| c.ready).and_then(|c| c.link);
    // Projenin dışındaki betikte neden yazar.
    t.a.open(&t.path("dis.gd"), None);
    t.a.run(Command::Server);
    t.draw();
    assert!(t.screen().contains("Godot projesinde değil"), "{}", t.screen());
    t.keys("esc");
    // İlk açılışta projeye yazmadan önce izin beklenir.
    let p = t.path("oyun/a.gd");
    t.a.open(&p, None);
    t.settle();
    assert!(t.a.client().is_none() && !t.path("oyun/.godot").exists());
    t.a.run(Command::Server);
    t.draw();
    assert!(t.screen().contains("Penceresiz Godot'u başlat"), "{}", t.screen());
    t.keys("enter");
    t.within(40, "Godot", |t| link(t).is_some_and(|l| !l.shared));
    let problem = |t: &mut T| {
        t.within(20, "hata", |t| {
            t.a.problems.get(&p).is_some_and(|v| v.len() == 1 && v[0].message.contains("yok()"))
        });
    };
    let complete = |t: &mut T| {
        t.a.goto_line(4, 6);
        t.within(20, "öneri", |t| {
            t.keys("ctrl+space");
            t.settle();
            // Projenin kendi yöntemi Godot'un sabitlerinden önce gelir.
            let hit = |c: &Completion| c.items.first().is_some_and(|i| i.label.starts_with("kes"));
            t.a.completion.as_ref().is_some_and(hit)
        });
        t.keys("esc");
    };
    problem(&mut t);
    complete(&mut t);
    // Kaydedince betik boşalmış sayılmaz: hata değişmez.
    t.a.goto_line(1, 1);
    t.text("# a").keys("enter ctrl+s");
    t.settle();
    std::thread::sleep(Duration::from_millis(600));
    problem(&mut t);
    t.keys("ctrl+z ctrl+s");
    // Hata ayıklama ikinci bir Godot açmaz.
    let dap = link(&mut t).unwrap().dap;
    let m = t.path("oyun/m.gd");
    t.a.open(&m, None);
    t.draw();
    t.a.toggle_breakpoint(&m, 3);
    // İlk seçenek projenin istediği sürümdür.
    t.keys("ctrl+f5");
    t.settle();
    if t.a.overlay.is_some() {
        t.keys("enter");
    }
    stopped_at(&mut t, 4);
    shows(&mut t, "x = 41");
    assert_eq!(t.a.debug.session.as_ref().unwrap().port, Some(dap));
    t.keys("f5");
    t.within(20, "bitiş", |t| !t.a.debugging());
    assert_eq!(link(&mut t).unwrap().dap, dap);
    // Kullanıcı projeyi Godot'ta açınca ona geçilir, kapatınca geri dönülür.
    t.a.open(&p, None);
    let mut editor = user_godot(&t.path("oyun"));
    t.within(40, "açık düzenleyici", |t| link(t).is_some_and(|l| l.shared));
    problem(&mut t);
    complete(&mut t);
    let _ = editor.kill();
    let _ = editor.wait();
    t.within(40, "geri dönüş", |t| link(t).is_some_and(|l| !l.shared));
    // Başka projedeki düzenleyiciye bağlı kalınmaz.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("project.godot"), project(version)).unwrap();
    let mut editor = user_godot(other.path());
    t.within(40, "öteki düzenleyici", |t| t.a.godot_other);
    t.within(40, "kendi Godot'umuz", |t| link(t).is_some_and(|l| !l.shared));
    complete(&mut t);
    assert!(editor.try_wait().unwrap().is_none());
    let _ = editor.kill();
    let _ = editor.wait();
    // Kapatılınca bellek boşalır, kendiliğinden açılmaz.
    let port = link(&mut t).unwrap().lsp;
    t.a.server_stop();
    t.a.lsp_reopen();
    assert!(t.a.client().is_none());
    t.within(5, "kapanış", |_| !crate::godot::listening(port));
}

/// GDScript tamamlaması Godot 4.7 ile.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn complete_godot_new() {
    let _one = GODOT.lock().unwrap_or_else(|e| e.into_inner());
    godot_completion("4.7");
}

/// GDScript tamamlaması Godot 4.3 ile.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn complete_godot_old() {
    let _one = GODOT.lock().unwrap_or_else(|e| e.into_inner());
    godot_completion("4.3");
}

/// Java: sunucu kurulur, hata ve öneri gelir, `import` eklenir, JDK kaynağında gezilir; tek dosya ve
/// Gradle projesi hata ayıklanır, çalışırken değişen kod programa aktarılır. İnternet ister.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn java_program() {
    let single = "import java.util.*;\n\npublic class Tek {\n    static int topla(List<Integer> v) {\n        int s = 0;\n        for (int x : v) s += x;\n        return s;\n    }\n    public static void main(String[] a) {\n        String ad = new Scanner(System.in).nextLine();\n        System.out.println(\"sonuc \" + topla(List.of(1, 2, 3)) + \" \" + ad);\n        System.exit(3);\n    }\n}\n";
    let game = "package a;\n\npublic class Ana {\n    static int adim(int i) {\n        int s = i * 0 + 6;\n        b.Kutu.ekle(i);\n        return s;\n    }\n\n    public static void main(String[] args) throws Exception {\n        for (int i = 0; i < 600; i++) {\n            System.out.println(\"deger \" + F.applyAsInt(i));\n            Thread.sleep(100);\n        }\n    }\n\n    // Lambda'nın adını derleyici verir.\n    static final java.util.function.IntUnaryOperator F = x -> adim(x);\n}\n";
    let gradle = "plugins { id 'java' }\ndependencies { implementation files('lib/kutu.jar') }\ntasks.register('runClient', JavaExec) {\n    classpath = sourceSets.main.runtimeClasspath\n    mainClass = 'a.Ana'\n}\nif (false) apply plugin: 'net.neoforged.moddev'\n";
    let wrapper = "distributionBase=GRADLE_USER_HOME\ndistributionPath=wrapper/dists\ndistributionUrl=https\\://services.gradle.org/distributions/gradle-9.9.4-bin.zip\nzipStoreBase=GRADLE_USER_HOME\nzipStorePath=wrapper/dists\n";
    let files = [
        ("tek/Tek.java", single),
        ("mod/build.gradle", gradle),
        ("mod/settings.gradle", "rootProject.name = 'mod'\n"),
        ("mod/gradle/wrapper/gradle-wrapper.properties", wrapper),
        ("mod/src/main/java/a/Ana.java", game),
        (
            "mod/src/main/resources/fabric.mod.json",
            "{\"entrypoints\": {\"main\": [\"a.Ana::init\"]}}\n",
        ),
        (
            "mod/src/main/resources/META-INF/accesstransformer.cfg",
            "public java.util.ArrayList size\n",
        ),
    ];
    let mut t = T::new(&files, 140, 44);
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    // Minecraft gibi, kaynağı yanında olmayan kütüphane.
    let lib = t.path("mod/lib");
    std::fs::create_dir_all(lib.join("b")).unwrap();
    let code = "package b;\npublic class Kutu {\n    static int n;\n    public static int ekle(int a) {\n        int once = n;\n        n = once + a;\n        return n;\n    }\n}\n";
    std::fs::write(lib.join("b/Kutu.java"), code).unwrap();
    for (tool, args) in
        [("javac", ["-g", "b/Kutu.java"].as_slice()), ("jar", &["cf", "kutu.jar", "b/Kutu.class"])]
    {
        let exe = crate::java::server_jdk().unwrap().home.join("bin").join(tool);
        assert!(
            std::process::Command::new(exe)
                .args(args)
                .current_dir(&lib)
                .status()
                .unwrap()
                .success()
        );
    }
    std::fs::remove_dir_all(lib.join("b")).unwrap();
    // Sarmalayıcı yerine kullanıcının indirmiş olduğu Gradle, ağsız.
    let w = t.path("mod/gradlew");
    let find = "$(ls -d \"${GRADLE_USER_HOME:-$HOME/.gradle}\"/wrapper/dists/gradle-9.9.4-bin/*/gradle-9.9.4/bin/gradle)";
    std::fs::write(&w, format!("#!/bin/sh\nexec {find} --offline \"$@\"\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&w, std::fs::Permissions::from_mode(0o755)).unwrap();
    let p = t.path("tek/Tek.java");
    t.a.open(&p, None);
    t.a.run(Command::Server);
    t.keys("enter");
    t.draw();
    assert!(t.screen().contains("jdtls 1.64.0 indirilsin mi"), "{}", t.screen());
    t.keys("enter");
    t.within(110, "kurulum", |t| t.a.client().is_some_and(|c| c.loaded));
    // Tanımsız ad hata verir; öneri seçilince `import` eklenir.
    t.a.goto_line(5, 9);
    t.text("Pat");
    t.within(20, "hata", |t| t.a.problems.get(&p).is_some_and(|v| !v.is_empty()));
    t.within(20, "öneri", |t| {
        t.keys("ctrl+space");
        t.settle();
        let c = t.a.completion.as_ref();
        c.is_some_and(|c| c.items.iter().any(|i| i.label.starts_with("Path - java.nio.file")))
    });
    let c = t.a.completion.as_ref().unwrap();
    let at = c.shown.iter().position(|i| c.items[*i].label.starts_with("Path - java.nio.file"));
    t.a.accept_completion(at.unwrap());
    let text = t.a.current_doc().unwrap().d.buffer.text();
    assert!(text.contains("import java.nio.file.Path;"), "{text}");
    t.keys("ctrl+z ctrl+z ctrl+z ctrl+z ctrl+z");
    t.a.doc_mut(t.a.current().unwrap()).unwrap().d.buffer = Buffer::from_text(single);
    t.a.edited();
    t.keys("ctrl+s");
    // JDK'nın içindeki tanıma, oradan bir başkasına gidilir.
    t.a.goto_line(4, 23);
    t.a.run(Command::GotoDefinition);
    t.within(20, "List", |t| t.a.current_path().is_some_and(|p| p.ends_with("List.java")));
    assert!(t.a.current_doc().unwrap().d.read_only);
    let text = t.a.current_doc().unwrap().d.buffer.text();
    let line = text.lines().position(|l| l.contains("ImmutableCollections.")).unwrap();
    let col = text.lines().nth(line).unwrap().find("ImmutableCollections").unwrap();
    t.a.goto_line(line + 1, col + 3);
    t.a.run(Command::GotoDefinition);
    t.within(20, "iç tanım", |t| {
        t.a.current_path().is_some_and(|p| p.ends_with("ImmutableCollections.java"))
    });
    // Tek dosya: girdi, breakpoint, değişken, çıkış kodu.
    input_flow(&mut t, "tek/Tek.java", 7, &["s = 6", "v = "], &["sonuc 6 mermer", "Hata kodu 3"]);
    assert_eq!(std::fs::read_dir(t.path("tek")).unwrap().count(), 1);
    // Gradle görevi: hata ayıklarken kaydedilen değişiklik çalışan programa geçer.
    let p = t.path("mod/src/main/java/a/Ana.java");
    t.a.open(&p, None);
    t.a.breakpoints.clear();
    t.a.toggle_breakpoint(&p, 5);
    t.within(60, "içe aktarma", |t| t.a.client().is_some_and(|c| c.loaded));
    assert!(!t.path("mod/.project").exists() && !t.path("mod/.classpath").exists());
    // Mod ayarındaki adlardan projenin ve kütüphanenin sınıfına gidilir.
    for (f, line, at, want) in [
        ("fabric.mod.json", 1, 30, "Ana.java"),
        ("META-INF/accesstransformer.cfg", 1, 12, "ArrayList.java"),
    ] {
        t.a.open(&t.path(&format!("mod/src/main/resources/{f}")), None);
        t.a.goto_line(line, at);
        t.a.run(Command::GotoDefinition);
        t.within(20, want, |t| t.a.current_path().is_some_and(|p| p.ends_with(want)));
    }
    t.a.open(&p, None);
    t.keys("ctrl+f5");
    t.settle();
    if t.a.overlay.is_some() {
        t.draw();
        assert!(t.screen().contains("Oyunu modla aç"), "{}", t.screen());
        t.keys("enter");
    }
    t.within(90, "oturum", |t| t.a.debugging());
    stopped_at(&mut t, 6);
    shows(&mut t, "s = 6");
    t.a.toggle_breakpoint(&p, 5);
    t.keys("f5");
    let out = |t: &T| t.a.terms.last().unwrap().screen().contents();
    t.within(20, "ilk değer", |t| out(t).contains("deger 6"));
    t.a.goto_line(5, 1);
    t.keys("home shift+end").text("        int s = 77;").keys("ctrl+s");
    t.within(30, "yeni değer", |t| out(t).contains("deger 77"));
    // Kaynağı olmayan kütüphanenin içine adım atılır ve breakpoint konur.
    t.a.toggle_breakpoint(&p, 5);
    stopped_at(&mut t, 6);
    shows(&mut t, "s = 77");
    t.settle();
    t.keys("f11");
    t.within(20, "kütüphane", |t| t.a.current_path().is_some_and(|p| p.ends_with("Kutu.java")));
    let lib = t.a.current_path().unwrap();
    assert!(!t.a.debug_signs(&lib).is_empty() && t.a.current_doc().unwrap().d.read_only);
    let text = t.a.current_doc().unwrap().d.buffer.text();
    let line = text.lines().position(|l| l.contains("return")).unwrap();
    t.a.toggle_breakpoint(&p, 5);
    t.a.toggle_breakpoint(&lib, line);
    t.keys("f5");
    t.within(20, "kütüphane breakpoint'i", |t| {
        t.a.debug_stopped() && t.a.debug_signs(&lib).contains(&(line, 2))
    });
    // Sınıf değişince breakpoint yerinde kalır.
    t.a.toggle_breakpoint(&lib, line);
    t.a.open(&p, None);
    t.a.toggle_breakpoint(&p, 5);
    t.keys("f5");
    stopped_at(&mut t, 6);
    t.a.toast = None;
    t.a.goto_line(5, 1);
    t.keys("home shift+end").text("        int s = 78;").keys("ctrl+s");
    t.within(30, "aktarma", |t| t.toast().contains("aktarıldı"));
    t.settle();
    t.keys("f5");
    t.within(20, "yeniden durma", |t| t.a.debug_stopped());
    shows(&mut t, "s = 78");
    t.keys("shift+f5");
    t.within(30, "durdurma", |t| !t.a.debugging() && !t.a.is_running());
    // Hata ayıklamadan çalışan oyunda da işler.
    t.a.breakpoints.clear();
    t.keys("f5");
    t.settle();
    if t.a.overlay.is_some() {
        t.keys("enter");
    }
    t.within(60, "oyun", |t| t.a.is_running() && !t.a.debugging() && out(t).contains("deger 78"));
    t.a.goto_line(5, 1);
    t.keys("home shift+end").text("        int s = 79;").keys("ctrl+s");
    t.within(30, "yeni değer", |t| out(t).contains("deger 79"));
    // Yöntem eklenemez: neden yazılır, oyun sürer.
    t.a.toast = None;
    t.a.goto_line(9, 1);
    t.text("static void yeni() {}").keys("ctrl+s");
    t.within(30, "neden", |t| t.toast().contains("yeniden başlat"));
    assert!(t.a.is_running());
    t.keys("shift+f5");
    t.within(30, "durdurma", |t| {
        if t.a.overlay.is_some() {
            t.keys("esc");
            t.a.run_stop();
        }
        !t.a.is_running()
    });
    t.a.lsp.clear();
    for d in crate::servers::downloads() {
        crate::servers::remove(&d).unwrap();
    }
}

/// Uzun pencerede notun sayfaları alt alta gelir, pencere uzar; boy değişince seçim yerinde kalır.
#[test]
fn notes_fill_tall_window() {
    let mut t =
        T::new(&[("a.asm", "section .text\n_start:\n    mov rdi, 5\n    syscall\n")], 100, 28);
    t.a.open(&t.path("a.asm"), None);
    t.a.goto_line(3, 9);
    t.keys("shift+f1");
    t.draw();
    let resize = |t: &mut T, w: u16, h: u16| {
        t.term.backend_mut().resize(w, h);
        t.a.handle(Msg::Input(Event::Resize(w, h)));
    };
    let height = |t: &T| {
        let s = t.screen();
        let top = s.lines().position(|l| l.contains("Assembly x86 64")).unwrap();
        s.lines().position(|l| l.contains("Enter kopyala")).unwrap() - top
    };
    let short = height(&t);
    resize(&mut t, 100, 70);
    t.draw();
    let s = t.screen();
    assert!(height(&t) > short + 15 && s.contains("1/"), "{s}");
    // Birlikte görünen sayfaların adı kendi üstünde yazar.
    assert!(!s.contains("x86 64 · ") && s.contains("Yazmaçlar"), "{s}");
    t.keys("enter");
    assert_eq!(t.a.clip.get(), "rdi");
    t.keys("shift+f1 right down");
    t.draw();
    resize(&mut t, 100, 28);
    t.draw();
    t.keys("enter");
    assert!(!t.a.clip.get().is_empty() && t.a.overlay.is_none());
}

/// Uzun süre dokunulmayınca sunucular kapanır, ilk tuşta geri gelir; 0 ayarı kapatmaz.
#[cfg(unix)]
#[test]
fn servers_sleep_when_unused() {
    use std::os::unix::fs::PermissionsExt;
    let mut t = T::new(&[("a.sh", "echo a\n")], 100, 30);
    let own = t.path("node_modules/.bin/bash-language-server");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o755)).unwrap();
    t.a.state.update(|s| {
        s.trusted.insert(t.a.root.clone(), true);
    });
    t.a.open(&t.path("a.sh"), None);
    assert_eq!(t.a.lsp.len(), 1);
    let ago = |m: u64| Instant::now().checked_sub(Duration::from_secs(m * 60)).unwrap();
    t.a.used = ago(9);
    t.a.server_tick();
    assert!(t.a.lsp.len() == 1 && t.a.server_deadline().is_some());
    t.a.cfg.server_sleep = 0;
    t.a.used = ago(20);
    t.a.server_tick();
    assert!(t.a.lsp.len() == 1 && t.a.server_deadline().is_none());
    t.a.cfg.server_sleep = 10;
    t.a.server_tick();
    assert!(t.a.lsp.is_empty() && t.a.server_deadline().is_none());
    // Dosya kendi kendine yeniden bildirilse de uyku sürer; tuş uyandırır.
    t.a.lsp_reopen();
    assert!(t.a.lsp.is_empty());
    t.keys("down");
    assert_eq!(t.a.lsp.len(), 1);
}

/// Yardım sayfası yazınca süzülür; ok tuşları görünmeyen bir seçimi değil sayfayı oynatır.
#[test]
fn help_search() {
    let mut t = T::new(&[("a.txt", "x\n")], 110, 30);
    t.keys("f1");
    let top = |t: &T| match t.a.tab() {
        Some(Tab::View(v)) => v.scroll,
        _ => panic!("sekme"),
    };
    assert!(t.screen().contains("Aramak için yaz"));
    t.keys("down down up");
    assert_eq!(top(&t), 1);
    t.keys("end");
    let end = top(&t);
    t.keys("down");
    assert!(top(&t) == end && t.screen().contains("Shift+sürükle"), "{}", t.screen());
    // Başlığın adı da aranır; yalnızca uyan satırlar başlığıyla kalır.
    t.text("görünüm tema");
    let s = t.screen();
    assert!(s.contains("⌕ görünüm tema▏") && s.contains("tema") && !s.contains("Kes "), "{s}");
    assert_eq!(s.lines().filter(|l| l.trim_end().ends_with(" Görünüm")).count(), 1, "{s}");
    t.keys("esc").text("yokboyle");
    assert!(t.screen().contains("Eşleşme yok"));
    t.keys("down end esc");
    t.a.paste("geri al");
    t.draw();
    assert!(t.screen().contains("Ctrl+Z"), "{}", t.screen());
}

/// Hata ve uyarı sayısı tek düğmedir: boyu eşit, ikisi de sorunları açar.
#[test]
fn problem_counter_is_one_button() {
    let mut t = T::new(&[("a.txt", "x\n")], 110, 30);
    let at = lsp::Pos { line: 0, utf16: 0 };
    let d = |severity| lsp::Diagnostic { start: at, end: at, severity, message: "x".into() };
    t.a.problems.insert(t.path("a.txt"), vec![d(1), d(2), d(2)]);
    t.draw();
    let (x, y) = t.find(" ●1 ●2 ");
    let hit = t.a.hit(x, y).unwrap();
    assert_eq!((hit.0.x, hit.0.width), (x, 7));
    assert_eq!(t.a.hit(x + 6, y).unwrap(), hit);
}

/// Oturum listesi: yeni oturum, ad değiştirme, kullanılan ad.
#[test]
fn new_and_renamed_sessions() {
    use crate::sessions::Sessions;
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.add(Some(real(&a)), (120, 30));
    // Kayıtlı oturum yokken de liste açılır.
    s.act(Act::Cmd(Command::OpenSession));
    assert!(s.screen().contains("+ Yeni oturum…"), "{}", s.screen());
    s.sh.app().overlay = None;
    s.act(Act::SaveSession("bir".into(), false));
    // Yeni oturum açık klasörlerle ya da boş başlar.
    s.act(Act::NewSession("iki".into(), None));
    assert!(s.screen().contains("iki neyle başlasın?"), "{}", s.screen());
    s.sh.app().overlay = None;
    s.act(Act::NewSession("iki".into(), Some(true)));
    assert_eq!((s.sh.app().empty, s.sh.session.as_deref()), (false, Some("iki")));
    s.act(Act::NewSession("üç".into(), Some(false)));
    assert_eq!((s.sh.app().empty, s.sh.session.as_deref()), (true, Some("üç")));
    s.act(Act::AddSpace(real(&b)));
    s.sh.persist();
    let dirs = |n: &str| Sessions::load().named[n].spaces.len();
    assert_eq!((dirs("bir"), dirs("iki"), dirs("üç")), (1, 1, 1));
    // Ad değişince içerik aynı kalır; kullanılan ad reddedilir.
    s.sh.app().request = Some(SpaceReq::RenameSession("üç".into(), "iki".into()));
    s.act(Act::None);
    assert!(s.sh.session.as_deref() == Some("üç") && dirs("iki") == 1);
    s.sh.app().request = Some(SpaceReq::RenameSession("üç".into(), "dört".into()));
    s.act(Act::None);
    assert!(s.sh.session.as_deref() == Some("dört") && dirs("dört") == 1);
    assert!(!Sessions::load().named.contains_key("üç"));
    s.act(Act::Cmd(Command::OpenSession));
    s.act(Act::AskRenameSession("bir".into()));
    assert!(s.screen().contains("Oturumun yeni adı"), "{}", s.screen());
}

/// Paletli temada kod, temanın kendi renkleriyle boyanır.
#[test]
fn palette_themes_color_code() {
    let t = crate::theme::find("ember-forest").unwrap();
    let syn = crate::syntax::syntax_by_token("rs").unwrap();
    let h = crate::syntax::highlight_text("fn a() { \"x\"; 5 } // y\n", syn, &t);
    let fg: Vec<_> = h[0].iter().map(|s| s.fg).collect();
    for c in [t.accent, t.green, t.orange, t.dim, t.blue] {
        assert!(fg.contains(&c), "{fg:?}");
    }
    assert!(t.syntax.is_none() && t.accent == t.orange);
}

/// Proje panelinde dosya işleri: pano, çoklu seçim, aynı ad, geri alma, sürükleme ve süzgeç.
#[test]
fn project_panel_files() {
    let files = [
        ("a.txt", "a"),
        ("b.txt", "b"),
        ("c.txt", "c"),
        ("dizin/a.txt", "eski"),
        ("dizin/z.rs", "fn z() {}\n"),
        ("java/src/main/A.java", "class A {}\n"),
    ];
    let mut t = T::new(&files, 120, 30);
    let has = |t: &T, p: &str| t.path(p).exists();
    let done = |t: &mut T, what: &str, p: &str, on: bool| {
        let p = t.path(p);
        t.until(what, |_| p.exists() == on);
        t.settle();
    };
    // Sekmelerdeki adlar değil, paneldeki satır aranır.
    let row = |t: &T, s: &str| {
        let s =
            t.screen().lines().skip(3).position(|l| l.contains(s)).unwrap_or_else(|| panic!("{s}"));
        s as u16 + 3
    };
    // Tek klasörlü yol tek satırdır.
    assert!(t.screen().contains("▸ java/src/main"), "{}", t.screen());
    t.a.open(&t.path("a.txt"), None);
    t.text("x");
    let y = row(&t, "  b.txt");
    t.click(5, y);
    assert_eq!(t.a.current_path().unwrap(), t.path("b.txt"));
    assert!(
        t.screen().lines().any(|l| l.contains("a.txt") && l.contains("●  │")),
        "{}",
        t.screen()
    );

    // Ctrl+tık ile seçilenler birlikte taşınır; aynı ad sorulur, açık belge yeni yolunu izler.
    t.a.show_panel(Panel::Files);
    let ctrl = |t: &mut T, s: &str| {
        let (x, y) = (2, row(t, s));
        t.mouse(MouseEventKind::Down(MouseButton::Left), x + 3, y, KeyModifiers::CONTROL);
        t.mouse(MouseEventKind::Up(MouseButton::Left), x + 3, y, KeyModifiers::CONTROL);
    };
    ctrl(&mut t, "  a.txt");
    ctrl(&mut t, "  c.txt");
    assert_eq!(t.a.picked(), [t.path("a.txt"), t.path("c.txt")]);
    t.keys("ctrl+x");
    t.a.file_paste(t.path("dizin"));
    t.draw();
    assert!(t.screen().contains("aynı adda 1 öğe") && has(&t, "a.txt"), "{}", t.screen());
    t.keys("enter");
    done(&mut t, "taşındı", "dizin/a 2.txt", true);
    assert!(!has(&t, "a.txt") && has(&t, "dizin/c.txt") && t.read("dizin/a.txt") == "eski");
    let moved = |t: &T, p: &str| t.a.docs.iter().any(|d| d.d.path == Some(t.path(p)));
    assert!(moved(&t, "dizin/a 2.txt") && t.a.docs.iter().any(|d| d.d.is_dirty()));
    // Geri alma dosyaları ve belgeyi eski yerine döndürür.
    t.a.focus = Focus::Sidebar;
    t.keys("ctrl+z");
    assert!(has(&t, "a.txt") && has(&t, "c.txt") && !has(&t, "dizin/c.txt") && moved(&t, "a.txt"));

    // Klasör kendi içine taşınmaz.
    t.a.transfer(vec![t.path("dizin")], t.path("dizin"), true, None);
    assert!(t.toast().contains("kendi içine"), "{}", t.toast());
    // Aynı yere kopya yeni ad alır; klasör içindekilerle kopyalanır.
    let y = row(&t, "  c.txt");
    t.click(5, y);
    t.a.show_panel(Panel::Files);
    t.keys("ctrl+d");
    done(&mut t, "çoğaldı", "c 2.txt", true);
    t.a.transfer(vec![t.path("dizin")], t.a.root.clone(), false, None);
    done(&mut t, "klasör", "dizin 2/z.rs", true);

    // Sürükleme: bırakılan klasöre taşınır, yol boyunca hedef yazar; sürüklenen dosya açılmaz.
    let open = t.a.current_path();
    let (x, y) = (2, row(&t, "  b.txt"));
    let (_, to) = t.find("▸ dizin 2");
    t.a.click = None;
    t.mouse(MouseEventKind::Down(MouseButton::Left), x + 3, y, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Drag(MouseButton::Left), x + 3, to, KeyModifiers::NONE);
    assert!(last_line(&t).contains("b.txt → dizin 2"), "{}", last_line(&t));
    t.mouse(MouseEventKind::Up(MouseButton::Left), x + 3, to, KeyModifiers::NONE);
    done(&mut t, "sürüklendi", "dizin 2/b.txt", true);
    assert!(!has(&t, "b.txt"));
    assert_ne!(open, Some(t.path("b.txt")));
    // Editöre bırakılan dosya orada açılır, yerinden oynamaz.
    let (x, y) = (2, row(&t, "  c.txt"));
    t.a.click = None;
    t.mouse(MouseEventKind::Down(MouseButton::Left), x + 3, y, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Drag(MouseButton::Left), 80, 10, KeyModifiers::NONE);
    t.mouse(MouseEventKind::Up(MouseButton::Left), 80, 10, KeyModifiers::NONE);
    assert!(t.a.current_path() == Some(t.path("c.txt")) && has(&t, "c.txt"));

    // Shift+ok aralık seçer; düz ok işaretleri kaldırır, silme tek dosyayı sorar.
    t.a.show_panel(Panel::Files);
    t.keys("end shift+up shift+up");
    assert_eq!(t.a.picked().len(), 3);
    t.keys("delete");
    assert!(t.screen().contains("3 öğe çöp kutusuna"), "{}", t.screen());
    t.keys("esc down");
    assert_eq!(t.a.picked().len(), 1);

    // Süzgeç dosyaları klasörüyle listeler; Esc ağaca döner ve seçimi korur.
    t.until("dizin", |t| t.a.files.iter().any(|f| f == "dizin 2/b.txt"));
    t.keys("ctrl+f").text("zrs");
    let s = t.screen();
    assert!(s.contains("⌕ zrs▏") && s.contains("z.rs  dizin") && !s.contains("java/"), "{s}");
    t.keys("esc");
    assert!(t.screen().contains("▸ java/src/main") && t.a.picked()[0].ends_with("z.rs"));
}

/// Ayarlar penceresi: bölümler, açma, sayı, tema, arama, tuş atama ve varsayılana dönme.
#[test]
fn settings_window() {
    let mut t = T::new(&[("a.rs", "fn a() {}\n")], 120, 34);
    t.a.open(&t.path("a.rs"), None);
    t.keys("alt+y");
    let s = t.screen();
    assert!(s.contains(" Ayarlar ") && s.contains("Satır numaraları") && s.contains("Kısayollar"));
    let file = || std::fs::read_to_string(crate::config::config_path()).unwrap_or_default();
    // Fareyle kapatılır: hemen uygulanır, dosyaya yazılır, dosyadaki açıklamalar kalır.
    t.click_on("Satır numaraları");
    assert!(!t.a.cfg.line_numbers && file().contains("\nline_numbers = false"));
    assert!(t.screen().contains("• Satır numaraları") && file().contains("# Dil sunucuları"));
    t.keys("delete");
    assert!(t.a.cfg.line_numbers && !t.screen().contains("• Satır"), "{}", t.screen());
    // Tema oklarla gezilir ve varsayılana döner.
    t.keys("home right");
    assert_ne!(t.a.theme.id, crate::theme::DARK.id);
    t.keys("left");
    assert_eq!(t.a.theme.id, crate::theme::DARK.id);
    t.keys("right right delete");
    assert!(t.a.theme.id == crate::theme::DARK.id && t.a.state.theme.is_none());
    // Sayı: oklar adım adım değiştirir, sınırı aşmaz.
    t.keys("tab tab down right");
    assert_eq!(t.a.cfg.server_sleep, 15);
    t.keys("left left left left left");
    assert_eq!(t.a.cfg.server_sleep, 0);
    t.click_on("›");
    assert!(t.a.cfg.server_sleep > 0 || t.a.cfg.context_limit != 4000);
    // Yazı: kutu açılır, sonra pencere aynı yere döner.
    t.keys("home enter").text("/bin/sh").keys("enter");
    assert_eq!(t.a.cfg.shell.as_deref(), Some("/bin/sh"));
    assert!(t.screen().contains("• Kabuk"), "{}", t.screen());
    // Arama bütün bölümlerde bakar; bulunan kısayola yeni tuş verilir.
    t.text("kenar paneli");
    assert!(t.screen().contains("Görünüm: Kenar paneli"), "{}", t.screen());
    t.keys("enter");
    assert!(t.screen().contains("tuşa bas…"));
    t.keys("x");
    assert!(t.toast().contains("Ctrl ya da Alt") && t.screen().contains("tuşa bas…"));
    t.keys("ctrl+d");
    let hit = |t: &T, k: &str| t.a.keys.get(crate::keymap::Key::parse(k).unwrap());
    assert_eq!((hit(&t, "ctrl+d"), hit(&t, "ctrl+b")), (Some(Command::Sidebar), None));
    assert!(t.screen().contains("Ctrl+D"), "{}", t.screen());
    t.keys("delete");
    assert_eq!(hit(&t, "ctrl+b"), Some(Command::Sidebar));
    assert_ne!(hit(&t, "ctrl+d"), Some(Command::Sidebar));
    t.keys("esc esc");
    assert!(t.a.overlay.is_none());
    // Kaydedilmemiş ayar dosyasının üstüne yazılmaz.
    t.a.run(Command::OpenConfig);
    t.keys("ctrl+home").text("#");
    let before = file();
    t.a.setting_write(&["vim"], Some("true"));
    assert!(t.toast().contains("önce onu kaydet") && file() == before);
    // Dar pencerede taşmaz.
    let mut t = T::new(&[("a.rs", "")], 42, 20);
    t.keys("alt+y down down enter");
    assert!(t.screen().contains("Ayarlar"), "{}", t.screen());
}

/// Araçlar menüsü ve metin araçları: seçime uygulanır, tek adımda geri alınır.
#[test]
fn tools_menu() {
    let mut t = T::new(&[("a.json", "{\"b\":1,\"a\":[2]}"), ("b.txt", "user name")], 120, 34);
    t.a.open(&t.path("a.json"), None);
    t.draw();
    t.click_on("Araçlar");
    assert!(t.screen().contains("Metin araçları…") && t.screen().contains("Seri monitör"));
    // Menüler arasında oklarla dönülür.
    t.keys("right");
    assert!(
        t.screen().contains("Yeni sekme") || t.screen().contains("Dosya bul"),
        "{}",
        t.screen()
    );
    t.keys("left");
    t.click_on("Metin araçları…");
    assert!(t.screen().contains("bütün dosya"), "{}", t.screen());
    t.text("girintile").keys("enter");
    assert_eq!(t.body(), "{\n  \"b\": 1,\n  \"a\": [\n    2\n  ]\n}");
    t.keys("ctrl+z");
    assert_eq!(t.body(), "{\"b\":1,\"a\":[2]}");
    t.a.open(&t.path("b.txt"), None);
    t.keys("shift+right shift+right shift+right shift+right");
    t.a.run(Command::TextTools);
    t.draw();
    assert!(t.screen().contains("seçim") && t.screen().contains("dXNlcg=="), "{}", t.screen());
    t.text("büyük").keys("enter");
    assert_eq!(t.body(), "USER name");
}

/// SSH alanı baştan sona: liste, parola, yol seçimi, klasör, dosya, terminal, çalıştırma, kopma, oturum.
#[cfg(target_os = "linux")]
#[test]
fn ssh_workspace() {
    use crate::remote::tests as far;
    let Some(server) = far::server() else { return };
    let _turn = far::GATE.lock().unwrap_or_else(|e| e.into_inner());
    far::forget("kilitli");
    let d = tempfile::tempdir().unwrap();
    let root = real(&d);
    std::fs::create_dir_all(root.join("alt/iç")).unwrap();
    std::fs::write(root.join("alt/a.py"), "print('uzak', 6 * 7)\n").unwrap();
    std::fs::write(root.join("alt/iç/b.txt"), "b\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.add(None, (120, 34));
    s.sh.app().cfg.shell = Some("/bin/sh".into());
    let until = |s: &mut S, what: &str, secs: u64, f: &dyn Fn(&mut S) -> bool| {
        let end = Instant::now() + Duration::from_secs(secs);
        while !f(s) {
            let toast = s.sh.app().toast.as_ref().map(|t| t.0.clone());
            assert!(Instant::now() < end, "olmadı: {what} {toast:?}\n{}", s.screen());
            if let Some(t) = toast {
                eprintln!("{what}: {t}");
            }
            if let Ok((i, m)) = s.rx.recv_timeout(Duration::from_millis(50)) {
                s.sh.handle(i, m);
            }
            s.sh.tick();
        }
    };
    let key = |s: &mut S, k: &str| {
        for c in k.chars() {
            let c = if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) };
            s.sh.handle(0, Msg::Input(Event::Key(KeyEvent::new(c, KeyModifiers::NONE))));
        }
    };
    // Parolalı anahtarda soru terminalde yanıtlanır; yont parolayı görmez.
    s.act(Act::Cmd(Command::Ssh));
    assert!(s.screen().contains("deneme") && s.screen().contains("kilitli"), "{}", s.screen());
    key(&mut s, "kilitli\n");
    until(&mut s, "parola", 15, &|s| s.screen().contains("passphrase"));
    key(&mut s, "gizli söz\n");
    until(&mut s, "yol sorusu", 15, &|s| s.screen().contains("nasıl bağlanılsın?"));
    assert!(s.sh.app().terms.is_empty() && s.screen().contains("uzağa bir şey kurulmaz"));
    key(&mut s, "\n");
    until(&mut s, "klasörler", 15, &|s| s.screen().contains("✓ Bu klasörü aç: kilitli:~"));
    assert_eq!(State::load().ssh["kilitli"], crate::remote::Mode::Mount);
    // Yazılan yola gidilir, klasör açılır.
    key(&mut s, &format!("{}\n", root.display()));
    until(&mut s, "yol", 15, &|s| s.screen().contains(" alt"));
    key(&mut s, "alt\n");
    until(&mut s, "alt", 15, &|s| s.screen().contains("iç"));
    key(&mut s, "\n");
    until(&mut s, "alan", 20, &|s| !s.sh.app().empty && s.screen().contains("a.py"));
    assert!(s.screen().contains("⇄ alt · kilitli"), "{}", s.screen());
    let mount = s.sh.app().root.clone();

    // Klasör açılınca içi uzaktan gelir; dosya düzenlenip uzağa kaydedilir.
    s.act(Act::ToggleDir(mount.join("iç")));
    until(&mut s, "iç", 12, &|s| s.screen().contains("b.txt"));
    assert!(s.sh.app().open(&mount.join("iç/b.txt"), None));
    key(&mut s, "yeni ");
    let id = s.sh.app().current().unwrap();
    s.act(Act::Cmd(Command::Save));
    until(&mut s, "kayıt", 8, &|s| !s.sh.app().doc(id).unwrap().d.is_dirty());
    assert_eq!(std::fs::read_to_string(root.join("alt/iç/b.txt")).unwrap(), "yeni b\n");

    // Uzakta değişen dosyanın üstüne sorulmadan yazılmaz.
    std::fs::write(root.join("alt/iç/b.txt"), "onların\n").unwrap();
    key(&mut s, "k");
    s.act(Act::Cmd(Command::Save));
    until(&mut s, "çakışma", 12, &|s| s.sh.app().doc(id).unwrap().d.conflict);
    assert_eq!(std::fs::read_to_string(root.join("alt/iç/b.txt")).unwrap(), "onların\n");
    s.act(Act::Reload(id));

    // Terminal ve çalıştırma uzaktaki klasörde açılır.
    s.sh.app().cfg.shell = Some("/bin/sh".into());
    s.act(Act::TerminalIn(mount.join("iç")));
    key(&mut s, "echo \"<$SSH_CONNECTION>\" | cut -c1-5; pwd\n");
    until(&mut s, "uzak kabuk", 15, &|s| {
        let t = s.screen();
        t.contains("<127.") || t.contains("<::1")
    });
    until(&mut s, "klasör", 5, &|s| {
        s.screen().contains("alt/iç\n") || s.screen().contains("alt/iç ")
    });
    s.act(Act::TermClose(0));
    assert!(s.sh.app().open(&mount.join("a.py"), None));
    s.act(Act::Cmd(Command::Run));
    until(&mut s, "seçenek", 5, &|s| s.screen().contains("python"));
    key(&mut s, "\n");
    until(&mut s, "çıktı", 20, &|s| s.screen().contains("uzak 42"));
    s.act(Act::Cmd(Command::Debug));
    until(&mut s, "ileti", 3, &|s| s.screen().contains("hata ayıklama yok"));
    // Silme çöp kutusu olmadığını söyler.
    s.act(Act::AskDelete(mount.join("iç/b.txt")));
    assert!(s.screen().contains("geri alınamaz"), "{}", s.screen());
    s.sh.app().overlay = None;

    // Kopunca kayıt ertelenir, bağlantı gelince yazılır. Parolalı anahtar yeniden sorulur.
    s.sh.app().open(&mount.join("iç/b.txt"), None);
    server.stop();
    until(&mut s, "kopma", 25, &|s| !s.sh.app().far.link.as_ref().unwrap().up());
    key(&mut s, "x");
    let id = s.sh.app().current().unwrap();
    assert!(!s.sh.app().save(id, false) && s.sh.app().doc(id).unwrap().d.is_dirty());
    assert!(s.screen().contains("bağlantı gelince kaydedilecek"), "{}", s.screen());
    server.back();
    until(&mut s, "soru", 25, &|s| s.screen().contains("yeniden oturum açmanı istiyor"));
    key(&mut s, "\n");
    until(&mut s, "parola", 15, &|s| s.screen().contains("passphrase"));
    key(&mut s, "gizli söz\n");
    until(&mut s, "dönüş", 30, &|s| !s.sh.app().doc(id).unwrap().d.is_dirty());
    assert!(std::fs::read_to_string(root.join("alt/iç/b.txt")).unwrap().contains('x'));

    // Oturumda saklanır; kapanınca bağ çözülür, açılınca yeniden bağlanır ve sekmeler gelir.
    s.act(Act::SaveSession("uzak".into(), false));
    let saved = crate::sessions::Sessions::load().named["uzak"].clone();
    assert_eq!(saved.spaces[0].0, mount);
    s.sh.apps.clear();
    drop(s);
    let end = Instant::now() + Duration::from_secs(10);
    while crate::remote::mounted(&mount) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!crate::remote::mounted(&mount));
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.open_saved(Some("uzak".into()), saved, (120, 34));
    until(&mut s, "oturum", 25, &|s| s.sh.app().root == mount && !s.sh.app().docs.is_empty());
    assert_eq!(s.sh.app().current_path().unwrap(), mount.join("iç/b.txt"));
}

/// Docker sekmesi sahte bir `docker` ile: liste, düğmeler, sorular, süzme, compose ve satır düğmeleri.
#[cfg(unix)]
#[test]
fn docker_tab() {
    use crate::app::docker::Do;
    use std::os::unix::fs::PermissionsExt;
    let files = [
        ("compose.yaml", "services:\n  web:\n    image: nginx\n  db:\n    image: postgres\n"),
        ("Dockerfile", "ARG A=1\nFROM debian\nRUN true\n"),
        ("a.txt", "a\n"),
    ];
    let mut t = T::new(&files, 150, 36);
    let bin = t.path("sahte-docker");
    let log = t.path("log");
    // Çağrıları yazar; `stop` ve `start` sonraki listeyi değiştirir.
    let script = format!(
        r#"#!/bin/sh
echo "$*" >> {log}
up=running; [ -e {log}.stop ] && up=exited
case "$1" in
  ps) printf 'aaa1\tsite-web-1\tnginx:1.27\t%s\tUp 2 hours\t0.0.0.0:8080->80/tcp\tsite\tweb\t/p/site\t/p/site/compose.yaml\n' $up
      printf 'bbb2\teski\talpine\texited\tExited (0) 3 days ago\t\t\t\t\t\n';;
  images) printf 'i1\tnginx\t1.27\t50MB\t3 weeks ago\ni2\t<none>\t<none>\t9MB\t2 days ago\n';;
  volume) [ "$3" = -q ] && echo veri || printf 'veri\tlocal\nkayit\tlocal\n';;
  network) printf 'n1\tbridge\tbridge\nn2\tsite_default\tbridge\n';;
  stats) printf 'aaa1\t1.5%%\t34MiB / 7GiB\n';;
  stop) touch {log}.stop;;
  rm) echo "Error response from daemon: meşgul" >&2; exit 1;;
  logs) echo "gunluk satiri";;
  compose|build) echo "calisti: $*";;
  inspect) echo '[{{"Id": "aaa1"}}]';;
esac
"#,
        log = log.display()
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    t.a.state.update(|s| {
        s.programs.insert("docker".into(), bin);
    });
    let calls = |t: &T| t.read("log");
    t.a.run(Command::Docker);
    t.until("liste", |t| t.screen().contains("site-web-1"));
    let s = t.screen();
    assert!(
        s.contains("Kapsayıcılar 2")
            && s.contains("8080→80")
            && s.contains("compose · 1/1 çalışıyor"),
        "{s}"
    );
    // Açık klasörün henüz başlatılmamış projesi de görünür.
    assert!(s.contains("compose · henüz başlatılmadı"), "{s}");
    t.until("yük", |t| t.screen().contains("1.5%") && t.screen().contains("34MB"));
    // Düğme arka planda çalışır, liste yenilenir.
    let y = t.find("site-web-1").1;
    let row = |t: &T, y: u16| t.screen().lines().nth(y as usize).unwrap().to_string();
    let x = {
        let l = row(&t, y);
        unicode_width::UnicodeWidthStr::width(&l[..l.find("Durdur").unwrap()]) as u16
    };
    t.click(x + 1, y);
    t.until("durdu", |t| t.screen().contains("compose · 0/1 çalışıyor"));
    assert!(calls(&t).contains("stop aaa1"));
    // Delete sorar, hata söylenir. Enter menüyü açar.
    t.text("eski");
    assert!(t.screen().contains("⌕ eski▏") && !t.screen().contains("site-web-1"), "{}", t.screen());
    t.keys("delete");
    assert!(t.screen().contains("eski kapsayıcısı silinsin mi?") && !calls(&t).contains("rm "));
    t.keys("right enter");
    t.until("hata", |t| t.toast().contains("meşgul"));
    assert!(calls(&t).contains("rm bbb2"));
    t.keys("enter");
    assert!(t.screen().contains("Ayrıntılar") && t.screen().contains("Kimliğini kopyala"));
    t.keys("esc esc");
    // Bölümler: kullanılmayanlar işaretli, gömülü ağ silinemez.
    t.keys("tab");
    let s = t.screen();
    assert!(
        s.contains("nginx:1.27") && s.contains("50MB") && s.contains("Kullanılmayanları sil"),
        "{s}"
    );
    t.keys("tab");
    assert!(t.screen().contains("veri") && t.screen().contains("kullanılmıyor"));
    t.keys("tab enter");
    assert!(t.screen().contains("Ayrıntılar") && !t.screen().contains("Sil…"), "{}", t.screen());
    t.keys("esc down enter");
    assert!(t.screen().contains("Sil…"));
    t.keys("esc tab");
    // Günlük terminalde açılır, biten komutun çıktısı kullanıcı kapatana kadar durur.
    t.a.docker_do(Do::Term("x".into(), vec!["logs".into(), "aaa1".into()], true));
    t.until("günlük", |t| {
        t.screen().contains("gunluk satiri") && t.screen().contains("Bitti · Enter")
    });
    t.keys("enter");
    t.until("kapandı", |t| t.a.terms.is_empty());

    // Compose ve Dockerfile satırlarında düğme vardır; kaydedilmemiş dosya önce kaydedilir.
    t.a.open(&t.path("compose.yaml"), None);
    t.draw();
    let s = t.screen();
    assert!(s.contains("services:   ▶ Hepsini başlat") && s.contains("web:   ▶ Başlat"), "{s}");
    t.keys("ctrl+end").text("# son");
    let (x, y) = t.find("db:   ▶");
    t.click(x + 7, y);
    t.until("başladı", |t| t.screen().contains("calisti: compose"));
    assert!(
        t.read("compose.yaml").ends_with("# son") && calls(&t).contains("compose.yaml up -d db")
    );
    t.keys("enter");
    t.a.open(&t.path("Dockerfile"), None);
    t.draw();
    assert!(t.screen().contains("FROM debian   ▶ Derle"), "{}", t.screen());
    // Sekme görünmüyorken Docker yoklanmaz.
    t.settle();
    let n = calls(&t).lines().count();
    assert!(t.a.docker_deadline().is_none());
    std::thread::sleep(Duration::from_millis(300));
    t.a.tick();
    assert_eq!(calls(&t).lines().count(), n);
    // Oturumda sekme de saklanır.
    t.a.run(Command::Docker);
    let saved = t.a.session();
    assert!(saved.panes[0].tabs.iter().any(|x| x.kind == "docker"));
}

/// Portlar: bu sürecin açtığı kapı adıyla listelenir, kapatma sorar.
#[cfg(target_os = "linux")]
#[test]
fn ports_list() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let n = l.local_addr().unwrap().port();
    let mut t = T::new(&[("a.txt", "")], 110, 30);
    t.a.state.update(|s| {
        s.programs.insert("docker".into(), "/bin/false".into());
    });
    t.a.run(Command::Ports);
    t.until("liste", |t| t.a.overlay.is_some());
    t.text(&n.to_string());
    assert!(t.screen().contains("yalnızca bu bilgisayar"), "{}", t.screen());
    t.keys("enter");
    assert!(t.screen().contains(&format!("localhost:{n}")), "{}", t.screen());
    t.keys("down down enter");
    assert!(t.screen().contains("kapatılsın mı?"), "{}", t.screen());
}

/// Kayıtlı SSH tercihi listeden değiştirilir ve silinir; uzakta yont çalışmazsa bağlama yolu sunulur.
#[cfg(unix)]
#[test]
fn ssh_choice_can_be_changed() {
    use crate::remote::{Mode, local};
    let mut t = T::new(&[("a.txt", "")], 120, 30);
    let h = "pi@10.0.0.9";
    let far = local(h, "/home/pi/is");
    t.a.state.update(|s| {
        s.ssh.insert(h.into(), Mode::Remote);
        s.recent = vec![far, "/x".into()];
    });
    t.a.run(Command::Ssh);
    t.text("10.0.0.9");
    let s = t.screen();
    assert!(s.contains("uzakta yont çalışır"), "{s}");
    t.keys("f2");
    let s = t.screen();
    assert!(s.contains("nasıl bağlanılsın") && s.contains("Bu sunucunun kaydını sil"), "{s}");
    // Uzakta çalıştırma başarısız: eski tercih kalmaz.
    t.keys("esc");
    t.a.ssh_fallback(h.into(), "/home/pi/is".into(), "eski sürüm");
    assert!(t.a.state.ssh.is_empty());
    t.draw();
    let s = t.screen();
    assert!(
        s.contains("eski sürüm") && (s.contains("Klasörü bağla") || s.contains("sshfs")),
        "{s}"
    );
    t.keys("esc");
    // Delete sorar; kayıt ve son açılan uzak klasör gider, yerel klasör kalır.
    t.a.state.update(|s| {
        s.ssh.insert(h.into(), Mode::Remote);
    });
    t.a.run(Command::Ssh);
    t.text("10.0.0.9").keys("delete");
    assert!(t.screen().contains("kaydı silinsin mi?") && t.a.state.ssh.len() == 1);
    t.keys("right enter");
    assert!(t.a.state.ssh.is_empty() && t.toast().contains("kaydı silindi"));
    assert_eq!(crate::config::State::load().recent, [std::path::PathBuf::from("/x")]);
}

/// Anonim kullanım ve silme, ayarlar penceresinden.
#[test]
fn privacy_settings() {
    let mut t = T::new(&[("a.txt", "bir\n")], 120, 34);
    let disk =
        |n: &str| std::fs::read_to_string(crate::config::state_dir().join(n)).unwrap_or_default();
    t.a.state.update(|s| s.recent = vec!["/eski".into()]);
    t.keys("alt+y");
    t.click_on("Gizlilik");
    let s = t.screen();
    assert!(s.contains("Anonim kullanım") && s.contains("Her şeyi sil…"), "{s}");
    t.keys("home enter esc");
    assert!(crate::config::private() && t.screen().contains(" Anonim "), "{}", t.screen());
    // Açıkken yazılan metin, düzen ve geçmiş diske gitmez.
    t.a.open(&t.path("a.txt"), None);
    t.text("gizli metin");
    t.a.state.update(|s| s.recent.insert(0, "/gizli".into()));
    t.a.save_session();
    let root = t.a.root.clone();
    t.a.docs[0].d.write_recovery(&root).unwrap();
    assert!(!disk("state.json").contains("gizli") && disk("state.json").contains("eski"));
    assert!(!crate::config::state_dir().join("recovery").exists());
    t.a.run(Command::Private);
    t.draw();
    let badge = Hit::Act(Act::Cmd(Command::Private));
    assert!(!crate::config::private() && !t.a.hits.iter().any(|h| h.1 == badge));
    // Geçmişi silmek önce sorar.
    t.keys("alt+y");
    t.click_on("Gizlilik");
    t.click_on("Geçmişi sil…");
    assert!(t.screen().contains("Geçmiş silinsin mi?") && disk("state.json").contains("eski"));
    t.keys("right enter");
    assert!(!disk("state.json").contains("eski") && t.a.state.recent.is_empty());
    // Sıfırlanan ayar hemen varsayılanına döner.
    t.a.setting_write(&["line_numbers"], Some("false"));
    assert!(!t.a.cfg.line_numbers);
    t.a.wipe_ask(crate::wipe::Part::Settings);
    t.draw();
    t.keys("right enter");
    assert!(t.a.cfg.line_numbers && !crate::config::config_path().exists());
}

/// "Her şeyi sil" kaydedilmemiş dosya varken çalışmaz; çalışınca pencere kapanır ve düzen yeniden yazılmaz.
#[test]
fn wipe_everything_closes() {
    use crate::wipe::Part;
    let d = tempfile::tempdir().unwrap();
    let f = real(&d).join("a.txt");
    std::fs::write(&f, "a\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.add(Some(real(&d)), (100, 30));
    s.sh.app().open(&f, None);
    s.sh.app().current_doc().unwrap().d.buffer.insert("x");
    s.act(Act::Wipe(Part::All));
    assert!(!s.sh.quit && !s.sh.wipe && !crate::config::private());
    let id = s.sh.app().docs[0].d.id;
    assert!(s.sh.app().save(id, false));
    s.act(Act::Wipe(Part::All));
    assert!(s.sh.quit && s.sh.wipe);
    crate::wipe::all().unwrap();
    assert!(!crate::config::state_dir().exists());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "xa\n");
}

/// Boş oturum: adlı oturum olduğu gibi kalır, yeni pencere adsız başlar ve sonradan kaydedilir.
#[test]
fn blank_session() {
    use crate::sessions::Sessions;
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(a.path().join("a.txt"), "a\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut s = S { sh: shell::Shell::new(tx), rx };
    s.sh.add(Some(real(&a)), (120, 30));
    s.act(Act::SaveSession("iş".into(), false));
    let f = real(&a).join("a.txt");
    s.sh.app().open(&f, None);
    // Listeden açılır; kaydedilmemiş dosya varsa önce sorar.
    s.act(Act::Cmd(Command::OpenSession));
    assert!(s.screen().contains("+ Boş oturum"), "{}", s.screen());
    s.sh.app().overlay = None;
    s.sh.app().current_doc().unwrap().d.buffer.insert("x");
    s.act(Act::Cmd(Command::BlankSession));
    let t = s.screen();
    assert!(t.contains("iş oturumundan ayrılıp") && t.contains("Kaydedilmemiş: a.txt"), "{t}");
    s.sh.app().overlay = None;
    s.act(Act::BlankSession(Some(true)));
    assert!(s.sh.app().empty && s.sh.session.is_none() && s.sh.apps.len() == 1);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "xa\n");
    // Yeni klasör eski oturuma karışmaz.
    s.act(Act::AddSpace(real(&b)));
    s.sh.persist();
    let all = Sessions::load();
    assert_eq!(all.named["iş"].spaces.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), [real(&a)]);
    assert!(all.last.is_some_and(|l| l.0.is_none() && l.1.spaces[0].0 == real(&b)));
    // Adsız pencere kaydedilmeden boşaltılacaksa kaydetme yolu sunulur.
    s.act(Act::Cmd(Command::BlankSession));
    let t = s.screen();
    assert!(t.contains("bir oturuma kaydedilmemiş") && t.contains("Oturumu kaydet…"), "{t}");
    s.sh.app().overlay = None;
    s.act(Act::SaveSession("sonra".into(), false));
    assert_eq!(s.sh.session.as_deref(), Some("sonra"));
    s.act(Act::Cmd(Command::BlankSession));
    assert!(s.sh.app().empty && Sessions::load().named.len() == 2);
    s.act(Act::Cmd(Command::BlankSession));
    assert!(s.sh.app().toast.as_ref().is_some_and(|t| t.0.contains("zaten boş")));
}

/// Dosya listesi daha gelmeden tıklanan bağlantı var olan dosyayı açar; olmayanı sorar.
#[test]
fn links_work_before_files_are_listed() {
    let mut t = T::new(&[("d/a.md", "[bir](b.md) [iki](yok.md)\n"), ("d/b.md", "# B\n")], 100, 30);
    let link = |f: &str| crate::markdown::Target::Path { file: f.into(), heading: None };
    t.a.open(&t.path("d/a.md"), None);
    t.a.files = Default::default();
    t.a.follow_link(&link("b.md"));
    assert_eq!(t.a.current_path().unwrap(), t.path("d/b.md"));
    t.a.open(&t.path("d/a.md"), None);
    t.a.follow_link(&link("yok.md"));
    t.draw();
    assert!(t.screen().contains("yok.md yok. Oluşturulsun mu?"), "{}", t.screen());
}
