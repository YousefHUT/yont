//! Komutlar ve tuşlar. Her komutun eski (Türkçe) ayar adı, başlıkları ve varsayılan tuşları tek tabloda durur.

use crate::f;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;

/// Komut tablosunu `Command` türüne çevirir.
macro_rules! commands {
    ($($id:ident, $name:literal, $title:literal, $en:literal, [$($key:literal),*];)*) => {
        /// Tuşla, menüden ya da paletten çalıştırılabilen işler.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Command { $(#[doc = $title] $id),* }
        impl Command {
            /// Tablodaki sırayla bütün komutlar.
            pub const ALL: &'static [Command] = &[$(Command::$id),*];
            /// 0.5 ve öncesinin Türkçe ayar adı; eski ayar dosyaları çalışsın diye kabul edilir.
            fn old_name(self) -> &'static str { match self { $(Command::$id => $name),* } }
            /// Türkçe başlık: `Grup: iş`.
            fn title(self) -> &'static str { match self { $(Command::$id => $title),* } }
            /// İngilizce başlık: `Group: action`.
            fn english(self) -> &'static str { match self { $(Command::$id => $en),* } }
            /// Komutun koddaki adı.
            fn ident(self) -> &'static str { match self { $(Command::$id => stringify!($id)),* } }
            /// Varsayılan tuşlar; ilki menüde gösterilir.
            fn keys(self) -> &'static [&'static str] { match self { $(Command::$id => &[$($key),*]),* } }
        }
    };
}

commands! {
    Save, "kaydet", "Dosya: Kaydet", "File: Save", ["ctrl+s", "f2"];
    SaveAs, "farkli-kaydet", "Dosya: Farklı kaydet…", "File: Save as…", [];
    SaveAll, "tumunu-kaydet", "Dosya: Tümünü kaydet", "File: Save all", ["alt+s"];
    Open, "ac", "Dosya: Yol yazarak aç…", "File: Open by path…", ["ctrl+o"];
    FindFile, "dosya-bul", "Dosya: Projede dosya bul", "File: Find file in project", ["ctrl+p"];
    NewTab, "yeni-sekme", "Dosya: Yeni sekme", "File: New tab", ["ctrl+t"];
    CloseTab, "sekmeyi-kapat", "Sekme: Kapat", "Tab: Close", ["ctrl+q"];
    Quit, "cik", "yont: Çık", "yont: Quit", ["f10"];
    Palette, "komutlar", "yont: Komut paleti", "yont: Command palette", ["ctrl+e"];
    Help, "yardim", "yont: Kısayollar ve yardım", "yont: Shortcuts and help", ["f1", "ctrl+g"];
    Settings, "", "yont: Ayarlar…", "yont: Settings…", ["alt+y"];
    OpenConfig, "ayarlar", "yont: Ayar dosyasını aç", "yont: Open settings file", [];
    ToggleTheme, "tema", "Görünüm: Tema…", "View: Theme…", [];
    Language, "dil", "Görünüm: Dil…", "View: Language…", [];
    Minimap, "minimap", "Görünüm: Minimap", "View: Minimap", [];
    Menu, "menu", "yont: Menü", "yont: Menu", ["alt+m"];
    AddWorkspace, "calisma-alani-ekle", "Dosya: Çalışma alanı ekle…", "File: Add workspace…", [];
    Ssh, "", "Dosya: SSH'ye bağlan…", "File: Connect with SSH…", [];
    Private, "", "Dosya: Anonim kullanım", "File: Private mode", [];
    CloseWorkspace, "calisma-alanini-kapat", "Dosya: Çalışma alanını kapat", "File: Close workspace", [];
    OpenSession, "oturum-ac", "Dosya: Oturum aç…", "File: Open session…", ["alt+l"];
    BlankSession, "", "Dosya: Boş oturum aç", "File: Open an empty session", [];
    SaveSession, "oturum-kaydet", "Dosya: Oturumu kaydet…", "File: Save session…", [];
    FilterTree, "", "Dosya: Proje ağacında süz", "File: Filter the project tree", [];
    FileUndo, "", "Dosya: Son dosya işini geri al", "File: Undo the last file operation", [];
    RenameSession, "", "Dosya: Oturum adını değiştir…", "File: Rename session…", [];
    NextWorkspace, "sonraki-alan", "Dosya: Sonraki çalışma alanı", "File: Next workspace", ["alt+e"];
    OpenExternal, "disarida-ac", "Dosya: Varsayılan programda aç", "File: Open in default program", [];
    Undo, "geri-al", "Düzen: Geri al", "Edit: Undo", ["ctrl+z"];
    Redo, "yinele", "Düzen: Yinele", "Edit: Redo", ["ctrl+y"];
    Cut, "kes", "Düzen: Kes", "Edit: Cut", ["ctrl+x"];
    Copy, "kopyala", "Düzen: Kopyala", "Edit: Copy", ["ctrl+c"];
    Paste, "yapistir", "Düzen: Yapıştır", "Edit: Paste", ["ctrl+v"];
    SelectAll, "tumunu-sec", "Düzen: Tümünü seç", "Edit: Select all", ["ctrl+a"];
    CutLine, "satiri-kes", "Düzen: Satırı kes", "Edit: Cut line", ["ctrl+k"];
    DuplicateLine, "satiri-cogalt", "Düzen: Satırı çoğalt", "Edit: Duplicate line", ["ctrl+d"];
    MoveLineUp, "satiri-yukari", "Düzen: Satırı yukarı taşı", "Edit: Move line up", ["alt+up"];
    MoveLineDown, "satiri-asagi", "Düzen: Satırı aşağı taşı", "Edit: Move line down", ["alt+down"];
    ToggleComment, "yorum", "Düzen: Yorum satırı yap / kaldır", "Edit: Toggle comment", ["alt+/", "ctrl+/", "ctrl+7"];
    Restructure, "yapiyi-duzelt", "Düzen: Yapıyı düzelt (yeniden girintile)", "Edit: Fix structure (reindent)", ["alt+i"];
    IndentSettings, "girinti", "Düzen: Girinti türü ve genişliği…", "Edit: Indentation type and width…", [];
    Backspace, "sil-sol", "Düzen: Soldakini sil", "Edit: Delete left", ["backspace", "shift+backspace"];
    Delete, "sil-sag", "Düzen: Sağdakini sil", "Edit: Delete right", ["delete"];
    DeleteWordLeft, "kelime-sil-sol", "Düzen: Soldaki kelimeyi sil", "Edit: Delete word left", ["ctrl+backspace", "ctrl+h", "alt+backspace"];
    DeleteWordRight, "kelime-sil-sag", "Düzen: Sağdaki kelimeyi sil", "Edit: Delete word right", ["ctrl+delete", "alt+delete", "alt+d"];
    Newline, "yeni-satir", "Düzen: Yeni satır", "Edit: New line", ["enter", "shift+enter"];
    Indent, "girinti-artir", "Düzen: Girintiyi artır", "Edit: Indent", ["tab"];
    Dedent, "girinti-azalt", "Düzen: Girintiyi azalt", "Edit: Outdent", ["shift+tab"];
    Left, "sol", "İmleç: Sol", "Cursor: Left", ["left"];
    Right, "sag", "İmleç: Sağ", "Cursor: Right", ["right"];
    Up, "yukari", "İmleç: Yukarı", "Cursor: Up", ["up"];
    Down, "asagi", "İmleç: Aşağı", "Cursor: Down", ["down"];
    WordLeft, "kelime-sol", "İmleç: Önceki kelime", "Cursor: Previous word", ["ctrl+left"];
    WordRight, "kelime-sag", "İmleç: Sonraki kelime", "Cursor: Next word", ["ctrl+right"];
    LineStart, "satir-basi", "İmleç: Satır başı", "Cursor: Line start", ["home", "alt+left"];
    LineEnd, "satir-sonu", "İmleç: Satır sonu", "Cursor: Line end", ["end", "alt+right"];
    DocStart, "dosya-basi", "İmleç: Dosya başı", "Cursor: File start", ["ctrl+home", "ctrl+up"];
    DocEnd, "dosya-sonu", "İmleç: Dosya sonu", "Cursor: File end", ["ctrl+end", "ctrl+down"];
    PageUp, "sayfa-yukari", "İmleç: Sayfa yukarı", "Cursor: Page up", ["pageup"];
    PageDown, "sayfa-asagi", "İmleç: Sayfa aşağı", "Cursor: Page down", ["pagedown"];
    SelLeft, "sec-sol", "Seçim: Sol", "Select: Left", ["shift+left"];
    SelRight, "sec-sag", "Seçim: Sağ", "Select: Right", ["shift+right"];
    SelUp, "sec-yukari", "Seçim: Yukarı", "Select: Up", ["shift+up"];
    SelDown, "sec-asagi", "Seçim: Aşağı", "Select: Down", ["shift+down"];
    SelWordLeft, "sec-kelime-sol", "Seçim: Önceki kelime", "Select: Previous word", ["ctrl+shift+left"];
    SelWordRight, "sec-kelime-sag", "Seçim: Sonraki kelime", "Select: Next word", ["ctrl+shift+right"];
    SelLineStart, "sec-satir-basi", "Seçim: Satır başına kadar", "Select: To line start", ["shift+home", "alt+shift+left"];
    SelLineEnd, "sec-satir-sonu", "Seçim: Satır sonuna kadar", "Select: To line end", ["shift+end", "alt+shift+right"];
    SelDocStart, "sec-dosya-basi", "Seçim: Dosya başına kadar", "Select: To file start", ["ctrl+shift+home", "ctrl+shift+up"];
    SelDocEnd, "sec-dosya-sonu", "Seçim: Dosya sonuna kadar", "Select: To file end", ["ctrl+shift+end", "ctrl+shift+down"];
    SelPageUp, "sec-sayfa-yukari", "Seçim: Sayfa yukarı", "Select: Page up", ["shift+pageup"];
    SelPageDown, "sec-sayfa-asagi", "Seçim: Sayfa aşağı", "Select: Page down", ["shift+pagedown"];
    CaretNextMatch, "imlec-sonraki-es", "Çoklu imleç: Sonraki eş", "Multi-cursor: Next match", ["alt+n"];
    CaretUp, "imlec-ust", "Çoklu imleç: Üst satıra ekle", "Multi-cursor: Add above", ["alt+shift+up"];
    CaretDown, "imlec-alt", "Çoklu imleç: Alt satıra ekle", "Multi-cursor: Add below", ["alt+shift+down"];
    Escape, "vazgec", "İmleç: Seçimi ve ek imleçleri kaldır", "Cursor: Clear selection and extra cursors", ["esc", "alt+c"];
    Find, "bul", "Ara: Dosyada bul", "Search: Find in file", ["ctrl+f", "f7"];
    FindNext, "sonraki", "Ara: Sonraki sonuç", "Search: Next result", ["ctrl+n", "f3"];
    FindPrev, "onceki", "Ara: Önceki sonuç", "Search: Previous result", ["shift+f3", "alt+p"];
    Replace, "degistir", "Ara: Bul ve değiştir", "Search: Find and replace", ["ctrl+r"];
    ProjectSearch, "projede-ara", "Ara: Projede ara", "Search: Search project", ["alt+f"];
    GotoLine, "satira-git", "Gezin: Satır numarası…", "Go: Line number…", ["ctrl+l"];
    NextPane, "bolme-degistir", "Görünüm: Sonraki bölme", "View: Next pane", ["ctrl+w"];
    Split, "bol", "Görünüm: İkiye böl / birleştir", "View: Split / join", ["alt+v"];
    PrevTab, "onceki-sekme", "Sekme: Önceki", "Tab: Previous", ["alt+,", "ctrl+pageup"];
    NextTab, "sonraki-sekme", "Sekme: Sonraki", "Tab: Next", ["alt+.", "ctrl+pagedown"];
    TabLeft, "sekme-sola", "Sekme: Sola taşı", "Tab: Move left", ["alt+pageup"];
    TabRight, "sekme-saga", "Sekme: Sağa taşı", "Tab: Move right", ["alt+pagedown"];
    TabAcross, "sekme-karsiya", "Sekme: Öbür bölmeye taşı", "Tab: Move to the other pane", ["alt+w"];
    Sidebar, "kenar-paneli", "Görünüm: Kenar paneli", "View: Side panel", ["ctrl+b"];
    FullMenu, "tam-ekran-menu", "Görünüm: Tam ekran menü (dikey pencere)", "View: Full-screen menu (tall window)", [];
    VimMode, "", "Görünüm: Vim tuşları", "View: Vim keys", [];
    FocusNext, "odak", "Görünüm: Odağı değiştir", "View: Move focus", ["f6"];
    ToggleWrap, "satir-kaydir", "Görünüm: Satır kaydırma", "View: Line wrap", ["alt+z"];
    ToggleHidden, "gizli-dosyalar", "Dosyalar: Gizlileri göster / sakla", "Files: Show / hide hidden files", [];
    CollapseAll, "", "Dosyalar: Tüm klasörleri kapat", "Files: Collapse all folders", [];
    ShowFiles, "dosyalar", "Panel: Proje", "Panel: Project", ["alt+1"];
    ShowOutline, "ozet", "Panel: Özet", "Panel: Outline", ["alt+2"];
    ShowSearch, "arama-paneli", "Panel: Arama", "Panel: Search", ["alt+3"];
    ShowGit, "git-paneli", "Panel: Git", "Panel: Git", ["alt+4"];
    ShowGraph, "graf-paneli", "Panel: Bağlam grafı", "Panel: Context graph", ["alt+5"];
    ShowChanges, "degisiklikler", "Panel: Dosya değişimleri", "Panel: File changes", ["alt+6"];
    ShowProblems, "sorunlar", "Panel: Sorunlar", "Panel: Problems", ["alt+7"];
    ShowDebug, "", "Panel: Hata ayıklama", "Panel: Debug", ["alt+8"];
    Run, "calistir", "Çalıştır: Projeyi çalıştır / durdur", "Run: Start / stop the project", ["f5"];
    RunPick, "calistir-sec", "Çalıştır: Komut seç…", "Run: Choose a command…", ["shift+f5"];
    Debug, "", "Çalıştır: Hata ayıkla", "Run: Debug", ["ctrl+f5"];
    Breakpoint, "", "Hata ayıklama: Breakpoint koy / kaldır", "Debug: Toggle breakpoint", ["f9"];
    DebugContinue, "", "Hata ayıklama: Sürdür / duraklat (F5)", "Debug: Continue / pause (F5)", [];
    StepOver, "", "Hata ayıklama: Sonraki satır (F10)", "Debug: Step over (F10)", [];
    StepIn, "", "Hata ayıklama: İçine gir", "Debug: Step into", ["f11"];
    StepOut, "", "Hata ayıklama: Dışına çık", "Debug: Step out", ["shift+f11"];
    DebugStop, "", "Hata ayıklama: Durdur (Shift+F5)", "Debug: Stop (Shift+F5)", [];
    MachineCode, "", "Hata ayıklama: Makine kodunu göster", "Debug: Show machine code", [];
    Server, "", "Kod: Tamamlama sunucusu…", "Code: Completion server…", [];
    Tools, "", "yont: İndirilen araçlar…", "yont: Downloaded tools…", [];
    Docker, "", "Araçlar: Docker", "Tools: Docker", [];
    Ports, "", "Araçlar: Portlar…", "Tools: Ports…", [];
    TextTools, "", "Araçlar: Metin araçları…", "Tools: Text tools…", [];
    SerialMonitor, "", "Kart: Seri monitör…", "Board: Serial monitor…", [];
    AsmArch, "", "Assembly: İşlemciyi seç…", "Assembly: Choose the processor…", [];
    PythonEnv, "", "Python: Sürüm ve sanal ortam…", "Python: Version and environment…", [];
    Manage, "", "Dosya: Temalar, diller ve notlar…", "File: Themes, languages and notes…", [];
    AddTheme, "", "Görünüm: Yeni tema…", "View: New theme…", [];
    AddLanguage, "dil-ekle", "Dosya: Dil veya araç ekle…", "File: Add a language or tool…", [];
    Terminal, "terminal", "Terminal: Aç / kapat", "Terminal: Show / hide", ["alt+t"];
    NewTerminal, "yeni-terminal", "Terminal: Yeni sekme", "Terminal: New tab", [];
    CloseTerminal, "terminali-kapat", "Terminal: Sekmeyi kapat", "Terminal: Close tab", [];
    Preview, "onizleme", "Görünüm: Önizleme", "View: Preview", ["f4"];
    OpenHex, "hex-ac", "Görünüm: Hex olarak aç", "View: Open as hex", [];
    ToggleTask, "gorev", "Markdown: Görev kutusunu işaretle", "Markdown: Toggle task", ["alt+x"];
    AlignTable, "tablo-hizala", "Markdown: Tabloyu hizala", "Markdown: Align table", ["alt+a"];
    GotoDefinition, "tanima-git", "Kod: Tanıma veya bağlantıya git", "Code: Go to definition or link", ["f12"];
    GoBack, "geri-don", "Kod: Önceki konuma dön", "Code: Go back", ["alt+o"];
    References, "kullanimlar", "Kod: Kullanımları bul", "Code: Find uses", ["shift+f12", "alt+r"];
    Rename, "yeniden-adlandir", "Kod: Yeniden adlandır…", "Code: Rename…", ["f8"];
    Notes, "", "Notlar: Bu dosyanın hatırlatma notu", "Notes: Quick reference for this file", ["shift+f1", "alt+q"];
    AddNote, "", "Notlar: Yeni not…", "Notes: New note…", [];
    AllNotes, "", "Notlar: Bütün notlar…", "Notes: All notes…", [];
    Hover, "aciklama", "Kod: Açıklama göster", "Code: Show info", ["alt+h"];
    Complete, "tamamla", "Kod: Tamamla", "Code: Complete", ["ctrl+space"];
    NextProblem, "sonraki-sorun", "Kod: Sonraki sorun", "Code: Next problem", ["shift+f9"];
    CopyContext, "baglam-kopyala", "Graf: AI bağlamını kopyala", "Graph: Copy AI context", ["alt+b"];
    SendContext, "baglam-yapistir", "Graf: AI bağlamını terminale yapıştır", "Graph: Paste AI context into terminal", ["alt+g"];
    Commit, "commit", "Git: Commit…", "Git: Commit…", [];
    SwitchBranch, "dal", "Git: Dal değiştir / oluştur…", "Git: Switch / create branch…", [];
    GitPull, "pull", "Git: Pull", "Git: Pull", [];
    GitPush, "push", "Git: Push", "Git: Push", [];
    GitFetch, "fetch", "Git: Fetch", "Git: Fetch", [];
    DiffFile, "fark", "Git: Bu dosyanın farkı", "Git: Diff of this file", ["alt+u"];
    NextChange, "sonraki-degisiklik", "Git: Sonraki değişiklik", "Git: Next change", ["alt+j"];
    PrevChange, "onceki-degisiklik", "Git: Önceki değişiklik", "Git: Previous change", ["alt+k"];
}

impl Command {
    /// İngilizce başlık: (grup, iş).
    pub fn title_en(self) -> (&'static str, &'static str) {
        self.english().split_once(": ").unwrap_or(("yont", self.english()))
    }

    /// Seçili dildeki başlık: (grup, iş).
    pub fn parts(self) -> (&'static str, &'static str) {
        if !crate::lang::en() {
            return self.title().split_once(": ").unwrap_or(("yont", self.title()));
        }
        let (g, t) = self.title_en();
        (crate::lang::find(g), crate::lang::find(t))
    }

    /// Seçili dilde `Grup: iş` biçiminde başlık.
    pub fn text(self) -> String {
        let (g, t) = self.parts();
        format!("{g}: {t}")
    }

    /// Varsayılan tuşları.
    pub fn defaults(self) -> impl Iterator<Item = Key> {
        self.keys().iter().filter_map(|k| Key::parse(k))
    }

    /// Ayar dosyasındaki ad: `DeleteWordLeft` → `delete-word-left`.
    pub fn name(self) -> String {
        let mut s = String::new();
        for (i, c) in self.ident().chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                s.push('-');
            }
            s.push(c.to_ascii_lowercase());
        }
        s
    }
}

/// Tuş ve basılı tutulan değiştiriciler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(pub KeyCode, pub KeyModifiers);

impl Key {
    /// Terminaller aynı tuşu farklı bildirebilir; karşılaştırma için tek biçime indirir.
    pub fn from_event(e: &KeyEvent) -> Self {
        let mut m = e.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
        let code = match e.code {
            KeyCode::BackTab => {
                m |= KeyModifiers::SHIFT;
                KeyCode::Tab
            }
            KeyCode::Null => {
                m |= KeyModifiers::CONTROL;
                KeyCode::Char(' ')
            }
            KeyCode::Char(c) if c.is_alphabetic() => {
                if c.is_uppercase() {
                    m |= KeyModifiers::SHIFT;
                }
                KeyCode::Char(c.to_lowercase().next().unwrap_or(c))
            }
            KeyCode::Char(c) => {
                m -= KeyModifiers::SHIFT;
                KeyCode::Char(c)
            }
            c => c,
        };
        Self(code, m)
    }

    /// `ctrl+shift+left` gibi yazılmış tuşu çözer.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_lowercase();
        let (mods, key) = match s.rfind('+') {
            Some(i) if i + 1 < s.len() => (&s[..i], &s[i + 1..]),
            Some(i) if i > 0 => (s[..i].trim_end_matches('+'), "+"),
            _ => ("", s.as_str()),
        };
        let mut m = KeyModifiers::NONE;
        for p in mods.split('+').filter(|p| !p.is_empty()) {
            m |= match p {
                "ctrl" => KeyModifiers::CONTROL,
                "alt" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                _ => return None,
            };
        }
        let code = match key {
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" => KeyCode::PageUp,
            "pagedown" => KeyCode::PageDown,
            "enter" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" => KeyCode::Esc,
            "space" => KeyCode::Char(' '),
            "backspace" => KeyCode::Backspace,
            "delete" => KeyCode::Delete,
            "insert" => KeyCode::Insert,
            k if k.len() > 1 && k.starts_with('f') && k[1..].parse::<u8>().is_ok() => {
                KeyCode::F(k[1..].parse().ok()?)
            }
            k => {
                let mut it = k.chars();
                let c = it.next()?;
                if it.next().is_some() {
                    return None;
                }
                KeyCode::Char(c)
            }
        };
        Some(Self(code, m))
    }

    /// Ayar dosyasındaki yazılış, ör. `ctrl+shift+left`.
    pub fn name(&self) -> String {
        let mut s = String::new();
        for (m, n) in [
            (KeyModifiers::CONTROL, "ctrl+"),
            (KeyModifiers::ALT, "alt+"),
            (KeyModifiers::SHIFT, "shift+"),
        ] {
            if self.1.contains(m) {
                s.push_str(n);
            }
        }
        s + &match self.0 {
            KeyCode::Char(' ') => "space".into(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::F(n) => format!("f{n}"),
            c => format!("{c:?}").to_lowercase(),
        }
    }

    /// Kısayol olabilir: tek başına yazı ya da gezinme tuşu değildir.
    pub fn assignable(&self) -> bool {
        matches!(self.0, KeyCode::F(_))
            || self.1.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    }

    /// Menülerde görünen yazılış, ör. `Ctrl+Shift+←`.
    pub fn label(&self) -> String {
        let mut s = String::new();
        for (m, n) in [
            (KeyModifiers::CONTROL, "Ctrl+"),
            (KeyModifiers::ALT, "Alt+"),
            (KeyModifiers::SHIFT, "Shift+"),
        ] {
            if self.1.contains(m) {
                s.push_str(n);
            }
        }
        s + &match self.0 {
            KeyCode::Char(' ') => "Space".into(),
            KeyCode::Char(c) => c.to_uppercase().to_string(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            KeyCode::Left => "←".into(),
            KeyCode::Right => "→".into(),
            KeyCode::F(n) => format!("F{n}"),
            KeyCode::PageUp => "PgUp".into(),
            KeyCode::PageDown => "PgDn".into(),
            c => format!("{c:?}"),
        }
    }
}

/// Geçerli tuş atamaları.
pub struct Keymap {
    /// Tuştan komuta tablo.
    map: HashMap<Key, Command>,
    /// Komutun menüde gösterilecek tuşu ve yazılışı.
    labels: HashMap<Command, (Key, String)>,
}

impl Default for Keymap {
    /// Varsayılan tuşlar.
    fn default() -> Self {
        Self::new(&Default::default()).0
    }
}

impl Keymap {
    /// Kullanıcı ayarı varsayılanın üstüne yazılır. Hatalı kayıtlar uyarı olarak döner.
    pub fn new(user: &std::collections::BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut map = HashMap::new();
        for &c in Command::ALL {
            for k in c.keys() {
                map.insert(Key::parse(k).expect("varsayılan tuş"), c);
            }
        }
        let mut warn = Vec::new();
        for (k, v) in user {
            let Some(key) = Key::parse(k) else {
                warn.push(f!("tanınmayan tuş: {k}", "unknown key: {k}"; k));
                continue;
            };
            if v.is_empty() || v == "yok" || v == "none" {
                map.remove(&key);
            } else if let Some(&c) =
                Command::ALL.iter().find(|c| c.name() == *v || c.old_name() == v)
            {
                map.insert(key, c);
            } else {
                warn.push(f!("tanınmayan komut: {v}", "unknown command: {v}"; v));
            }
        }
        let mut labels = HashMap::new();
        for &c in Command::ALL {
            // Önce kullanıcının atadığı, yoksa tablodaki ilk geçerli tuş gösterilir.
            let own = user.keys().map(String::as_str);
            let all = own.chain(c.keys().iter().copied()).filter_map(Key::parse);
            if let Some(k) = all.into_iter().find(|k| map.get(k) == Some(&c)) {
                labels.insert(c, (k, k.label()));
            }
        }
        (Self { map, labels }, warn)
    }

    /// Basılan tuşun komutu.
    pub fn lookup(&self, e: &KeyEvent) -> Option<Command> {
        self.map.get(&Key::from_event(e)).copied()
    }

    /// Komutun tuşu; atanmamışsa boş.
    pub fn label(&self, c: Command) -> &str {
        self.labels.get(&c).map_or("", |k| &k.1)
    }

    /// Komutun gösterilen tuşu.
    pub fn key(&self, c: Command) -> Option<Key> {
        self.labels.get(&c).map(|k| k.0)
    }

    /// Tuşun bağlı olduğu komut.
    pub fn get(&self, k: Key) -> Option<Command> {
        self.map.get(&k).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yazılışı verilen tuşun komutu.
    fn cmd(s: &str) -> Option<Command> {
        let k = Key::parse(s).unwrap();
        Keymap::default().lookup(&KeyEvent::new(k.0, k.1))
    }

    /// Tasarımda söz verilen tuşlar doğru komuta gider.
    #[test]
    fn designed_shortcuts() {
        for (k, c) in [
            ("ctrl+s", Command::Save),
            ("ctrl+q", Command::CloseTab),
            ("ctrl+left", Command::WordLeft),
            ("ctrl+shift+right", Command::SelWordRight),
            ("delete", Command::Delete),
            ("ctrl+delete", Command::DeleteWordRight),
            ("ctrl+backspace", Command::DeleteWordLeft),
            ("ctrl+h", Command::DeleteWordLeft),
            ("tab", Command::Indent),
            ("shift+tab", Command::Dedent),
            ("alt+i", Command::Restructure),
            ("ctrl+p", Command::FindFile),
            ("ctrl+e", Command::Palette),
            ("alt+t", Command::Terminal),
            ("f6", Command::FocusNext),
            ("ctrl+space", Command::Complete),
            ("alt+,", Command::PrevTab),
        ] {
            assert_eq!(cmd(k), Some(c), "{k}");
        }
        assert_eq!(
            Keymap::default().lookup(&KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some(Command::Dedent)
        );
    }

    /// Aynı tuş iki komuta verilmemiştir.
    #[test]
    fn default_keys_do_not_clash() {
        let mut seen = HashMap::new();
        for &c in Command::ALL {
            for k in c.keys() {
                if let Some(o) = seen.insert(Key::parse(k).unwrap(), c) {
                    panic!("{k}: {o:?} ve {c:?}");
                }
            }
        }
    }

    /// Kullanıcının atamaları uygulanır; hatalı olanlar uyarı verir.
    #[test]
    fn user_keys() {
        let u =
            [("ctrl+s", "cik"), ("alt+q", "kaydet"), ("hop+x", "kaydet"), ("ctrl+u", "olmayan")];
        let (m, w) = Keymap::new(&u.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
        assert_eq!(
            m.lookup(&KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            Some(Command::Quit)
        );
        assert_eq!(w.len(), 2);
        assert_eq!(m.label(Command::Save), "Alt+Q");
    }
}
