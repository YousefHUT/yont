//! yont: terminal kod editörü.

pub mod app;
pub mod cli;
pub mod config;
pub mod document;
pub mod git;
pub mod graph;
pub mod hex;
pub mod keymap;
pub mod lang;
pub mod lsp;
pub mod markdown;
pub mod outline;
pub mod packs;
pub mod preview;
pub mod project;
pub mod run;
pub mod sessions;
pub mod setup;
pub mod syntax;
pub mod terminal;
pub mod text;
pub mod theme;
pub mod window;

/// Arka plandaki işlerden ve kullanıcıdan ana döngüye gelen mesajlar.
pub enum Msg {
    /// Arka plan işinin sonucunu uygular.
    Done(Box<dyn FnOnce(&mut app::App) + Send>),
    Input(crossterm::event::Event),
    Highlight {
        doc: u64,
        version: u64,
        first: usize,
        lines: Vec<syntax::Spans>,
    },
    Files(std::sync::Arc<Vec<String>>),
    FsChanged(Vec<std::path::PathBuf>),
    Search {
        generation: u64,
        hits: Vec<project::Hit>,
        done: bool,
    },
    Term {
        id: u64,
        data: Vec<u8>,
    },
    TermExit {
        id: u64,
        code: u32,
    },
    /// `None`: sunucu kapandı.
    Lsp {
        id: u64,
        msg: Option<serde_json::Value>,
    },
    Graph(std::sync::Arc<graph::Graph>),
}

/// Çalışma alanının mesaj kutusu. Aynı anda birden çok alan açık olabilir; mesaj alanın kimliğini taşır.
#[derive(Clone)]
pub struct Tx {
    space: u64,
    tx: std::sync::mpsc::Sender<(u64, Msg)>,
}

impl Tx {
    pub fn new(space: u64, tx: std::sync::mpsc::Sender<(u64, Msg)>) -> Self {
        Self { space, tx }
    }

    /// Program kapanıyorsa `Err` döner.
    #[allow(clippy::result_unit_err)]
    pub fn send(&self, m: Msg) -> Result<(), ()> {
        self.tx.send((self.space, m)).map_err(drop)
    }
}

#[cfg(test)]
pub struct TestRx(std::sync::mpsc::Receiver<(u64, Msg)>);

#[cfg(test)]
impl TestRx {
    pub fn recv_timeout(
        &self,
        d: std::time::Duration,
    ) -> Result<Msg, std::sync::mpsc::RecvTimeoutError> {
        self.0.recv_timeout(d).map(|m| m.1)
    }
    pub fn try_recv(&self) -> Result<Msg, std::sync::mpsc::TryRecvError> {
        self.0.try_recv().map(|m| m.1)
    }
}

#[cfg(test)]
pub fn test_channel() -> (Tx, TestRx) {
    let (tx, rx) = std::sync::mpsc::channel();
    (Tx::new(0, tx), TestRx(rx))
}
