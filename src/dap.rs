//! Hata ayıklama protokolü (DAP) istemcisi: bağlantı, istek numaraları ve gelen mesajların ayrılması.

use crate::{Msg, Tx};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hata ayıklayıcıya nasıl bağlanılacağı.
#[derive(Debug, Clone, Default)]
pub struct Adapter {
    /// Başlatılacak program ve argümanları; boşsa yalnızca bağlanılır.
    pub cmd: Vec<OsString>,
    /// Çalışma klasörü.
    pub dir: PathBuf,
    /// Ek ortam değişkenleri.
    pub env: Vec<(String, OsString)>,
    /// Verilirse standart akış yerine bu yerel kapıdan konuşulur.
    pub port: Option<u16>,
    /// Verilirse bu yerel soketten konuşulur; program yont'un terminalinde açılırken beklenir.
    pub socket: Option<PathBuf>,
}

/// Bağlantının okunan ve yazılan ucu, bir de kapatması.
pub type Wire = (Box<dyn Read + Send>, Box<dyn Write + Send>, Box<dyn FnOnce() + Send>);

/// Yerel kapıya ya da sokete bağlanır.
pub fn connect(port: u16, socket: Option<&std::path::Path>) -> std::io::Result<Wire> {
    #[cfg(unix)]
    if let Some(p) = socket {
        let s = std::os::unix::net::UnixStream::connect(p)?;
        let (r, end) = (s.try_clone()?, s.try_clone()?);
        let close = move || drop(end.shutdown(std::net::Shutdown::Both));
        return Ok((Box::new(r), Box::new(s), Box::new(close)));
    }
    let _ = socket;
    let s = TcpStream::connect(("127.0.0.1", port))?;
    let _ = s.set_nodelay(true);
    let (r, end) = (s.try_clone()?, s.try_clone()?);
    let close = move || drop(end.shutdown(std::net::Shutdown::Both));
    Ok((Box::new(r), Box::new(s), Box::new(close)))
}

/// Yanıtı beklenen isteğin türü.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Tanışma ve yetenekler.
    Init,
    /// Programı başlatma.
    Launch,
    /// Değişen sınıfları çalışan Java programına aktarma.
    Redefine,
    /// Hazırlık bitti; bekleyen program şimdi başlatılabilir.
    Configured,
    /// Dosyanın breakpoint'leri.
    Breakpoints(PathBuf),
    /// Çağrı yığını.
    Stack,
    /// Seçili çağrının değişken grupları.
    Scopes,
    /// Bir grubun ya da değişkenin içi: ağaçtaki yeri ve kaçıncı deneme olduğu.
    Vars(Vec<usize>, u8),
    /// Bir ifadenin değeri.
    Eval(String),
    /// Programı durduran hatanın açıklaması.
    Why,
    /// Adım ya da sürdürme; olmazsa program durmuş kalır.
    Step,
    /// İşlemcinin yazmaçları.
    Regs,
    /// Yığının başı.
    Stack2,
    /// Durulan yerin hangi fonksiyonda olduğu.
    Symbol,
    /// Makine kodu.
    Code,
    /// Bellekten bir parça.
    Memory,
    /// Yanıtında yapılacak iş olmayan istek.
    Other,
}

/// Hata ayıklayıcıdan gelen, oturumu ilgilendiren mesaj.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// İsteğin sonucu ya da hata açıklaması.
    Reply(Ask, Result<Value, String>),
    /// Olay: adı ve içeriği.
    Event(String, Value),
    /// Hata ayıklayıcının bizden istediği iş: numarası, adı, argümanları.
    Request(i64, String, Value),
}

/// Çalışan bir hata ayıklayıcıyla bağlantı.
pub struct Client {
    /// Mesajları ayıran kimlik.
    pub id: u64,
    /// Bildirdiği yetenekler.
    pub caps: Value,
    /// Yazan iş parçacığının kuyruğu.
    tx: Sender<Value>,
    /// Bizim başlattığımız süreç.
    child: Option<Child>,
    /// Son mesaj numarası.
    next: i64,
    /// Yanıt bekleyen istekler.
    asked: HashMap<i64, Ask>,
    /// Bağlanamama nedeni ya da hata çıktısının sonu.
    errors: Arc<Mutex<String>>,
}

/// Gelen mesajları arayüze iletir; bağlantı kapanınca `None` gönderir.
fn listen(id: u64, from: impl Read, out: &Tx) {
    let mut r = BufReader::new(from);
    while let Some(v) = crate::lsp::read_msg(&mut r) {
        if out.send(Msg::Dap { id, msg: Some(v) }).is_err() {
            return;
        }
    }
    let _ = out.send(Msg::Dap { id, msg: None });
}

/// Kuyruktaki mesajları sırayla yazar.
fn talk(mut to: impl Write, rx: &std::sync::mpsc::Receiver<Value>) {
    for v in rx {
        let b = v.to_string();
        let r = write!(to, "Content-Length: {}\r\n\r\n{b}", b.len()).and_then(|()| to.flush());
        if r.is_err() {
            return;
        }
    }
}

impl Client {
    /// Hata ayıklayıcıyı başlatır ya da açık olana bağlanır. Bağlanana kadar istekler kuyrukta bekler.
    pub fn start(id: u64, a: &Adapter, out: Tx) -> Result<Self, String> {
        let errors = Arc::new(Mutex::new(String::new()));
        let (tx, rx) = channel::<Value>();
        let mut child = None;
        if let Some((program, args)) = a.cmd.split_first() {
            let pipe = || if a.port.is_some() { Stdio::null() } else { Stdio::piped() };
            let mut c = Command::new(program)
                .args(args)
                .current_dir(&a.dir)
                .envs(a.env.iter().map(|(k, v)| (k, v)))
                .stdin(pipe())
                .stdout(pipe())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| crate::document::io_text(&e))?;
            let (e2, err) = (errors.clone(), BufReader::new(c.stderr.take().unwrap()));
            std::thread::spawn(move || {
                use std::io::BufRead;
                for l in err.lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
                    *e2.lock().unwrap() = l.chars().take(300).collect();
                }
            });
            if let (Some(i), Some(o)) = (c.stdin.take(), c.stdout.take()) {
                let out = out.clone();
                std::thread::spawn(move || listen(id, o, &out));
                std::thread::spawn(move || talk(i, &rx));
                return Ok(Self::with(id, tx, Some(c), errors));
            }
            child = Some(c);
        }
        let (port, own) = (a.port.unwrap_or(0), child.is_some());
        let e2 = errors.clone();
        let (socket, wait) = (a.socket.clone(), own || a.socket.is_some());
        std::thread::spawn(move || {
            // Kendi başlattığımız program açılana kadar beklenir; açık olana tek deneme yeter.
            let end = Instant::now() + Duration::from_secs(if wait { 40 } else { 0 });
            let (r, w, close) = loop {
                match connect(port, socket.as_deref()) {
                    Ok(s) => break s,
                    Err(_) if Instant::now() < end => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(e) => {
                        *e2.lock().unwrap() = crate::document::io_text(&e);
                        let _ = out.send(Msg::Dap { id, msg: None });
                        return;
                    }
                }
            };
            std::thread::spawn(move || listen(id, r, &out));
            talk(w, &rx);
            close();
        });
        Ok(Self::with(id, tx, child, errors))
    }

    /// Alanları hazırlar.
    fn with(id: u64, tx: Sender<Value>, child: Option<Child>, errors: Arc<Mutex<String>>) -> Self {
        Self { id, caps: Value::Null, tx, child, next: 0, asked: HashMap::new(), errors }
    }

    /// İstek gönderir; yanıtı `Event::Reply` olarak gelir.
    pub fn ask(&mut self, what: Ask, command: &str, args: Value) {
        self.next += 1;
        self.asked.insert(self.next, what);
        let _ = self.tx.send(json!({
            "seq": self.next, "type": "request", "command": command, "arguments": args
        }));
    }

    /// Hata ayıklayıcının isteğini yanıtlar.
    pub fn answer(&mut self, seq: i64, command: &str, r: Result<Value, String>) {
        self.next += 1;
        let mut v = json!({
            "seq": self.next, "type": "response", "request_seq": seq,
            "command": command, "success": r.is_ok()
        });
        match r {
            Ok(b) => v["body"] = b,
            Err(e) => v["message"] = e.into(),
        }
        let _ = self.tx.send(v);
    }

    /// Gelen mesajı ayırır. Beklenmeyen mesaj yok sayılır.
    pub fn handle(&mut self, v: &Value) -> Option<Event> {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        match v["type"].as_str()? {
            "response" => {
                let a = self.asked.remove(&v["request_seq"].as_i64()?)?;
                if v["success"].as_bool() == Some(true) {
                    if a == Ask::Init {
                        self.caps = v["body"].clone();
                    }
                    return Some(Event::Reply(a, Ok(v["body"].clone())));
                }
                // Açıklama `{ad}` yer tutuculu olabilir; değerleri yanında gelir.
                let e = &v["body"]["error"];
                let mut m = e["format"].as_str().map_or_else(|| text("message"), String::from);
                for (k, x) in e["variables"].as_object().into_iter().flatten() {
                    m = m.replace(&format!("{{{k}}}"), x.as_str().unwrap_or(""));
                }
                Some(Event::Reply(a, Err(m)))
            }
            "event" => Some(Event::Event(text("event"), v["body"].clone())),
            "request" => {
                Some(Event::Request(v["seq"].as_i64()?, text("command"), v["arguments"].clone()))
            }
            _ => None,
        }
    }

    /// Yetenek bildirilmiş.
    pub fn can(&self, k: &str) -> bool {
        self.caps[k].as_bool() == Some(true)
    }

    /// Bağlantının neden koptuğu; bilinmiyorsa boş.
    pub fn failure(&self) -> String {
        self.errors.lock().unwrap().clone()
    }
}

impl Drop for Client {
    /// Programı da kapatmasını ister, kısa süre bekler, sonra zorla kapatır.
    fn drop(&mut self) {
        self.ask(Ask::Other, "disconnect", json!({"terminateDebuggee": true}));
        let Some(c) = &mut self.child else { return };
        let end = Instant::now() + Duration::from_millis(600);
        while Instant::now() < end && matches!(c.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yanıtlar isteğiyle eşleşir, hata açıklaması doldurulur, bilinmeyen yanıt yok sayılır.
    #[test]
    fn matches_replies() {
        let (tx, rx) = channel();
        let mut c = Client::with(1, tx, None, Default::default());
        c.ask(Ask::Init, "initialize", json!({}));
        c.ask(Ask::Stack, "stackTrace", json!({"threadId": 1}));
        assert_eq!(rx.recv().unwrap()["command"], "initialize");
        let ok =
            json!({"type": "response", "request_seq": 1, "success": true, "body": {"a": true}});
        assert_eq!(c.handle(&ok), Some(Event::Reply(Ask::Init, Ok(json!({"a": true})))));
        assert!(c.can("a") && !c.can("b") && c.handle(&ok).is_none());
        let bad = json!({"type": "response", "request_seq": 2, "success": false, "message": "x",
            "body": {"error": {"format": "yol {p} yok", "variables": {"p": "/a"}}}});
        assert_eq!(c.handle(&bad), Some(Event::Reply(Ask::Stack, Err("yol /a yok".into()))));
        let ev = json!({"type": "event", "event": "stopped", "body": {"threadId": 3}});
        let want = Event::Event("stopped".into(), json!({"threadId": 3}));
        assert_eq!(c.handle(&ev), Some(want));
    }
}
