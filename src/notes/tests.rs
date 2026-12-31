use super::*;

/// Gömülü bütün notlar, iki dilde.
fn both() -> impl Iterator<Item = Note> {
    [false, true].into_iter().flat_map(|en| OWN.iter().map(move |(id, t)| parse(id, t, en)))
}

/// Notlar kısa kalır: satır, sütun ve sayfa sınırı aşılmaz, çevirisi eksik satır yoktur.
#[test]
fn notes_stay_short() {
    use unicode_width::UnicodeWidthStr;
    let mut bad = Vec::new();
    for n in both() {
        if n.pages.is_empty() || n.pages.len() > MAX_PAGES || n.source.is_empty() {
            bad.push(format!("{}: {} sayfa, kaynak {:?}", n.id, n.pages.len(), n.source));
        }
        for p in &n.pages {
            if p.rows.len() > MAX_ROWS {
                bad.push(format!("{} · {}: {} satır", n.id, p.title, p.rows.len()));
            }
            for (r, w) in p.rows.iter().zip(widths(&p.rows)) {
                let tag =
                    r.span().map(|s| s.label().width()).filter(|n| *n > 0).map_or(0, |n| n + 1);
                let body = match r {
                    Row::Cells(c, _) => {
                        let last = c.iter().rposition(|x| !x.is_empty()).unwrap_or(0);
                        let at = |i: usize| c[i].replace('`', "").width();
                        (0..last).map(|i| at(i).max(w[i]) + 2).sum::<usize>() + at(last)
                    }
                    _ => r.text().width(),
                };
                if body + tag > MAX_WIDTH {
                    bad.push(format!("{} · {}: {} sütun: {}", n.id, p.title, body + tag, r.text()));
                }
                if r.text().contains('‖') {
                    bad.push(format!("{}: çeviri ayrılmamış: {}", n.id, r.text()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Dosya biçimi: başlık bilgisi, tablo, iki dil, kaçışlı çizgi, sürüm etiketi.
#[test]
fn reads_format() {
    let t = "---\ntitle: Örnek‖Sample\nfor: [py, x]  # diller\nlibrary: numpy\nversions: python\n---\n# Bir‖One\n| ad‖name | iş |\n|---|---|\n| `a \\| b` | veya‖or @3.10 |\n| `@override` | |\n\ndüz `kod`‖plain `code` @<3.12\n## Ara\n```\n# yorum\n```\n";
    let n = parse("o", t, false);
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
    let e = parse("o", t, true);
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
    let v = |l: &str| project_version(l, &t.path().join("a.x")).unwrap_or_default();
    let all = ["rust", "go", "godot", "c++", "c", "c#"].map(v);
    assert_eq!(all, ["1.75", "1.22.1", "4.3", "C++20", "C11", "12"]);
}

/// Dile ve içe aktarılan kütüphaneye göre seçilir; imleçteki sözcüğün satırı bulunur.
#[test]
fn chooses() {
    let all = || all(None, false);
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
    let n = parse("x86-64", OWN[0].1, false);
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
        all(root, false).into_iter().find(|n| n.id == "git").map(|n| n.title).unwrap()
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
    let copy = text("x86-64", true).unwrap();
    assert!(!copy.contains('‖'));
    assert_eq!(parse("x86-64", &copy, false).pages, parse("x86-64", OWN[0].1, true).pages);
}

/// Sayfadaki kodlar: sayfanın adı ve ters tırnaklı ilk parça.
#[cfg(target_os = "linux")]
fn snippets(id: &str) -> Vec<(String, String)> {
    let n = parse(id, OWN.iter().find(|n| n.0 == id).unwrap().1, true);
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
        let v: Vec<String> =
            snippets(id).into_iter().filter(|s| s.0 != "TypeScript").map(|s| s.1).collect();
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
    let Some(bash) = env.which("bash") else { return };
    for (_, c) in snippets("bash") {
        let c = c.replace("<<'S'", "<<'S'\nx\nS");
        let c = if c.starts_with("${ ") { continue } else { c };
        let o = Command::new(&bash).args(["-n", "-c", &c]).output().unwrap();
        assert!(o.status.success(), "{c}: {}", String::from_utf8_lossy(&o.stderr));
    }
}
