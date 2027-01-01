//! Palet, dosya bulma, soru ve onay kutuları.

use super::{Act, App};
use crate::keymap::Command;
use crate::project::fuzzy;
use crate::text::Buffer;
use crate::{f, s};
use std::path::{Path, PathBuf};

/// Açık listenin satırı.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Görünen metin.
    pub label: String,
    /// Sağdaki soluk açıklama ya da kısayol.
    pub detail: String,
    /// Seçilince yapılacak iş.
    pub act: Act,
}

impl Item {
    /// Yeni satır.
    pub fn new(label: impl Into<String>, detail: impl Into<String>, act: Act) -> Self {
        Self { label: label.into(), detail: detail.into(), act }
    }
}

/// Listenin türü; süzme ve tuşlar buna göre değişir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Dosya bulma; `>` ile komut, `:` ile satır moduna geçer.
    Files,
    /// Düz liste.
    List,
    /// Listede olmayan ad yazılırsa yeni dal oluşturur.
    Branches,
    /// Gezinirken uygulanır; vazgeçilirse bu temaya dönülür.
    Themes(&'static str),
    /// Klasör seçici.
    Folders,
    /// SSH sunucuları; listede olmayan adres de yazılabilir.
    Hosts,
    /// Uzaktaki klasör seçici.
    Far,
    /// Temalar ve dil paketleri; Delete siler.
    Manage,
    /// Delete tuşu seçili oturumu siler.
    Sessions,
    /// Listede olmayan metin komut olarak çalıştırılır.
    Run,
}

/// Aranabilir liste kutusu.
pub struct Picker {
    /// Listenin türü.
    pub kind: Kind,
    /// Başlık.
    pub title: String,
    /// Süzme alanı.
    pub query: Buffer,
    /// Bütün satırlar.
    pub items: Vec<Item>,
    /// Süzgeçten geçenler ve eşleşen harflerin yerleri.
    pub shown: Vec<(Item, Vec<u32>)>,
    /// Seçili satır.
    pub sel: usize,
    /// Üstteki satır.
    pub scroll: usize,
    /// Sağ tık menüsünün konumu.
    pub at: Option<(u16, u16)>,
    /// Üst menülerden biriyse sırası.
    pub menu: Option<usize>,
}

/// Giriş kutusunun neyi sorduğu.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Açılacak dosyanın yolu.
    OpenPath,
    /// Kaydedilecek yol: (belge, sonra kapat).
    SaveAs(u64, bool),
    /// Satır numarası.
    Line,
    /// Klasördeki yeni dosyanın adı.
    NewFile(PathBuf),
    /// Klasördeki yeni klasörün adı.
    NewDir(PathBuf),
    /// Dosyanın yeni adı.
    RenamePath(PathBuf),
    /// Koddaki adın yenisi.
    RenameSymbol,
    /// Oturumun adı.
    SessionName,
    /// Yeni açılacak oturumun adı.
    NewSession,
    /// Var olan oturumun yeni adı.
    RenameSession(String),
    /// Aracın yolu; seçenek sırasıyla.
    Program(usize),
    /// Vim'in `:` satırı.
    Vim,
    /// Verilen Python ile kurulacak ortamın adı.
    PythonEnv(PathBuf),
    /// Python'un yolu.
    PythonPath,
    /// Yeni temanın adı.
    ThemeName,
    /// Yeni dil paketinin adı.
    PackName,
    /// Ayarın yeni değeri.
    Setting(&'static str),
    /// Yeni hızlı notun adı.
    NoteName,
    /// Hex'te aranacak metin ya da baytlar.
    HexFind,
    /// Hex'te gidilecek adres.
    HexGoto,
    /// Yazmacın yeni değeri.
    Register(String),
    /// Bakılacak bellek adresi.
    Memory,
}

/// Tek satırlık giriş kutusu.
pub struct Prompt {
    /// Başlık.
    pub title: String,
    /// Yazı alanı.
    pub input: Buffer,
    /// Ne sorulduğu.
    pub ask: Ask,
    /// Alttaki açıklama.
    pub hint: String,
}

/// Düğmeli soru kutusu.
pub struct Confirm {
    /// Soru.
    pub text: String,
    /// Düğmeler ve yaptıkları iş.
    pub buttons: Vec<(String, Act)>,
    /// Seçili düğme.
    pub sel: usize,
}

/// Ekranın üstünde açılan kutu.
pub enum Overlay {
    /// Liste.
    Pick(Picker),
    /// Giriş.
    Prompt(Prompt),
    /// Soru.
    Confirm(Confirm),
    /// Hatırlatma notu.
    Note(super::notes::View),
    /// Ayarlar.
    Settings(super::settings::View),
}

impl Picker {
    /// Düz liste kurar.
    pub fn list(title: &str, items: Vec<Item>) -> Self {
        let mut p = Self {
            kind: Kind::List,
            title: title.into(),
            query: Buffer::from_text(""),
            items,
            shown: Vec::new(),
            sel: 0,
            scroll: 0,
            at: None,
            menu: None,
        };
        p.filter(&[], &[]);
        p
    }

    /// Satırları yazılan metne göre süzer.
    pub fn filter(&mut self, files: &[String], commands: &[Item]) {
        let q = self.query.text();
        let pick = |items: &[Item], q: &str| {
            fuzzy(items.iter().map(|i| i.label.as_str()), q, false, 300)
                .into_iter()
                .map(|(i, m)| (items[i].clone(), m))
                .collect::<Vec<_>>()
        };
        self.shown = match self.kind {
            Kind::Files if q.starts_with('>') => {
                pick(commands, q[1..].trim_start()).into_iter().collect()
            }
            Kind::Files if q.starts_with(':') => Vec::new(),
            Kind::Files => {
                // Son açılanlar üstte durur.
                let recent = self.items.iter().map(|i| i.label.as_str());
                let rest = files
                    .iter()
                    .map(String::as_str)
                    .filter(|f| !self.items.iter().any(|i| i.label == *f));
                let all: Vec<&str> = recent.chain(rest).collect();
                fuzzy(all.iter().copied(), &q, true, 200)
                    .into_iter()
                    .map(|(i, m)| {
                        (Item::new(all[i], "", Act::Open(PathBuf::from(all[i]), None)), m)
                    })
                    .collect()
            }
            Kind::List | Kind::Sessions | Kind::Manage | Kind::Themes(_) => pick(&self.items, &q),
            Kind::Folders if q.starts_with(['/', '~']) || Path::new(&q).is_absolute() => {
                super::menus::typed_folders(&q).into_iter().map(|i| (i, Vec::new())).collect()
            }
            // Süzerken "bu klasörü aç" ve ".." araya girmez.
            Kind::Folders if !q.is_empty() => pick(
                &self
                    .items
                    .iter()
                    .filter(|i| !i.label.starts_with(['✓', '.']))
                    .cloned()
                    .collect::<Vec<_>>(),
                &q,
            ),
            Kind::Folders => pick(&self.items, &q),
            Kind::Hosts => {
                let mut v = pick(&self.items, &q);
                let t = q.trim();
                if crate::remote::valid(t) && !self.items.iter().any(|i| i.label == t) {
                    let row =
                        Item::new(f!("Bağlan: {t}", "Connect: {t}"; t), "", Act::SshHost(t.into()));
                    v.push((row, Vec::new()));
                }
                v
            }
            // Yol yazılınca oraya gidilir; ad yazılınca alt klasörler süzülür.
            Kind::Far if q.starts_with(['/', '~']) => match self.items.first().map(|i| &i.act) {
                Some(Act::SshOpen(h, _)) => {
                    let row = Item::new(
                        f!("Klasöre git: {q}", "Go to folder: {q}"; q),
                        "",
                        Act::SshBrowse(h.clone(), q.clone()),
                    );
                    vec![(row, Vec::new())]
                }
                _ => Vec::new(),
            },
            Kind::Far if !q.is_empty() => {
                let own = |i: &&Item| !i.label.starts_with(['✓', '.']);
                pick(&self.items.iter().filter(own).cloned().collect::<Vec<_>>(), &q)
            }
            Kind::Far => pick(&self.items, &q),
            Kind::Run => {
                let mut v = pick(&self.items, &q);
                let t = q.trim();
                if !t.is_empty() && !self.items.iter().any(|i| i.label == t) {
                    let row = Item::new(
                        f!("Bu komutu çalıştır: {t}", "Run this command: {t}"; t),
                        "",
                        Act::RunCustom(t.into()),
                    );
                    v.push((row, Vec::new()));
                }
                v
            }
            Kind::Branches => {
                let mut v = pick(&self.items, &q);
                let name = q.trim().replace(' ', "-");
                if !name.is_empty() && !self.items.iter().any(|i| i.label == name) {
                    v.push((
                        Item::new(
                            f!("+ Yeni dal: {name}", "+ New branch: {name}"; name),
                            "",
                            Act::Branch(name, true),
                        ),
                        Vec::new(),
                    ));
                }
                v
            }
        };
        self.sel = 0;
        self.scroll = 0;
    }

    /// Seçimi taşır; ayraç satırları atlanır.
    pub fn step(&mut self, down: bool) {
        let n = self.shown.len();
        for _ in 0..n {
            self.sel = if down { self.sel + 1 } else { self.sel + n - 1 } % n;
            if self.shown[self.sel].0.label != super::menus::SEPARATOR {
                break;
            }
        }
    }
}

impl App {
    /// Komut paletinin satırları; imleç ve seçim komutları gösterilmez.
    pub fn command_items(&self) -> Vec<Item> {
        Command::ALL
            .iter()
            .filter(|c| !matches!(c.title_en().0, "Cursor" | "Select"))
            .map(|c| Item::new(c.text(), self.keys.label(*c), Act::Cmd(*c)))
            .collect()
    }

    /// Dosya bulma kutusunu açar; `>` ile komut paleti olur.
    pub fn open_finder(&mut self, prefix: &str) {
        let mut items = Vec::new();
        for d in self.docs.iter().rev() {
            if let Some(p) = &d.d.path
                && p.starts_with(&self.root)
            {
                let r = self.rel(p);
                items.push(Item::new(r.clone(), s!("açık", "open"), Act::Open(r.into(), None)));
            }
        }
        let mut p = Picker {
            kind: Kind::Files,
            title: s!("Dosya bul", "Find file").into(),
            query: Buffer::from_text(prefix),
            items,
            shown: Vec::new(),
            sel: 0,
            scroll: 0,
            at: None,
            menu: None,
        };
        let end = p.query.rope().len_chars();
        p.query.set_caret(end, false);
        p.filter(&self.files, &self.command_items());
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Açık listeyi yeniden süzer.
    pub fn refilter(&mut self) {
        let cmds = self.command_items();
        let files = self.files.clone();
        if let Some(Overlay::Pick(p)) = &mut self.overlay {
            p.filter(&files, &cmds);
        }
    }

    /// Ekrandaki noktada açılan menü.
    pub fn menu(&mut self, at: (u16, u16), items: Vec<Item>) {
        let mut p = Picker::list("", items);
        p.at = Some(at);
        self.overlay = Some(Overlay::Pick(p));
    }

    /// Giriş kutusu açar; ad değiştirirken uzantı seçilmez.
    pub fn prompt(&mut self, title: &str, value: &str, ask: Ask, hint: &str) {
        let mut input = Buffer::from_text(value);
        // Ad değiştirirken uzantı seçim dışında kalır.
        let end = value.chars().count();
        let stem = value
            .rfind('.')
            .filter(|i| *i > 0 && matches!(ask, Ask::RenamePath(_)))
            .map_or(end, |i| value[..i].chars().count());
        input.select(0..stem);
        self.overlay =
            Some(Overlay::Prompt(Prompt { title: title.into(), input, ask, hint: hint.into() }));
    }

    /// Soru kutusu açar.
    pub fn confirm(&mut self, text: impl Into<String>, buttons: Vec<(&str, Act)>) {
        self.overlay = Some(Overlay::Confirm(Confirm {
            text: text.into(),
            buttons: buttons.into_iter().map(|(s, a)| (s.to_string(), a)).collect(),
            sel: 0,
        }));
    }

    /// Çökmeden kalan metinleri geri yüklemeyi sorar.
    pub fn ask_recovery(&mut self) {
        let names: Vec<String> = self
            .recoveries
            .iter()
            .take(5)
            .map(|r| r.path.as_ref().map_or(s!("adsız", "untitled").into(), |p| self.rel(p)))
            .collect();
        let all = (0..self.recoveries.len()).collect();
        self.confirm(
            f!(
                "Önceki oturum kapanırken kaydedilmemiş metin kaldı:\n{}",
                "The previous session ended with unsaved text:\n{}",
                names.join("\n")
            ),
            vec![
                (s!("Geri yükle", "Restore"), Act::Recover(all)),
                (s!("Sil", "Delete"), Act::DropRecovery),
                (s!("Sonra", "Later"), Act::None),
            ],
        );
    }
}
