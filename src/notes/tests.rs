use super::*;

/// Gömülü bütün notlar, bütün dillerde.
fn every() -> impl Iterator<Item = (usize, Note)> {
    let langs = 0..crate::lang::ALL.len();
    langs.flat_map(|l| OWN.iter().map(move |(id, t)| (l, parse(id, t, l))))
}

/// Türkçe ve İngilizce dışındaki dillerde satırın sütun sınırı: sözcükler uzundur, pencere genişler.
const WIDE: usize = 92;

/// Notlar kısa kalır: satır, sütun ve sayfa sınırı aşılmaz, çevirisi eksik satır yoktur.
#[test]
fn notes_stay_short() {
    let mut bad = Vec::new();
    for (l, n) in every() {
        let lang = crate::lang::ALL[l].0;
        if n.pages.is_empty() || n.pages.len() > MAX_PAGES || n.source.is_empty() {
            bad.push(format!("{}: {} sayfa, kaynak {:?}", n.id, n.pages.len(), n.source));
        }
        for p in &n.pages {
            if p.rows.len() > MAX_ROWS {
                bad.push(format!("{} · {}: {} satır", n.id, p.title, p.rows.len()));
            }
            let limit = if l < 2 { MAX_WIDTH } else { WIDE };
            if row_width(&p.rows) > limit {
                bad.push(format!("{lang} {} · {}: {} sütun", n.id, p.title, row_width(&p.rows)));
            }
            if let Some(r) = p.rows.iter().find(|r| r.text().contains('‖')) {
                bad.push(format!("{}: çeviri ayrılmamış: {}", n.id, r.text()));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Çeviri tablosu tamdır: her metin her dilde vardır, kod parçaları değişmez, kullanılmayan yoktur.
#[test]
fn translations_complete() {
    let mut texts: Vec<String> = Vec::new();
    for (_, t) in OWN {
        let mut code = false;
        for l in t.lines() {
            code ^= l.trim_start().starts_with("```");
            if code || !l.contains('‖') {
                continue;
            }
            let table = l.trim_start().starts_with('|');
            let line = l.split_once(": ").filter(|x| ["title", "source"].contains(&x.0));
            let parts = if table { cells(l) } else { vec![line.map_or(l, |x| x.1).to_string()] };
            for c in parts.iter().filter_map(|c| c.split_once('‖')) {
                texts.push(Span::take(c.1).0.trim().to_string());
            }
        }
    }
    let spans = |s: &str| {
        let mut v: Vec<String> = s.split('`').skip(1).step_by(2).map(str::to_string).collect();
        v.sort();
        v
    };
    // Yalnızca kod olan karşılık çevrilmez.
    let only_code = |s: &str| s.starts_with('`') && s.ends_with('`') && s.matches('`').count() == 2;
    let mut bad = Vec::new();
    for t in texts.iter().filter(|t| !only_code(t)) {
        let row = TABLE.lines().find(|l| l.split('\t').next() == Some(t));
        let cols: Vec<&str> = row.map(|r| r.split('\t').skip(1).collect()).unwrap_or_default();
        if cols.len() != crate::lang::ALL.len() - 2 || cols.iter().any(|c| c.trim().is_empty()) {
            bad.push(format!("çevrilmemiş: {t}"));
        } else if let Some(c) = cols.iter().find(|c| spans(c) != spans(t)) {
            bad.push(format!("kod değişmiş: {t} → {c}"));
        }
    }
    let keys = TABLE.lines().filter(|l| !l.is_empty() && !l.starts_with("//"));
    let old = keys.map(|l| l.split('\t').next().unwrap()).filter(|k| !texts.iter().any(|t| t == k));
    bad.extend(old.map(|k| format!("kullanılmıyor: {k}")));
    assert!(bad.is_empty(), "{} sorun\n{}", bad.len(), bad[..bad.len().min(40)].join("\n"));
}

/// Dosya biçimi: başlık bilgisi, tablo, iki dil, kaçışlı çizgi, sürüm etiketi.
#[test]
fn reads_format() {
    let t = "---\ntitle: Örnek‖Sample\nfor: [py, x]  # diller\nlibrary: numpy\nversions: python\n---\n# Bir‖One\n| ad‖name | iş |\n|---|---|\n| `a \\| b` | veya‖or @3.10 |\n| `@override` | |\n\ndüz `kod`‖plain `code` @<3.12\n## Ara\n```\n# yorum\n```\n";
    let n = parse("o", t, 0);
    assert_eq!((n.title.as_str(), n.langs.len(), n.libraries.len()), ("Örnek", 2, 1));
    let r = &n.pages[0].rows;
    assert_eq!(r[0], Row::Names(vec!["ad".into(), "iş".into()]));
    assert_eq!((r[1].text(), r[1].code()), ("a | b  veya".into(), "a | b".into()));
    assert_eq!(r[1].span().unwrap().label(), "3.10+");
    assert_eq!(r[2].span().unwrap().label(), "");
    assert_eq!(
        (r[3].text(), r[3].code(), r[3].span().unwrap().label()),
        ("düz kod".into(), "kod".into(), "<3.12".into())
    );
    assert_eq!(r[4], Row::Head("Ara".into()));
    assert_eq!(r[5].code(), "# yorum");
    let e = parse("o", t, 1);
    assert_eq!((e.title.as_str(), e.pages[0].title.as_str()), ("Sample", "One"));
    assert_eq!(e.pages[0].rows[1].text(), "a | b  or");
}

/// Sürümler sayı olarak karşılaştırılır; C standartlarının yılları doğru sıralanır.
#[test]
fn versions() {
    let fits = |tag: &str, v: &str| Span::take(&format!("x @{tag}")).1.fits(Some(v));
    assert!(fits("3.10", "3.14.1") && !fits("3.10", "3.9.2") && fits("3", "3.0"));
    assert!(!fits("<3.12", "3.12") && fits("<3.12", "3.11.9"));
    assert!(
        fits("C++17", "C++20")
            && !fits("C++20", "C++17")
            && fits("C99", "C11")
            && !fits("C23", "C99")
    );
    assert!(Span::take("x @3.10").1.fits(None));
    let t = tempfile::tempdir().unwrap();
    let write = |n: &str, s: &str| std::fs::write(t.path().join(n), s).unwrap();
    write("Cargo.toml", "[package]\nrust-version = \"1.75\"\n");
    write("go.mod", "module a\n\ngo 1.22.1\n");
    write("project.godot", "config/features=PackedStringArray(\"4.3\", \"Mobile\")\n");
    write("CMakeLists.txt", "set(CMAKE_CXX_STANDARD 20)\nset(CMAKE_C_STANDARD 11)\n");
    write("A.csproj", "<Project><TargetFrameworks>net8.0;net48</TargetFrameworks></Project>");
    write("composer.json", "{\"require\": {\"php\": \"^8.2\"}}");
    write("Gemfile", "source 'x'\nruby '~> 3.3.0'\n");
    write("build.zig.zon", ".{ .minimum_zig_version = \"0.16.0\" }");
    let v = |l: &str| project_version(l, &t.path().join("a.x")).unwrap_or_default();
    let all = ["rust", "go", "godot", "c++", "c", "c#", "php", "ruby", "zig"].map(v);
    assert_eq!(all, ["1.75", "1.22.1", "4.3", "C++20", "C11", "12", "8.2", "3.3", "0.16"]);
    write(".ruby-version", "ruby-3.4.1\n");
    assert_eq!(v("ruby"), "3.4");
}

/// Dile ve içe aktarılan kütüphaneye göre seçilir; imleçteki sözcüğün satırı bulunur.
#[test]
fn chooses() {
    let all = || all(None, 0);
    let ids = |keys: &[&str], text: &str| {
        let keys: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
        matching(all(), &keys, text).into_iter().map(|n| n.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(&["x86-64"], ""), ["x86-64"]);
    assert_eq!(ids(&["py"], "import os\n"), ["python"]);
    assert_eq!(ids(&["py"], "import numpy as np\n"), ["python", "numpy"]);
    assert_eq!(ids(&["py"], "x = 'numpy'\n"), ["python"]);
    assert_eq!(ids(&["c"], "#include <stdio.h>\n"), ["c", "libc"]);
    assert!(ids(&["txt"], "").is_empty());
    let n = parse("x86-64", OWN[0].1, 0);
    let pages: Vec<(String, Page)> = n.pages.into_iter().map(|p| (String::new(), p)).collect();
    let at = |w: &str| locate(&pages, w).map(|(p, r)| pages[p].1.rows[r].text());
    assert!(at("rdi").unwrap().starts_with("rdi"));
    assert!(at("EDI").unwrap().starts_with("rdi"));
    assert!(at("jle").unwrap().starts_with('≤'));
    assert!(at("r13").unwrap().starts_with("r12–r15") && at("xmm5").unwrap().starts_with("xmm0–7"));
    assert_eq!((at("yok_boyle"), at("section")), (None, None));
}

/// Kullanıcının notu aynı adlı gömülü notun, projeninki ikisinin yerine geçer.
#[test]
fn own_notes_win() {
    let t = tempfile::tempdir().unwrap();
    let title = |root: Option<&Path>| {
        all(root, 0).into_iter().find(|n| n.id == "git").map(|n| n.title).unwrap()
    };
    let old = title(None);
    std::fs::create_dir_all(dir()).unwrap();
    std::fs::write(dir().join("git.md"), "---\ntitle: Benim\n---\n# A\nx\n").unwrap();
    assert_eq!((old == "Benim", title(None).as_str()), (false, "Benim"));
    let own = t.path().join(".yont/notes");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("git.md"), "Ekibin kuralı\n").unwrap();
    assert_eq!(title(Some(t.path())), "git");
    // Düzenlenen kopya tek dillidir ve aynı notu verir.
    let copy = text("x86-64", 1).unwrap();
    assert!(!copy.contains('‖'));
    assert_eq!(parse("x86-64", &copy, 0).pages, parse("x86-64", OWN[0].1, 1).pages);
}

/// Sayfadaki kodlar: sayfanın adı ve ters tırnaklı ilk parça.
#[cfg(target_os = "linux")]
fn snippets(id: &str) -> Vec<(String, String)> {
    let n = parse(id, OWN.iter().find(|n| n.0 == id).unwrap().1, 1);
    let mut out = Vec::new();
    for p in n.pages {
        for r in &p.rows {
            let first = match r {
                Row::Cells(c, _) => c[0].clone(),
                Row::Text(t, _) => t.clone(),
                _ => continue,
            };
            // Yalnızca kendisi kod olan hücre; açıklamanın içindeki adlar değil.
            if let Some(c) = first
                .strip_prefix('`')
                .and_then(|c| c.strip_suffix('`'))
                .filter(|c| !c.contains('`'))
            {
                out.push((p.title.clone(), c.trim().to_string()));
            }
        }
    }
    out
}

/// Assembly notlarındaki her komut, işlemcisinin çeviricisinden geçer.
#[cfg(target_os = "linux")]
#[test]
fn assembly_notes_assemble() {
    use std::process::Command;
    let env = crate::run::Env::system();
    let t = tempfile::tempdir().unwrap();
    let (src, obj) = (t.path().join("a.s"), t.path().join("a.o"));
    let mut bad = Vec::new();
    let mut run = |id: &str, code: &str, text: String, tool: &str, args: &[&str]| {
        std::fs::write(&src, text).unwrap();
        let o = Command::new(tool).args(args).arg("-o").arg(&obj).arg(&src).output().unwrap();
        if !o.status.success() {
            let e = String::from_utf8_lossy(&o.stderr);
            bad.push(format!("{id}: {code}: {}", e.lines().next().unwrap_or("")));
        }
    };
    if env.which("clang").is_some() {
        for (id, target) in [
            ("riscv", &["--target=riscv64", "-march=rv64gc"][..]),
            ("arm", &["--target=armv7a-linux-gnueabihf", "-mcpu=cortex-a9"]),
            ("arm64", &["--target=aarch64-linux-gnu"]),
            ("avr", &["--target=avr", "-mmcu=atmega328p"]),
            ("mips", &["--target=mips-linux-gnu"]),
        ] {
            for (_, code) in snippets(id) {
                let board = code.starts_with("cps") || code == "wfi";
                let m = ["--target=thumbv7m-none-eabi", "-mcpu=cortex-m3"];
                let args = [if board { &m[..] } else { target }, &["-c"]].concat();
                let end = if id.starts_with("arm") { "\n.ltorg\n" } else { "\n" };
                run(id, &code, format!("{code}{end}"), "clang", &args);
            }
        }
    }
    if env.which("nasm").is_some() {
        for (id, bits) in [("x86-64", "64"), ("x86-32", "32")] {
            for (page, code) in snippets(id) {
                if !page.contains("NASM") {
                    continue;
                }
                let before = match code.split(':').next() {
                    Some("len") => "msg: db 1\n",
                    Some("buf") => "section .bss\n",
                    _ => "",
                };
                let f = format!("-felf{bits}");
                run(id, &code, format!("bits {bits}\n{before}{code}\n"), "nasm", &[&f]);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Python, JavaScript ve Bash notlarındaki kodlar kendi yorumlayıcılarının yazım denetiminden geçer.
#[cfg(target_os = "linux")]
#[test]
fn script_notes_parse() {
    use std::process::Command;
    let env = crate::run::Env::system();
    let list = |id: &str| {
        // Satırlara yayılan örnek tek parça denenir.
        let (block, mut v): (Vec<_>, Vec<_>) = snippets(id)
            .into_iter()
            .filter(|s| s.0 != "TypeScript")
            .partition(|s| s.0 == "Pattern matching" && id == "ruby");
        let block: Vec<String> = block.into_iter().map(|s| s.1).collect();
        v.push((String::new(), block.join("\n")));
        let v: Vec<String> = v.into_iter().map(|s| s.1).filter(|s| !s.is_empty()).collect();
        serde_json::to_string(&v).unwrap()
    };
    let check = |tool: &str, args: &[&str], id: &str| {
        let Some(p) = env.which(tool) else { return };
        let o = Command::new(p).args(args).arg(list(id)).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
        assert!(
            o.status.success() && out.is_empty(),
            "{id}: {out}{}",
            String::from_utf8_lossy(&o.stderr)
        );
    };
    // Yarım kod (`match x:`) gövdesi tamamlanarak denenir. 3.14'ün yazımları eskisinde ayrıştırılamaz.
    let py = "import ast, json, sys\nif sys.version_info < (3, 14): sys.exit()\nfor c in json.loads(sys.argv[1]):\n    for w in (c, c + ' pass', c + '\\n    case 1: pass', 'try: pass\\n' + c + ' pass', c + '\\nclass A: pass'):\n        try:\n            ast.parse(w); break\n        except SyntaxError: pass\n    else: print(c)\n";
    check("python3", &["-c", py], "python");
    check("python3", &["-c", py], "numpy");
    let js = "for (const c of JSON.parse(process.argv[1])) { if (c === '===') continue; try { new Function(`return async function(a, b, v, s, f, x, e) { ${c} }`) } catch { console.log(c) } }";
    check("node", &["-e", js], "javascript");
    // Çalıştırılmaz: yazım denetimi kodun önüne konan çıkışla yapılır.
    let php = "foreach (json_decode($argv[1]) as $c) { if (str_starts_with($c, '__') || str_starts_with($c, 'declare')) continue; $ok = false; foreach ([$c, \"$c;\", \"class Z { $c }\"] as $w) { try { token_get_all('<?php '.$w, TOKEN_PARSE); $ok = true; break; } catch (ParseError) {} } if (!$ok) echo $c, PHP_EOL; }";
    check("php", &["-r", php], "php");
    let rb = "require 'json'; JSON.parse(ARGV[0]).each { |c| begin; RubyVM::InstructionSequence.compile(\"def zz\\n#{c.gsub(/^(class|def self|private|attr|include|P =)/) { \"end\\n#{$1}\" }}\\n#{'end' unless c =~ /^(class|def self|private|attr|include|P =)/}\"); rescue SyntaxError; puts c; end }";
    check("ruby", &["-e", rb], "ruby");
    let Some(bash) = env.which("bash") else { return };
    for (_, c) in snippets("bash") {
        let c = c.replace("<<'S'", "<<'S'\nx\nS");
        let c = if c.starts_with("${ ") { continue } else { c };
        let o = Command::new(&bash).args(["-n", "-c", &c]).output().unwrap();
        assert!(o.status.success(), "{c}: {}", String::from_utf8_lossy(&o.stderr));
    }
}

/// Zig notundaki kodlar derleyicinin yazım denetiminden geçer; eski sürümün satırları atlanır.
#[cfg(target_os = "linux")]
#[test]
fn zig_notes_parse() {
    use std::process::{Command, Stdio};
    let Some(zig) = crate::run::Env::system().which("zig") else { return };
    let dir = tempfile::tempdir().unwrap();
    let ok = |code: &str| {
        let p = dir.path().join("a.zig");
        std::fs::write(&p, code).unwrap();
        let mut c = Command::new(&zig);
        c.args(["fmt", "--stdin"]).stdin(std::fs::File::open(&p).unwrap());
        c.stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success()
    };
    for (_, c) in snippets("zig").into_iter().filter(|c| !c.1.starts_with('{')) {
        let inside = format!("fn z() void {{\n{c}\n}}\n");
        let value = format!("fn z() void {{\n_ = {c};\n}}\n");
        assert!(ok(&c) || ok(&inside) || ok(&value), "{c}");
    }
}

/// Java ve mod notlarındaki kodlar derleyicinin çözümleyicisinden geçer. Eski kurulumlarda yeni
/// yazımlar çözülemeyeceği için en az Java 25 ister.
#[cfg(target_os = "linux")]
#[test]
fn java_notes_parse() {
    let Some(jdk) = crate::java::jdks().iter().find(|j| j.version >= 25) else { return };
    let dir = tempfile::tempdir().unwrap();
    let tool = r#"
import java.net.URI;
import java.util.*;
import javax.tools.*;
import com.sun.source.util.JavacTask;
public class Bak {
    static boolean ok(String code) throws Exception {
        var c = ToolProvider.getSystemJavaCompiler();
        var d = new DiagnosticCollector<JavaFileObject>();
        var f = new SimpleJavaFileObject(URI.create("string:///A.java"), JavaFileObject.Kind.SOURCE) {
            public CharSequence getCharContent(boolean b) { return code; }
        };
        ((JavacTask) c.getTask(null, null, d, List.of(), null, List.of(f))).parse();
        return d.getDiagnostics().stream().noneMatch(x -> x.getKind() == Diagnostic.Kind.ERROR);
    }
    public static void main(String[] a) throws Exception {
        for (String s : a) {
            String[] all = {
                s, s + "\nclass Z {}", "class Z { " + s + " }", "class Z { void z() { " + s + " } }",
                "class Z { Object z = " + s + "; }", "class Z { void z() { try { } " + s + " } }",
                "class Z { " + s + " void z() {} }", "class Z { @In(" + s + ") void z() {} }",
                "class Z { @In(at = " + s + ") void z() {} }", "class Z { void z(" + s + ") {} }",
                "class Z { void " + s + " {} }",
            };
            boolean good = false;
            for (String x : all) good |= ok(x);
            if (!good) System.out.println(s);
        }
    }
}
"#;
    let file = dir.path().join("Bak.java");
    std::fs::write(&file, tool).unwrap();
    let mut list = Vec::new();
    for id in ["java", "minecraft", "fabric", "neoforge", "mixin"] {
        for (page, c) in snippets(id) {
            // Dosya yolları, komutlar ve ayar satırları Java değildir.
            let other = ["Resource files", "Try it in game", "The list and errors", "Access"];
            let skip = other.iter().any(|o| page.starts_with(o)) || c.starts_with(['/', '-']);
            if !skip && !c.starts_with("\"") && !c.starts_with("var s = \"\"\"") {
                list.push(c);
            }
        }
    }
    // Satırlara yayılan örnek, ayraçları kapanana kadar tek parçadır.
    let open = |s: &str| s.matches('{').count() > s.matches('}').count();
    let list = list.into_iter().fold(Vec::<String>::new(), |mut v, c| {
        let more = |l: &&mut String| {
            open(l) || (l.starts_with('@') && !l.contains([';', '{']) && l.contains("Mixin("))
        };
        match v.last_mut().filter(more) {
            Some(l) => *l += &format!("\n{c}"),
            None => v.push(c),
        }
        v
    });
    assert!(list.len() > 120, "{}", list.len());
    let o = std::process::Command::new(jdk.java()).arg(&file).args(&list).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && out.is_empty(), "{out}{}", String::from_utf8_lossy(&o.stderr));
}
