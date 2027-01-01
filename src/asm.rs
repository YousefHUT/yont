//! Assembly: işlemci tablosu, yazım ve işlemci tanıma, derleme ve öykünücü tarifleri. Arayüzü bilmez.

use crate::run::{Env, quote};
use crate::{config, document, f, s};
use regex::Regex;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Tablodaki bir işlemci. Alanların anlamı `asm.toml` başında yazar.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arch {
    /// Komutlarda ve klasör adlarında geçen kısa ad.
    pub id: String,
    /// Arayüzdeki ad.
    pub name: String,
    /// ELF başlığındaki işlemci numarası.
    machine: u16,
    /// Adres genişliği.
    pub bits: u8,
    /// Baytlar büyükten küçüğe dizilir.
    big: bool,
    /// Bu işlemciyi belli eden satırlar.
    hint: String,
    /// Aynı ailenin türleri arasında bunu kesinleştiren satırlar.
    sure: String,
    /// İşlemcinin kendi derleyicisinin adları.
    gcc: Vec<String>,
    /// Derleyici bayrakları.
    flags: Vec<String>,
    /// clang hedefi.
    target: String,
    /// Program öykünücüsü.
    qemu: String,
    /// Kart öykünücüsünün komutu.
    pub board: String,
    /// Kartın bellek yerleşimi.
    memory: String,
    /// Satır yorumu işareti.
    pub comment: String,
    /// Yığın göstergesi.
    pub stack: String,
}

/// Tablo dosyası.
#[derive(Deserialize)]
struct Table {
    /// İşlemciler.
    arch: Vec<Arch>,
}

/// Bütün işlemciler: yont'unkiler ve kullanıcının eklediği `*.asm.toml` dosyaları.
pub fn all() -> &'static [Arch] {
    /// Bir kez okunmuş tablo.
    static A: OnceLock<Vec<Arch>> = OnceLock::new();
    A.get_or_init(|| {
        let read = |t: &str| toml::from_str::<Table>(t).map(|t| t.arch);
        let mut v = read(include_str!("asm.toml")).expect("asm.toml");
        for e in std::fs::read_dir(crate::packs::dir()).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().ends_with(".asm.toml") {
                let own = std::fs::read_to_string(e.path()).unwrap_or_default();
                for a in read(&own).unwrap_or_default() {
                    v.retain(|x| x.id != a.id);
                    v.push(a);
                }
            }
        }
        v
    })
}

/// Kısa adı verilen işlemci.
pub fn by_id(id: &str) -> Option<&'static Arch> {
    all().iter().find(|a| a.id == id)
}

/// Çeviricinin yazımı.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dialect {
    /// NASM.
    Nasm,
    /// flat assembler.
    Fasm,
    /// GNU `as`.
    Gnu,
    /// WebAssembly metni.
    Wat,
}

/// Uzantı bir assembly dosyasına ait.
pub fn is_asm(ext: &str) -> bool {
    matches!(ext, "asm" | "nasm" | "fasm" | "s" | "wat")
}

/// Düzenli ifade; bir kez derlenir. Bozuksa hiçbir şeyle eşleşmez.
fn regex(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| Regex::new(r"[^\s\S]").expect("kural"))
}

/// Dosyanın yazımı.
pub fn dialect(ext: &str, text: &str) -> Dialect {
    /// Yazımları ayıran satırlar.
    static R: OnceLock<[Regex; 3]> = OnceLock::new();
    let [fasm, nasm, gnu] = R.get_or_init(|| {
        [
            regex(r"(?im)^\s*(format\s+(elf|pe|mz|coff|ms|binary)|use(16|32|64)\s*$|segment\s+readable|entry\s+\w+\s*$)"),
            regex(r"(?im)^\s*(section\s+\.|global\s+\w|extern\s+\w|%(macro|define|include|assign)|\[?bits\s+\d|resb\b|default\s+rel)|\btimes\s+\d"),
            regex(r"(?im)^\s*\.(text|data|bss|globl|global|section|asciz|string|word|align|intel_syntax|syntax|option|set|equ)\b"),
        ]
    });
    match ext {
        "wat" => Dialect::Wat,
        "fasm" => Dialect::Fasm,
        "nasm" => Dialect::Nasm,
        "s" => Dialect::Gnu,
        _ if fasm.is_match(text) => Dialect::Fasm,
        _ if gnu.find_iter(text).count() > nasm.find_iter(text).count() => Dialect::Gnu,
        _ => Dialect::Nasm,
    }
}

/// Dosyanın yazıldığı işlemci için adaylar, en olasısı başta. Tek aday kesin demektir.
pub fn detect(ext: &str, text: &str) -> Vec<&'static Arch> {
    /// İşlemcilerin derlenmiş kuralları.
    static R: OnceLock<Vec<(Regex, Option<Regex>)>> = OnceLock::new();
    let rules = R.get_or_init(|| {
        let sure = |a: &Arch| (!a.sure.is_empty()).then(|| regex(&a.sure));
        all().iter().map(|a| (regex(&a.hint), sure(a))).collect()
    });
    let x86 = dialect(ext, text) != Dialect::Gnu;
    let lines: Vec<&str> = text.lines().take(2000).filter(|l| l.len() < 400).collect();
    let count = |r: &Regex| lines.iter().filter(|l| r.is_match(l)).count();
    let mut v: Vec<(usize, &Arch)> = all()
        .iter()
        .zip(rules)
        .filter(|(a, _)| !x86 || a.comment == ";" && a.id.starts_with("x86"))
        .map(|(a, (hint, sure))| {
            let extra = sure.as_ref().map_or(0, |r| 10 * count(r).min(5));
            (count(hint) + extra, a)
        })
        .filter(|x| x.0 > 0)
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let best = v.first().map_or(0, |x| x.0);
    v.retain(|x| x.0 == best);
    if v.is_empty() {
        // Hiç ipucu yoksa bilgisayarın kendi işlemcisi varsayılır.
        let own = all().iter().filter(|a| a.native());
        return own.filter(|a| !x86 || a.id.starts_with("x86")).take(1).collect();
    }
    v.into_iter().map(|x| x.1).collect()
}

/// Derlenmiş ELF dosyasının işlemcisi.
pub fn of_program(p: &Path) -> Option<&'static Arch> {
    use std::io::Read;
    let mut b = [0u8; 20];
    std::fs::File::open(p).ok()?.read_exact(&mut b).ok()?;
    if &b[..4] != b"\x7fELF" {
        return None;
    }
    let (bits, big) = (if b[4] == 2 { 64 } else { 32 }, b[5] == 2);
    let n = [b[18], b[19]];
    let machine = if big { u16::from_be_bytes(n) } else { u16::from_le_bytes(n) };
    all().iter().find(|a| a.machine == machine && (a.bits == bits || a.bits < 32) && a.big == big)
}

/// Dosyanın kendi başlangıç noktası mı var, yoksa C kütüphanesinin çağıracağı `main` mi.
fn uses_main(text: &str) -> bool {
    /// `main` ve `_start` etiketleri.
    static R: OnceLock<[Regex; 2]> = OnceLock::new();
    let [main, start] =
        R.get_or_init(|| [regex(r"(?m)^\s*_?main\s*:"), regex(r"(?m)^\s*_?start\s*:")]);
    main.is_match(text) && !start.is_match(text)
}

/// Derlenmiş programın çalıştırılacağı ya da hata ayıklanacağı yol.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    /// İlk çalışan araç; `{program}` yerine geçer.
    pub tool: String,
    /// Derleme komutu; araç ve dosya yer tutucularıyla.
    pub build: String,
    /// Çalıştırma komutu.
    pub run: String,
}

/// Derlenen programın yeri. İşlemcinin adı yoldan geri okunur.
pub fn output(id: &str) -> PathBuf {
    let name = if cfg!(windows) { "run.exe" } else { "run" };
    config::cache_dir().join("asm").join(id).join(name)
}

/// Programları Linux çekirdeğinin ELF biçimindedir; Android (Termux) de böyledir.
const ELF: bool = cfg!(any(target_os = "linux", target_os = "android"));

/// Komutun hangi işlemci için derlediği; assembly komutu değilse `None`.
pub fn of_command(cmd: &str) -> Option<&'static Arch> {
    all().iter().find(|a| cmd.contains(&*output(&a.id).to_string_lossy()))
}

/// Yol, kabuk için.
fn path(p: &Path) -> String {
    quote(&p.to_string_lossy())
}

impl Arch {
    /// Bilgisayarın kendi işlemcisi bunu doğrudan çalıştırır.
    pub fn native(&self) -> bool {
        match std::env::consts::ARCH {
            "x86_64" => self.id == "x86-64" || self.id == "x86-32" && !cfg!(target_os = "macos"),
            "aarch64" => self.id == "arm64",
            "riscv64" => self.id == "riscv64",
            _ => false,
        }
    }

    /// Programı çalıştıran öykünücü komutu; `debug` verilirse o yerel soketten yönetilmeyi bekler.
    pub fn runner(&self, out: &Path, debug: Option<&Path>) -> String {
        if !self.board.is_empty() {
            let cmd = self.board.replace("{out}", &path(out));
            let gdb = |p: &Path| format!(" -S -gdb unix:{},server=on,wait=off", path(p));
            return cmd + &debug.map(gdb).unwrap_or_default();
        }
        if self.native() && debug.is_none() {
            return path(out);
        }
        let gdb = debug.map(|p| format!("-g {} ", path(p))).unwrap_or_default();
        format!("{} {gdb}{}", self.qemu, path(out))
    }

    /// Kartın bağlama betiği; önbelleğe yazılır.
    fn script(&self) -> PathBuf {
        let p = output(&self.id).with_file_name("board.ld");
        let text = format!(
            "MEMORY {{ {} }}\nSECTIONS {{\n  .text : {{ KEEP(*(.vectors*)) KEEP(*(.isr_vector*)) KEEP(*(.vector*)) *(.text*) *(.rodata*) *(.progmem*) }} > FLASH\n  .data : {{ *(.data*) }} > RAM AT > FLASH\n  .bss (NOLOAD) : {{ *(.bss*) }} > RAM\n}}\n",
            self.memory
        );
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(Path::new("")));
        let _ = std::fs::write(&p, text);
        p
    }

    /// Dosyayı bu işlemci için derleme tarifi. Kurulu araçlara göre seçilir.
    pub fn recipe(&self, ext: &str, text: &str, env: &Env) -> Recipe {
        let out = output(&self.id);
        let _ = std::fs::create_dir_all(out.parent().unwrap_or(Path::new("")));
        let obj = out.with_extension("o");
        let (o, x) = (path(&obj), path(&out));
        let main = uses_main(text);
        let run = self.runner(&out, None);
        let done =
            |tool: &str, build: String| Recipe { tool: tool.into(), build, run: run.clone() };
        let link = || self.link(&o, &x, main, env);
        match dialect(ext, text) {
            Dialect::Nasm => {
                let format = match (self.bits, std::env::consts::OS) {
                    (64, "macos") => "macho64",
                    (64, "windows") => "win64",
                    (32, "windows") => "win32",
                    (64, _) => "elf64",
                    _ => "elf32",
                };
                let info = if ELF { " -F dwarf" } else { "" };
                done(
                    "nasm",
                    format!("{{program}} -f {format} -g{info} {{file}} -o {o} && {}", link()),
                )
            }
            Dialect::Fasm => {
                // `executable` biçiminde bağlama gerekmez.
                let object =
                    regex(r"(?im)^\s*format\s+(elf|elf64|ms\s*coff|ms64\s*coff)\s*(;.*)?$");
                if object.is_match(text) {
                    return done("fasm", format!("{{program}} {{file}} {o} && {}", link()));
                }
                let mark = if cfg!(unix) { format!(" && chmod +x {x}") } else { String::new() };
                done("fasm", format!("{{program}} {{file}} {x}{mark}"))
            }
            _ => self.gnu(&o, &x, main, env),
        }
    }

    /// x86 nesne dosyasını programa bağlayan komut.
    fn link(&self, o: &str, x: &str, main: bool, env: &Env) -> String {
        self.link_on(self.native(), o, x, main, env)
    }

    /// Bağlama komutu; `native` bilgisayarın işlemcisinin bu programı doğrudan çalıştırdığını söyler.
    fn link_on(&self, native: bool, o: &str, x: &str, main: bool, env: &Env) -> String {
        let wide = self.bits == 64;
        // ARM telefon ya da bilgisayarın kendi `cc`'si x86 nesnesini bağlayamaz.
        let foreign = ELF && !native;
        let cross = self.gcc.iter().find(|c| env.which(c).is_some());
        if let Some(cc) = cross.filter(|_| foreign && main) {
            let m = if wide { "" } else { " -m32" };
            return format!("{cc}{m} -static {o} -o {x}");
        }
        if !foreign && (main || !ELF) {
            let cc = if env.which("cc").is_some() { "cc" } else { "gcc" };
            let (m, pie) = (if wide { "" } else { " -m32" }, if ELF { " -no-pie" } else { "" });
            return format!("{cc}{m}{pie} {o} -o {x}");
        }
        let kind = if wide { "elf_x86_64" } else { "elf_i386" };
        let entry = if main { " -e main" } else { "" };
        let ld = if native && env.which("ld").is_some() { "ld" } else { "ld.lld" };
        format!("{ld} -m {kind}{entry} {o} -o {x}")
    }

    /// GNU yazımı: işlemcinin kendi derleyicisi, yoksa clang ve lld.
    fn gnu(&self, o: &str, x: &str, main: bool, env: &Env) -> Recipe {
        let out = output(&self.id);
        let board = !self.board.is_empty();
        let run = self.runner(&out, None);
        let own = self.native().then_some("cc").filter(|c| env.which(c).is_some());
        let cross = self.gcc.iter().map(String::as_str).find(|c| env.which(c).is_some());
        let flags: String = self.flags.iter().map(|f| format!(" {f}")).collect();
        let script = || if board { format!(" -T {}", path(&self.script())) } else { String::new() };
        let done =
            |tool: &str, build: String| Recipe { tool: tool.into(), build, run: run.clone() };
        if let Some(cc) = own.or(cross) {
            // Kendi başlangıcı olan programa C başlangıç kodu eklenmez.
            let bare = match (main, own.is_some()) {
                (false, _) if cfg!(target_os = "macos") => String::new(),
                (false, _) => format!(" -nostdlib -static{}", script()),
                (true, true) => " -no-pie".to_string(),
                (true, false) if board => String::new(),
                (true, false) => " -static".to_string(),
            };
            return done(cc, format!("{{program}} -g{flags}{bare} {{file}} -o {x}"));
        }
        // clang yalnızca kendi bayraklarının bir kısmını tanır; işlemci hedefte yazılıdır.
        let flags: String =
            self.flags.iter().filter(|f| *f != "-m32").map(|f| format!(" {f}")).collect();
        let link = if board { script() } else { String::new() };
        let entry = if main { "main" } else { "_start" };
        let build = format!(
            "{{program}} --target={}{flags} -g -c {{file}} -o {o} && ld.lld{link} -e {entry} {o} -o {x}",
            self.target
        );
        done("clang", build)
    }
}

/// Assembly dosyasının çalıştırma seçenekleri: görünen ad, araç ve komut. `chosen` kullanıcının seçimidir.
pub fn choices(file: &Path, chosen: Option<&str>, env: &Env) -> Vec<(String, String, String)> {
    let ext = document::ext_of(file);
    let text = std::fs::read_to_string(file).unwrap_or_default();
    if dialect(&ext, &text) == Dialect::Wat {
        let cmd = "{program} run {file}".to_string();
        return vec![("WebAssembly".into(), "wasmtime".into(), cmd)];
    }
    if let Some(v) = boot(&ext, &text) {
        return vec![v];
    }
    let mut list = detect(&ext, &text);
    if let Some(a) = chosen.and_then(by_id) {
        list = vec![a];
    }
    list.into_iter()
        .map(|a| {
            let r = a.recipe(&ext, &text, env);
            (a.name.clone(), r.tool, format!("{} && {}", r.build, r.run))
        })
        .collect()
}

/// Disketten açılan önyükleme programı: düz ikili çevrilir, sanal bilgisayarda başlatılır.
fn boot(ext: &str, text: &str) -> Option<(String, String, String)> {
    let r = regex(r"(?i)\borg\s+(0x7c00|7c00h)\b");
    if !r.is_match(text) {
        return None;
    }
    let out = path(&config::cache_dir().join("asm").join("boot.bin"));
    let _ = std::fs::create_dir_all(config::cache_dir().join("asm"));
    let (tool, build) = match dialect(ext, text) {
        Dialect::Nasm => ("nasm", format!("{{program}} -f bin {{file}} -o {out}")),
        Dialect::Fasm => ("fasm", format!("{{program}} {{file}} {out}")),
        _ => return None,
    };
    let name = s!("Önyükleme (sanal bilgisayar)", "Boot sector (virtual machine)");
    let run = format!("qemu-system-x86_64 -drive format=raw,file={out}");
    Some((name.into(), tool.into(), format!("{build} && {run}")))
}

/// Komuttaki, kurulu olmayan ilk araç için açıklama. Derleme başlamadan söylenir.
pub fn missing(cmd: &str, env: &Env) -> Option<String> {
    let part = |p: &str| p.trim().split(' ').next().unwrap_or("").to_string();
    let name = cmd.split(" && ").map(part).find(|w| {
        !w.is_empty()
            && !w.starts_with('{')
            && !w.contains(['/', '\\', '\'', '"'])
            && env.which(w).is_none()
    })?;
    Some(f!("{name} kurulu değil", "{name} is not installed"; name))
}

/// Etiket, makro ve sabitlerin adları ve satırları; yerel etiketler atlanır.
pub fn symbols(text: &str) -> Vec<(String, crate::outline::Kind, usize)> {
    use crate::outline::Kind;
    /// Tanım satırları: etiket, makro, sabit.
    static R: OnceLock<[Regex; 4]> = OnceLock::new();
    let [label, macros, constant, function] = R.get_or_init(|| {
        [
            regex(r"^\s*([A-Za-z_?@][\w$?@.]*)\s*:"),
            regex(r"(?i)^\s*(?:%i?macro|\.macro|macro)\s+(\w+)|^\s*(\w+)\s+macro\b"),
            regex(r"(?i)^\s*(?:%i?define|#define|\.equ|\.set)\s+([\w.]+)|^\s*(\w+)\s+equ\b|^\s*(\w+)\s*=\s*[^=]"),
            regex(r"^\s*\(\s*(?:func|global|memory|table)\s+(\$[\w.]+)"),
        ]
    });
    let name = |c: regex::Captures| {
        c.iter().skip(1).flatten().next().map(|m| m.as_str().to_string()).unwrap_or_default()
    };
    let mut v = Vec::new();
    for (i, l) in text.lines().enumerate().filter(|(_, l)| l.len() < 1000) {
        let hit = [
            (macros, Kind::Module),
            (constant, Kind::Const),
            (function, Kind::Func),
            (label, Kind::Func),
        ]
        .into_iter()
        .find_map(|(r, k)| Some((name(r.captures(l)?), k)));
        if let Some((n, k)) = hit.filter(|h| !h.0.is_empty() && !h.0.starts_with(".L")) {
            v.push((n, k, i));
        }
    }
    v
}

/// Testler; işlemci programlarını oturum testleri de kullanır.
#[cfg(test)]
pub mod tests {
    use super::*;

    /// Her işlemcinin 5+7 hesaplayıp sonucuyla çıkan programı; `cok` klasöründeki denemelerin aynısı.
    pub const PROGRAMS: &[(&str, &str)] = &[
        ("x86-64", "mov $5, %edi\nadd $7, %edi\nmov $60, %eax\nsyscall\n"),
        ("x86-32", "mov $5, %ebx\nadd $7, %ebx\nmov $1, %eax\nint $0x80\n"),
        ("riscv64", "li a0, 5\naddi a0, a0, 7\nsd zero, -8(sp)\nli a7, 93\necall\n"),
        ("riscv32", "li a0, 5\naddi a0, a0, 7\nli a7, 93\necall\n"),
        ("arm", "mov r0, #5\nadd r0, r0, #7\nmov r7, #1\nsvc #0\n"),
        ("arm64", "mov x0, #5\nadd x0, x0, #7\nmov x8, #93\nsvc #0\n"),
        ("mips", "li $a0, 5\naddiu $a0, $a0, 7\nli $v0, 4001\nsyscall\n"),
        ("mipsel", "li $a0, 5\naddiu $a0, $a0, 7\nli $v0, 4001\nsyscall\n"),
        ("mips64", "li $a0, 5\ndaddiu $a0, $a0, 7\nli $v0, 5058\nsyscall\n"),
        ("ppc", "li 3, 5\naddi 3, 3, 7\nli 0, 1\nsc\n"),
        ("ppc64le", "li 3, 5\naddi 3, 3, 7\nli 0, 1\nsc\n"),
        ("loongarch64", "li.w $a0, 5\naddi.w $a0, $a0, 7\nli.w $a7, 93\nsyscall 0\n"),
        ("s390x", "lghi %r2, 5\naghi %r2, 7\nlghi %r1, 1\nsvc 0\n"),
        ("sparc64", "mov 5, %o0\nadd %o0, 7, %o0\nmov 1, %g1\nta 0x6d\n"),
    ];

    /// Programın tam metni.
    pub fn program(body: &str) -> String {
        format!(".globl _start\n.text\n_start:\n{body}")
    }

    /// Yazım ve işlemci dosyanın içinden tanınır.
    #[test]
    fn detects() {
        for (id, body) in PROGRAMS {
            let v: Vec<&str> = detect("s", &program(body)).iter().map(|a| a.id.as_str()).collect();
            assert!(v.contains(id), "{id}: {v:?}");
            let family = |s: &str| s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
            assert!(v.iter().all(|x| x[..2] == id[..2] || family(x) == family(id)), "{id}: {v:?}");
        }
        let first = |e: &str, t: &str| detect(e, t)[0].id.as_str();
        assert_eq!(first("asm", "bits 32\nmov eax, 1\n"), "x86-32");
        assert_eq!(first("asm", "global _start\n_start:\n mov rax, 60\n syscall\n"), "x86-64");
        assert_eq!(first("s", ".cpu cortex-m3\n.thumb\nldr r1, =5\nadds r4, #7\n"), "cortex-m");
        assert_eq!(first("s", "#include <avr/io.h>\nldi r16, 5\nout PORTB, r16\n"), "avr");
        // RARS dosyaları `.asm` uzantılıdır ama GNU yazımındadır.
        assert_eq!(first("asm", ".data\nx: .word 1\n.text\nli a7, 10\necall\n"), "riscv64");
        for (e, t, d) in [
            ("asm", "format ELF64 executable 3\nentry a\n", Dialect::Fasm),
            ("asm", "section .text\nglobal _start\n", Dialect::Nasm),
            ("asm", ".text\n.globl main\n", Dialect::Gnu),
            ("s", "", Dialect::Gnu),
        ] {
            assert_eq!(dialect(e, t), d, "{t}");
        }
    }

    /// ARM'da (Termux) x86 nesnesi lld ile bağlanır; oranın kendi `cc`'si kullanılmaz.
    #[cfg(target_os = "linux")]
    #[test]
    fn links_x86_on_arm() {
        let env = Env::default();
        let link =
            |id: &str, native, main| by_id(id).unwrap().link_on(native, "a.o", "a", main, &env);
        assert_eq!(link("x86-64", false, false), "ld.lld -m elf_x86_64 a.o -o a");
        assert_eq!(link("x86-32", false, false), "ld.lld -m elf_i386 a.o -o a");
        assert_eq!(link("x86-64", false, true), "ld.lld -m elf_x86_64 -e main a.o -o a");
        assert_eq!(link("x86-64", true, true), "gcc -no-pie a.o -o a");
    }

    /// Özet etiketleri, makroları ve sabitleri listeler; yerel etiketleri atlar.
    #[test]
    fn outline() {
        let t = "%define BOY 4\nLEN equ $ - msg\n%macro yaz 2\n%endmacro\n_start:\n.L1:\n.ic:\n1:\nkare: mov eax, 1\n";
        let v: Vec<String> = symbols(t).into_iter().map(|s| format!("{}{}", s.0, s.2)).collect();
        assert_eq!(v, ["BOY0", "LEN1", "yaz2", "_start4", "kare8"]);
    }

    /// Bu bilgisayarda aracı bulunan her işlemcide program derlenir, çalışır ve doğru sonuçla çıkar.
    #[cfg(target_os = "linux")]
    #[test]
    fn builds_and_runs() {
        let env = Env::system();
        let t = tempfile::tempdir().unwrap();
        let mut done = Vec::new();
        let mut run = |id: &str, name: &str, text: &str| {
            let a = by_id(id).unwrap();
            let file = t.path().join(name);
            std::fs::write(&file, text).unwrap();
            let r = a.recipe(&document::ext_of(&file), text, &env);
            let cmd = format!("{} && {}", r.build, r.run);
            let Some(tool) = env.which(&r.tool) else { return eprintln!("{id}: {} yok", r.tool) };
            if let Some(m) = missing(&cmd, &env) {
                return eprintln!("{id}: {m}");
            }
            assert_eq!(of_command(&cmd).map(|a| a.id.as_str()), Some(id));
            let cmd =
                crate::run::expand(&cmd, Some(&tool), &r.tool, Some(&file), t.path()).unwrap();
            let o = std::process::Command::new("sh").args(["-c", &cmd]).output().unwrap();
            assert_eq!(
                o.status.code(),
                Some(12),
                "{id}: {cmd}\n{}",
                String::from_utf8_lossy(&o.stderr)
            );
            let made = of_program(&output(id)).map(|a| a.id.as_str());
            assert_eq!(made, Some(id));
            done.push(id.to_string());
        };
        for (id, body) in PROGRAMS {
            run(id, "iki söz.s", &program(body));
        }
        let nasm =
            "global _start\nsection .text\n_start:\n mov ebx, 12\n mov edi, 12\n mov eax, 60\n";
        run("x86-64", "n.asm", &format!("{nasm} syscall\n"));
        run("x86-32", "m.asm", &format!("bits 32\n{nasm} mov eax, 1\n int 0x80\n"));
        let c = "global main\nextern exit\nsection .text\nmain:\n sub rsp, 8\n mov edi, 12\n call exit\n";
        run("x86-64", "c.asm", c);
        let fasm = "format ELF64 executable 3\nentry a\nsegment readable executable\na:\n mov edi, 12\n mov eax, 60\n syscall\n";
        run("x86-64", "f.asm", fasm);
        eprintln!("çalışanlar: {done:?}");
    }
}
