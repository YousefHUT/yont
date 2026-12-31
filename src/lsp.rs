//! Dil sunucusu istemcisi: kurulu sunucuyu başlatır, JSON-RPC ile konuşur.

use crate::{Msg, Tx};
use crate::{f, s};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

/// (uzantılar, dil kimliği, komut)
const SERVERS: &[(&[&str], &str, &[&str])] = &[
    (&["rs"], "rust", &["rust-analyzer"]),
    (&["c", "h"], "c", &["clangd"]),
    (&["cpp", "hpp", "cc", "cxx", "hh", "ino"], "cpp", &["clangd"]),
    (&["py", "pyi"], "python", &["pyright-langserver", "--stdio"]),
    (&["ts", "mts", "cts"], "typescript", &["typescript-language-server", "--stdio"]),
    (&["tsx"], "typescriptreact", &["typescript-language-server", "--stdio"]),
    (&["js", "mjs", "cjs"], "javascript", &["typescript-language-server", "--stdio"]),
    (&["jsx"], "javascriptreact", &["typescript-language-server", "--stdio"]),
    (&["go"], "go", &["gopls"]),
    (&["lua"], "lua", &["lua-language-server"]),
    (&["cs"], "csharp", &["csharp-ls"]),
    (&["asm", "nasm", "fasm", "s"], "asm", &["asm-lsp"]),
];

/// Uzantının dili ve sunucu komutu; kullanıcının ayarı önce gelir.
pub fn server_for(
    ext: &str,
    user: &std::collections::BTreeMap<String, Vec<String>>,
) -> Option<(String, Vec<String>)> {
    let known = SERVERS.iter().find(|s| s.0.contains(&ext));
    let lang = known.map_or(ext, |s| s.1).to_string();
    let cmd = match user.get(ext) {
        Some(c) if c.is_empty() => return None, // Boş liste sunucuyu kapatır.
        Some(c) => c.clone(),
        None => known?.2.iter().map(|s| s.to_string()).collect(),
    };
    installed(&cmd[0]).then_some((lang, cmd))
}

/// Program kurulu.
fn installed(bin: &str) -> bool {
    if bin.contains(['/', '\\']) {
        return Path::new(bin).is_file();
    }
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p)
            .any(|d| exts.iter().any(|e| d.join(format!("{bin}{e}")).is_file()))
    })
}

// ---- konumlar ----

/// LSP sütunu UTF-16 birimidir.
pub fn to_utf16(line: &str, col: usize) -> usize {
    line.chars().take(col).map(char::len_utf16).sum()
}
/// UTF-16 konumunu karakter sırasına çevirir.
pub fn from_utf16(line: &str, units: usize) -> usize {
    let mut n = 0;
    line.chars()
        .take_while(|c| {
            let ok = n < units;
            n += c.len_utf16();
            ok
        })
        .count()
}

/// Yolu `file://` adresine çevirir.
pub fn uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if s.starts_with('/') { "file://" } else { "file:///" });
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `file://` adresini yola çevirir.
pub fn from_uri(u: &str) -> Option<PathBuf> {
    let s = u.strip_prefix("file://")?;
    let mut b = Vec::new();
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            b.push(v);
            i += 3;
        } else {
            b.push(raw[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(b).ok()?;
    Some(PathBuf::from(if cfg!(windows) { s.trim_start_matches('/').to_string() } else { s }))
}

/// Sunucunun kullandığı konum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    /// Satır, sıfırdan başlar.
    pub line: usize,
    /// UTF-16 birimiyle sütun.
    pub utf16: usize,
}

/// JSON'daki konumu okur.
fn pos(v: &Value) -> Pos {
    Pos {
        line: v["line"].as_u64().unwrap_or(0) as usize,
        utf16: v["character"].as_u64().unwrap_or(0) as usize,
    }
}

/// Sunucunun bildirdiği sorun.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    /// Başladığı yer.
    pub start: Pos,
    /// Bittiği yer.
    pub end: Pos,
    /// 1 hata, 2 uyarı, 3 bilgi, 4 ipucu.
    pub severity: u8,
    /// Açıklama.
    pub message: String,
}

/// Metinde yapılacak değişiklik.
#[derive(Debug, Clone, PartialEq)]
pub struct TextEdit {
    /// Başladığı yer.
    pub start: Pos,
    /// Bittiği yer.
    pub end: Pos,
    /// Yerine yazılacak metin.
    pub text: String,
}

/// Tamamlama önerisi.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Listede görünen ad.
    pub label: String,
    /// Türü ya da imzası.
    pub detail: String,
    /// Yazılacak metin.
    pub insert: String,
    /// Süzerken karşılaştırılan metin.
    pub filter: String,
    /// Sunucunun verdiği kesin değişiklik.
    pub edit: Option<TextEdit>,
    /// Ek değişiklikler, ör. otomatik içe aktarma.
    pub extra: Vec<TextEdit>,
    /// Protokoldeki tür numarası.
    pub kind: u8,
}

/// Dosyada bir yer.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    /// Dosya.
    pub path: PathBuf,
    /// Başladığı konum.
    pub start: Pos,
}

/// Sunucuya gönderilen isteğin türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Tanışma ve yetenekler.
    Init,
    /// Tamamlama önerileri.
    Completion,
    /// İmlecin altındaki adın açıklaması.
    Hover,
    /// Tanımın yeri.
    Definition,
    /// Kullanıldığı yerler.
    References,
    /// Yeniden adlandırma.
    Rename,
    /// Biçimlendirme.
    Format,
    /// Dosyadaki tanımlar.
    Symbols,
}

/// Sunucudan gelen, arayüzü ilgilendiren olay.
#[derive(Debug)]
pub enum Event {
    /// Sunucu kullanıma hazır.
    Ready,
    /// Dosyanın sorunları.
    Diagnostics(PathBuf, Vec<Diagnostic>),
    /// Tamamlama önerileri.
    Completion(Vec<Item>),
    /// Açıklama metni.
    Hover(String),
    /// Tanım ya da kullanım yerleri.
    Locations(Ask, Vec<Location>),
    /// Dosyalara uygulanacak değişiklikler.
    Edits(Ask, Vec<(PathBuf, Vec<TextEdit>)>),
    /// İstek başarısız oldu.
    Failed(Ask, String),
    /// Süren iş; `None` ise bitti.
    Busy(Option<String>),
    /// Dosyadaki tanımlar.
    Symbols(PathBuf, Vec<crate::outline::Entry>),
}

/// Çalışan bir dil sunucusuyla bağlantı.
pub struct Client {
    /// Mesajları ayıran kimlik.
    pub id: u64,
    /// Programın adı.
    pub name: String,
    /// Başlatma komutu.
    pub cmd: Vec<String>,
    /// Tanışma tamamlandı.
    pub ready: bool,
    /// Sunucunun bildirdiği yetenekler.
    caps: Value,
    /// Sunucuya yazan iş parçacığının kuyruğu.
    tx: Sender<Value>,
    /// Sunucu süreci.
    child: Child,
    /// Sıradaki istek numarası.
    next: u64,
    /// Yanıt bekleyen istekler.
    asked: HashMap<u64, (Ask, Option<PathBuf>)>,
    /// Hazır olmadan gönderilen bildirimler sırada bekler.
    queue: Vec<Value>,
    /// Sunucuda açık belgeler ve sürümleri.
    versions: HashMap<PathBuf, i64>,
    /// Python sunucusuna bildirilen yorumlayıcı.
    python: Option<PathBuf>,
    /// Sunucunun hata çıktısının sonu.
    errors: Arc<Mutex<String>>,
}

/// `Content-Length` başlıklı bir mesajı okur; bağlantı kapandıysa `None`.
pub fn read_msg(r: &mut impl BufRead) -> Option<Value> {
    let mut len = 0usize;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l).ok()? == 0 {
            return None;
        }
        let l = l.trim();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok()?;
        }
    }
    if len > 256 << 20 {
        return None;
    }
    let mut b = vec![0; len];
    r.read_exact(&mut b).ok()?;
    Some(serde_json::from_slice(&b).unwrap_or(Value::Null))
}

impl Client {
    /// Sunucuyu başlatır ve tanışma isteğini gönderir. `python` projenin yorumlayıcısıdır.
    pub fn start(
        id: u64,
        cmd: &[String],
        root: &Path,
        python: Option<&Path>,
        out: Tx,
    ) -> Result<Self, String> {
        let mut child = Command::new(&cmd[0])
            .args(&cmd[1..])
            .current_dir(root)
            .envs(
                python
                    .map(|p| crate::python::vars(p, std::env::var_os("PATH")))
                    .unwrap_or_default(),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        // Sunucu açılamazsa nedenini söyleyebilmek için hata çıktısının sonu tutulur.
        let errors = Arc::new(Mutex::new(String::new()));
        let (e2, stderr) = (errors.clone(), BufReader::new(child.stderr.take().unwrap()));
        std::thread::spawn(move || {
            for l in stderr.lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
                *e2.lock().unwrap() = l.chars().take(300).collect();
            }
        });
        let (tx, rx) = channel::<Value>();
        std::thread::spawn(move || {
            for v in rx {
                let b = v.to_string();
                if write!(stdin, "Content-Length: {}\r\n\r\n{b}", b.len())
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    return;
                }
            }
        });
        std::thread::spawn(move || {
            while let Some(v) = read_msg(&mut stdout) {
                if out.send(Msg::Lsp { id, msg: Some(v) }).is_err() {
                    return;
                }
            }
            let _ = out.send(Msg::Lsp { id, msg: None });
        });
        let mut c = Self {
            id,
            name: Path::new(&cmd[0]).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            cmd: cmd.to_vec(),
            ready: false,
            caps: Value::Null,
            tx,
            child,
            next: 1,
            asked: HashMap::new(),
            queue: Vec::new(),
            python: python.map(Path::to_path_buf),
            versions: HashMap::new(),
            errors,
        };
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": {"name": "yont"},
            "rootUri": uri(root),
            "workspaceFolders": [{"uri": uri(root), "name": root.file_name().unwrap_or_default().to_string_lossy()}],
            "capabilities": {
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "completion": {"completionItem": {"snippetSupport": false, "insertReplaceSupport": false}},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "definition": {"linkSupport": true},
                    "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                    "references": {}, "rename": {}, "formatting": {}, "publishDiagnostics": {}
                },
                "workspace": {"workspaceEdit": {"documentChanges": true}, "configuration": true, "workspaceFolders": true},
                "window": {"workDoneProgress": true}
            }
        });
        c.request(Ask::Init, "initialize", params, None);
        Ok(c)
    }

    /// İsteği gönderir ve yanıtını beklemeye alır.
    fn request(&mut self, a: Ask, method: &str, params: Value, path: Option<PathBuf>) {
        let id = self.next;
        self.next += 1;
        self.asked.insert(id, (a, path));
        self.post(
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
            a == Ask::Init,
        );
    }

    /// Yanıt beklemeyen bildirim gönderir.
    fn notify(&mut self, method: &str, params: Value) {
        self.post(json!({"jsonrpc": "2.0", "method": method, "params": params}), false);
    }

    /// Mesajı yazar; sunucu hazır değilse sıraya koyar.
    fn post(&mut self, v: Value, now: bool) {
        if self.ready || now {
            let _ = self.tx.send(v);
        } else {
            self.queue.push(v);
        }
    }

    /// Hiç açılamayan sunucu için kullanıcıya gösterilecek neden.
    pub fn failure(&self) -> String {
        let e = self.errors.lock().unwrap().clone();
        if self.name == "rust-analyzer" && e.contains("Unknown binary") {
            return s!(
                "rust-analyzer kurulu değil. Kurmak için: rustup component add rust-analyzer",
                "rust-analyzer is not installed. To install: rustup component add rust-analyzer"
            )
            .into();
        }
        f!(
            "{} açılamadı{}{e}",
            "{} could not start{}{e}",
            self.name,
            if e.is_empty() { "" } else { ": " }; e)
    }

    /// Sunucu bu isteği destekliyor.
    pub fn supports(&self, a: Ask) -> bool {
        let k = match a {
            Ask::Init => return true,
            Ask::Completion => "completionProvider",
            Ask::Hover => "hoverProvider",
            Ask::Definition => "definitionProvider",
            Ask::References => "referencesProvider",
            Ask::Rename => "renameProvider",
            Ask::Format => "documentFormattingProvider",
            Ask::Symbols => "documentSymbolProvider",
        };
        !matches!(self.caps.get(k), None | Some(Value::Null | Value::Bool(false)))
    }

    /// Tamamlamayı kendiliğinden açan karakterler.
    pub fn triggers(&self) -> String {
        self.caps["completionProvider"]["triggerCharacters"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }

    /// Belgenin açıldığını bildirir.
    pub fn open(&mut self, p: &Path, lang: &str, text: &str) {
        if self.versions.insert(p.into(), 1).is_none() {
            self.notify("textDocument/didOpen", json!({"textDocument": {"uri": uri(p), "languageId": lang, "version": 1, "text": text}}));
        }
    }

    /// Belgenin yeni metnini gönderir.
    pub fn change(&mut self, p: &Path, text: &str) {
        let Some(v) = self.versions.get_mut(p) else { return };
        *v += 1;
        let v = *v;
        self.notify("textDocument/didChange", json!({"textDocument": {"uri": uri(p), "version": v}, "contentChanges": [{"text": text}]}));
    }

    /// Belgenin kaydedildiğini bildirir.
    pub fn saved(&mut self, p: &Path) {
        if self.versions.contains_key(p) {
            self.notify("textDocument/didSave", json!({"textDocument": {"uri": uri(p)}}));
        }
    }

    /// Belgenin kapandığını bildirir.
    pub fn close(&mut self, p: &Path) {
        if self.versions.remove(p).is_some() {
            self.notify("textDocument/didClose", json!({"textDocument": {"uri": uri(p)}}));
        }
    }

    /// Dışarıdan değişen dosyaları bildirir; AI yeni dosya yazınca sunucu görsün.
    pub fn files_changed(&mut self, paths: &[PathBuf]) {
        let v: Vec<Value> = paths
            .iter()
            .map(|p| json!({"uri": uri(p), "type": if p.exists() { 2 } else { 3 }}))
            .collect();
        self.notify("workspace/didChangeWatchedFiles", json!({"changes": v}));
    }

    /// Belge ve konum için istek gönderir.
    pub fn ask(&mut self, a: Ask, p: &Path, at: Pos, arg: Value) {
        let mut v = json!({"textDocument": {"uri": uri(p)}});
        if !matches!(a, Ask::Format | Ask::Symbols) {
            v["position"] = json!({"line": at.line, "character": at.utf16});
        }
        let m = match a {
            Ask::Completion => "completion",
            Ask::Hover => "hover",
            Ask::Definition => "definition",
            Ask::References => {
                v["context"] = json!({"includeDeclaration": true});
                "references"
            }
            Ask::Rename => {
                v["newName"] = arg;
                "rename"
            }
            Ask::Format => {
                v["options"] = arg;
                "formatting"
            }
            Ask::Symbols => "documentSymbol",
            Ask::Init => return,
        };
        self.request(a, &format!("textDocument/{m}"), v, Some(p.into()));
    }

    /// Gelen mesajı işler, arayüz olaylarına çevirir.
    pub fn handle(&mut self, v: Value) -> Vec<Event> {
        let method = v["method"].as_str().unwrap_or("");
        if !method.is_empty() {
            if !v["id"].is_null() {
                // Sunucunun sorularına boş ama geçerli yanıt verilir.
                let r = match method {
                    "workspace/configuration" => {
                        let items = v["params"]["items"].as_array();
                        let one = |i: &Value| match (&self.python, i["section"].as_str()) {
                            (Some(p), Some("python")) => json!({"pythonPath": p}),
                            _ => Value::Null,
                        };
                        Value::Array(items.into_iter().flatten().map(one).collect())
                    }
                    "workspace/applyEdit" => json!({"applied": false}),
                    _ => Value::Null,
                };
                let _ = self.tx.send(json!({"jsonrpc": "2.0", "id": v["id"], "result": r}));
                return Vec::new();
            }
            let p = &v["params"];
            return match method {
                "textDocument/publishDiagnostics" => {
                    let Some(path) = p["uri"].as_str().and_then(from_uri) else {
                        return Vec::new();
                    };
                    let d = p["diagnostics"]
                        .as_array()
                        .map(|a| a.iter().map(diagnostic).collect())
                        .unwrap_or_default();
                    vec![Event::Diagnostics(path, d)]
                }
                "$/progress" => {
                    let x = &p["value"];
                    let t = x["title"].as_str().or_else(|| x["message"].as_str()).map(String::from);
                    match x["kind"].as_str() {
                        Some("end") => vec![Event::Busy(None)],
                        Some(_) if t.is_some() => vec![Event::Busy(t)],
                        _ => Vec::new(),
                    }
                }
                _ => Vec::new(),
            };
        }
        let Some((a, path)) = v["id"].as_u64().and_then(|i| self.asked.remove(&i)) else {
            return Vec::new();
        };
        if !v["error"].is_null() {
            return vec![Event::Failed(a, v["error"]["message"].as_str().unwrap_or("hata").into())];
        }
        let r = &v["result"];
        match a {
            Ask::Init => {
                self.caps = r["capabilities"].clone();
                self.ready = true;
                let _ =
                    self.tx.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
                for q in std::mem::take(&mut self.queue) {
                    let _ = self.tx.send(q);
                }
                vec![Event::Ready]
            }
            Ask::Completion => {
                let a = r["items"].as_array().or_else(|| r.as_array());
                let mut v: Vec<(String, Item)> =
                    a.map(|a| a.iter().filter_map(item).collect()).unwrap_or_default();
                v.sort_by(|a, b| a.0.cmp(&b.0));
                vec![Event::Completion(v.into_iter().map(|x| x.1).collect())]
            }
            Ask::Hover => {
                let c = &r["contents"];
                let one = |c: &Value| {
                    c.as_str().or_else(|| c["value"].as_str()).unwrap_or("").to_string()
                };
                let s = c
                    .as_array()
                    .map_or_else(|| one(c), |a| a.iter().map(one).collect::<Vec<_>>().join("\n\n"));
                vec![Event::Hover(s)]
            }
            Ask::Definition | Ask::References => {
                let list = r
                    .as_array()
                    .cloned()
                    .unwrap_or_else(|| if r.is_null() { Vec::new() } else { vec![r.clone()] });
                let l = list
                    .iter()
                    .filter_map(|l| {
                        let u = l["uri"].as_str().or_else(|| l["targetUri"].as_str())?;
                        let rg = if l["range"].is_null() {
                            &l["targetSelectionRange"]
                        } else {
                            &l["range"]
                        };
                        Some(Location { path: from_uri(u)?, start: pos(&rg["start"]) })
                    })
                    .collect();
                vec![Event::Locations(a, l)]
            }
            Ask::Rename => {
                let mut out: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
                let edits = |v: &Value| {
                    v.as_array().map(|a| a.iter().map(edit).collect::<Vec<_>>()).unwrap_or_default()
                };
                if let Some(m) = r["changes"].as_object() {
                    out.extend(m.iter().filter_map(|(u, e)| Some((from_uri(u)?, edits(e)))));
                }
                for d in r["documentChanges"].as_array().into_iter().flatten() {
                    if let Some(p) = d["textDocument"]["uri"].as_str().and_then(from_uri) {
                        out.push((p, edits(&d["edits"])));
                    }
                }
                vec![Event::Edits(a, out)]
            }
            Ask::Symbols => {
                vec![Event::Symbols(path.unwrap_or_default(), crate::outline::from_lsp(r))]
            }
            Ask::Format => {
                let e = r.as_array().map(|a| a.iter().map(edit).collect()).unwrap_or_default();
                vec![Event::Edits(a, vec![(path.unwrap_or_default(), e)])]
            }
        }
    }
}

impl Drop for Client {
    /// Sunucuyu kapatır.
    fn drop(&mut self) {
        let _ = self.tx.send(json!({"jsonrpc": "2.0", "id": self.next, "method": "shutdown"}));
        let _ = self.tx.send(json!({"jsonrpc": "2.0", "method": "exit"}));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// JSON'daki sorunu okur.
fn diagnostic(d: &Value) -> Diagnostic {
    Diagnostic {
        start: pos(&d["range"]["start"]),
        end: pos(&d["range"]["end"]),
        severity: d["severity"].as_u64().unwrap_or(1) as u8,
        message: d["message"].as_str().unwrap_or("").to_string(),
    }
}

/// JSON'daki değişikliği okur.
fn edit(e: &Value) -> TextEdit {
    TextEdit {
        start: pos(&e["range"]["start"]),
        end: pos(&e["range"]["end"]),
        text: e["newText"].as_str().unwrap_or("").replace("\r\n", "\n"),
    }
}

/// Parçacık (`$1`, `${1:ad}`) destekleyemediğimizi bildirsek de gönderen sunucular için düz metne çevirir.
fn plain_snippet(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => out.extend(it.next()),
            '$' => {
                if it.peek() == Some(&'{') {
                    let body: String = it.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    out.push_str(body.split_once(':').map_or("", |b| b.1));
                } else {
                    while it.peek().is_some_and(char::is_ascii_digit) {
                        it.next();
                    }
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// JSON'daki öneriyi sıralama anahtarıyla okur.
fn item(v: &Value) -> Option<(String, Item)> {
    let label = v["label"].as_str()?.to_string();
    let snip = v["insertTextFormat"].as_u64() == Some(2);
    let fix = |s: String| if snip { plain_snippet(&s) } else { s };
    let edit_v = (!v["textEdit"].is_null() && !v["textEdit"]["range"].is_null()).then(|| {
        let mut e = edit(&v["textEdit"]);
        e.text = fix(e.text);
        e
    });
    let insert = edit_v
        .as_ref()
        .map(|e| e.text.clone())
        .unwrap_or_else(|| fix(v["insertText"].as_str().unwrap_or(&label).to_string()));
    let sort = v["sortText"].as_str().unwrap_or(&label).to_string();
    Some((
        sort,
        Item {
            detail: v["detail"]
                .as_str()
                .or_else(|| v["labelDetails"]["description"].as_str())
                .unwrap_or("")
                .replace('\n', " "),
            filter: v["filterText"].as_str().unwrap_or(&label).to_string(),
            extra: v["additionalTextEdits"]
                .as_array()
                .map(|a| a.iter().map(edit).collect())
                .unwrap_or_default(),
            kind: v["kind"].as_u64().unwrap_or(0) as u8,
            insert,
            edit: edit_v,
            label,
        },
    ))
}

/// Öneri türünün listede görünen adı.
pub fn kind_name(k: u8) -> &'static str {
    match k {
        2..=4 => s!("işlev", "function"),
        5 | 10 => s!("alan", "field"),
        6 => s!("değişken", "variable"),
        7 | 8 | 13 | 22 => s!("tür", "type"),
        9 => s!("modül", "module"),
        14 => s!("anahtar", "keyword"),
        15 => s!("kalıp", "snippet"),
        17 | 19 => s!("dosya", "file"),
        20 | 21 => s!("sabit", "constant"),
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Duration;

    /// UTF-16 ile karakter konumu birbirine çevrilir.
    #[test]
    fn utf16() {
        let l = "a🙂ğb";
        assert_eq!(to_utf16(l, 2), 3);
        assert_eq!(from_utf16(l, 3), 2);
        assert_eq!(from_utf16(l, 4), 3);
        assert_eq!(from_utf16(l, 99), 4);
    }

    /// Boşluklu ve Türkçe yol, adrese çevrilip geri dönünce aynı kalır.
    #[cfg(unix)]
    #[test]
    fn address_round_trip() {
        let p = Path::new("/a/İş dosyası#1.rs");
        assert_eq!(from_uri(&uri(p)).unwrap(), p);
        assert!(uri(p).contains("%20") && !uri(p).contains('#'));
    }

    /// Parçacık işaretleri düz metne iner.
    #[test]
    fn snippet() {
        assert_eq!(plain_snippet("f(${1:a}, $2)$0"), "f(a, )");
    }

    /// Sahte sunucuyla tanışma, sorun bildirimi ve yanıt akışı.
    #[cfg(unix)]
    #[test]
    fn fake_server() {
        // Yanıtları sabit bir betik; el sıkışma ve hata bildirimi akışını sınar.
        let t = tempfile::tempdir().unwrap();
        let s = t.path().join("s.sh");
        let m = |v: Value| {
            let b = v.to_string();
            format!("printf 'Content-Length: {}\\r\\n\\r\\n%s' '{b}'\n", b.len())
        };
        let body = format!(
            "#!/bin/sh\n{}{}sleep 0.2\n",
            m(json!({"jsonrpc":"2.0","id":1,"result":{"capabilities":{"hoverProvider":true}}})),
            m(
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":"file:///x.rs","diagnostics":[{"range":{"start":{"line":1,"character":2},"end":{"line":1,"character":3}},"severity":2,"message":"uyari"}]}})
            )
        );
        std::fs::write(&s, body).unwrap();
        let (tx, rx) = crate::test_channel();
        let mut c =
            Client::start(7, &["/bin/sh".into(), s.to_string_lossy().into()], t.path(), None, tx)
                .unwrap();
        let mut ev = Vec::new();
        while let Ok(Msg::Lsp { msg: Some(v), .. }) = rx.recv_timeout(Duration::from_secs(5)) {
            ev.extend(c.handle(v));
        }
        assert!(matches!(ev[0], Event::Ready));
        assert!(
            matches!(&ev[1], Event::Diagnostics(p, d) if p == Path::new("/x.rs") && d[0].message == "uyari" && d[0].severity == 2)
        );
        assert!(c.supports(Ask::Hover) && !c.supports(Ask::Format));
    }
}
