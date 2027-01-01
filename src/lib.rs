//! yont: terminal kod editörü.

pub mod app;
pub mod asm;
pub mod cli;
pub mod config;
pub mod dap;
pub mod debug;
pub mod docker;
pub mod document;
pub mod fetch;
pub mod git;
pub mod godot;
pub mod graph;
pub mod handoff;
pub mod hex;
#[cfg(unix)]
pub mod hold;
pub mod hotswap;
pub mod java;
pub mod keymap;
pub mod lang;
pub mod lsp;
pub mod markdown;
pub mod mods;
pub mod notes;
pub mod outline;
pub mod packs;
pub mod ports;
pub mod preview;
pub mod project;
pub mod python;
pub mod remote;
pub mod ruby;
pub mod run;
pub mod serial;
pub mod servers;
pub mod sessions;
pub mod setup;
pub mod syntax;
pub mod terminal;
pub mod text;
pub mod textools;
pub mod theme;
pub mod tools;
pub mod vim;
pub mod window;
pub mod wipe;

/// Arka plandaki işlerden ve kullanıcıdan ana döngüye gelen mesajlar.
pub enum Msg {
    /// Arka plan işinin sonucunu uygular.
    Done(Box<dyn FnOnce(&mut app::App) + Send>),
    /// Klavye, fare ya da pencere olayı.
    Input(crossterm::event::Event),
    /// Renklendirilmiş satırlar.
    Highlight {
        /// Belgenin kimliği.
        doc: u64,
        /// Renklendirilen metnin sürümü; eskiyse atılır.
        version: u64,
        /// İlk satırın numarası.
        first: usize,
        /// Satırların renk parçaları.
        lines: Vec<syntax::Spans>,
    },
    /// Projedeki dosyaların güncel listesi.
    Files(std::sync::Arc<Vec<String>>),
    /// Diskte değişen yollar.
    FsChanged(Vec<std::path::PathBuf>),
    /// Uzak alandaki açık klasörlerin içeriği.
    Dirs(remote::Listing),
    /// Uzak alanın bağlantısı koptu ya da geri geldi.
    Link(remote::State),
    /// Proje aramasının bulduğu parça.
    Search {
        /// Aramanın sırası; yeni arama başlayınca eskisi atılır.
        generation: u64,
        /// Bulunan yerler.
        hits: Vec<project::Hit>,
        /// Arama bitti.
        done: bool,
    },
    /// Terminal çıktısı.
    Term {
        /// Terminalin kimliği.
        id: u64,
        /// Gelen baytlar.
        data: Vec<u8>,
    },
    /// Terminaldeki süreç bitti.
    TermExit {
        /// Terminalin kimliği.
        id: u64,
        /// Çıkış kodu.
        code: u32,
    },
    /// `None`: sunucu kapandı.
    Lsp {
        /// Sunucunun kimliği.
        id: u64,
        /// Sunucunun gönderdiği JSON.
        msg: Option<serde_json::Value>,
    },
    /// Hata ayıklayıcının mesajı; `None`: bağlantı kapandı.
    Dap {
        /// Oturumun kimliği.
        id: u64,
        /// Gelen JSON.
        msg: Option<serde_json::Value>,
    },
    /// Kurulan bağlam grafı.
    Graph(std::sync::Arc<graph::Graph>),
}

/// Çalışma alanının mesaj kutusu. Aynı anda birden çok alan açık olabilir; mesaj alanın kimliğini taşır.
#[derive(Clone)]
pub struct Tx {
    /// Mesajların ait olduğu alan.
    space: u64,
    /// Ana döngüye giden kanal.
    tx: std::sync::mpsc::Sender<(u64, Msg)>,
}

impl Tx {
    /// Alanın kimliğiyle etiketleyen mesaj kutusu kurar.
    pub fn new(space: u64, tx: std::sync::mpsc::Sender<(u64, Msg)>) -> Self {
        Self { space, tx }
    }

    /// Program kapanıyorsa `Err` döner.
    #[allow(clippy::result_unit_err)]
    pub fn send(&self, m: Msg) -> Result<(), ()> {
        self.tx.send((self.space, m)).map_err(drop)
    }
}

/// Testlerin mesajları okuduğu uç.
#[cfg(test)]
pub struct TestRx(std::sync::mpsc::Receiver<(u64, Msg)>);

#[cfg(test)]
impl TestRx {
    /// En çok `d` süre mesaj bekler.
    pub fn recv_timeout(
        &self,
        d: std::time::Duration,
    ) -> Result<Msg, std::sync::mpsc::RecvTimeoutError> {
        self.0.recv_timeout(d).map(|m| m.1)
    }
    /// Beklemeden mesaj alır.
    pub fn try_recv(&self) -> Result<Msg, std::sync::mpsc::TryRecvError> {
        self.0.try_recv().map(|m| m.1)
    }
}

/// Testler için mesaj kutusu ve okuma ucu.
#[cfg(test)]
pub fn test_channel() -> (Tx, TestRx) {
    let (tx, rx) = std::sync::mpsc::channel();
    (Tx::new(0, tx), TestRx(rx))
}
