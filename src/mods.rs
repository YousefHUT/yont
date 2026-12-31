//! Minecraft modu projeleri: yükleyicinin çalıştırma görevleri, mixin listesi ve sınıf adları.

use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Bir çalıştırma görevi.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Gradle'a verilen ad: `runClient`, `:fabric:runServer`.
    pub name: String,
    /// Ayardaki adı: `client`, `server`, `data`.
    pub run: String,
    /// Alt projenin adı; kök projede boştur.
    pub part: String,
}

/// Yorumları çıkarır; adresteki `//` yorum sayılmaz.
fn bare(text: &str) -> String {
    /// Blok yorumu.
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
    /// Satır yorumu.
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)(^|[^:])//.*$").unwrap());
    LINE.replace_all(&BLOCK.replace_all(text, ""), "$1").into_owned()
}

/// Derleme dosyası bir mod yükleyicisi kuruyor. Yalnızca adını anan (`apply false`) sayılmaz.
pub fn loader(text: &str) -> bool {
    /// Yükleyici kuran satır.
    static RULE: LazyLock<Regex> = LazyLock::new(|| {
        // Eklenti satırı ya da Architectury'nin yükleyici seçimi; bağımlılık satırları sayılmaz.
        let id = r#"(?:\bid\b|\bplugin\b)\s*[(:=]?\s*["'](?:fabric-loom|net\.fabricmc\.fabric-loom|quilt-loom|org\.quiltmc\.loom|dev\.architectury\.loom|net\.minecraftforge\.gradle|net\.neoforged\.(?:moddev|gradle))"#;
        let alias = r"\balias\s*\(\s*libs\.plugins\.[\w.]*(?:loom|moddev|neogradle|forgegradle)";
        let pick = r"architectury\s*\.\s*(?:fabric|forge|neoForge)\s*\(|^\s*(?:fabric|forge|neoForge)\s*\(\s*\)\s*$";
        Regex::new(&format!("{id}|{alias}|{pick}")).unwrap()
    });
    bare(text).lines().any(|l| RULE.is_match(l) && !l.contains("apply false"))
}

/// Derleme dosyası Fabric'in Gradle eklentisini kullanıyor.
pub fn loom(text: &str) -> bool {
    text.contains("loom")
}

/// `runs { … }` içindeki adlar. Hiç yazılmamışsa her yükleyicide bulunan ikisi.
fn runs(text: &str) -> Vec<String> {
    /// Çalıştırma adını açan satır.
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"^\s*(?:(?:create|register|getByName|named|maybeCreate)\s*\(\s*["'](\w+)["'].*\{|(\w+)\s*\{)"#,
        )
        .unwrap()
    });
    /// `runs` bölümünün başı.
    static START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bruns\s*\{").unwrap());
    let text = bare(text);
    let mut out: Vec<String> = Vec::new();
    for m in START.find_iter(&text) {
        let mut depth = 1;
        for l in text[m.end()..].lines() {
            if depth == 1
                && let Some(c) = NAME.captures(l)
            {
                let n = c.get(1).or(c.get(2)).map_or("", |m| m.as_str()).to_string();
                if !matches!(n.as_str(), "configureEach" | "all" | "each") && !out.contains(&n) {
                    out.push(n);
                }
            }
            for c in l.chars() {
                depth += i32::from(c == '{') - i32::from(c == '}');
            }
            if depth <= 0 {
                break;
            }
        }
    }
    // Loom'da ikisi yazılmasa da vardır; ötekilerde yalnızca liste boşsa eklenir.
    for n in ["server", "client"] {
        if (out.is_empty() || loom(&text) || n == "client") && !out.iter().any(|o| o == n) {
            out.insert(0, n.into());
        }
    }
    let rank = |n: &String| ["client", "server"].iter().position(|x| x == n).unwrap_or(2);
    out.sort_by_key(rank);
    out
}

/// Projenin alt projeleri: derleme dosyası olan klasörler.
fn parts(dir: &Path) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .take(200)
        .filter_map(|e| Some((e.file_name().into_string().ok()?, build_text(&e.path())?)))
        .collect();
    all.sort();
    all
}

/// Klasörün derleme dosyası.
fn build_text(dir: &Path) -> Option<String> {
    ["build.gradle", "build.gradle.kts"]
        .iter()
        .find_map(|n| std::fs::read_to_string(dir.join(n)).ok())
}

/// Mod projesinin çalıştırma görevleri; mod değilse boş. Çok yükleyicili projede her yükleyici ayrı
/// yazılır: adsız `runClient` hepsini birden başlatırdı.
pub fn tasks(dir: &Path) -> Vec<Task> {
    let mut list = Vec::new();
    let root = build_text(dir).unwrap_or_default();
    if loader(&root) && !root.contains("subprojects") {
        list.push((String::new(), root));
    }
    if list.is_empty() {
        list.extend(parts(dir).into_iter().filter(|p| loader(&p.1)));
    }
    let mut out: Vec<Task> = Vec::new();
    for (part, text) in &list {
        for run in runs(text) {
            let mut c = run.chars();
            let big: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
            let name =
                if part.is_empty() { format!("run{big}") } else { format!(":{part}:run{big}") };
            out.push(Task { name, run, part: part.clone() });
        }
    }
    // Önce bütün istemciler, sonra sunucular; ötekiler yazıldıkları sırada.
    let rank = |t: &Task| ["client", "server"].iter().position(|x| *x == t.run).unwrap_or(2);
    out.sort_by_key(rank);
    out
}

/// Projenin Minecraft sürümü; `gradle.properties` ya da sürüm kataloğundan.
pub fn version(file: &Path) -> Option<String> {
    /// Sürümün yazıldığı satır.
    static RULE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^\s*(?:minecraft_version|minecraftVersion|mc_version|minecraft)\s*=\s*["']?(\d+(?:\.\d+)+)"#)
            .unwrap()
    });
    file.ancestors().skip(1).take(12).find_map(|d| {
        ["gradle.properties", "gradle/libs.versions.toml"].iter().find_map(|n| {
            let t = std::fs::read_to_string(d.join(n)).ok()?;
            RULE.captures(&t).map(|c| c[1].to_string())
        })
    })
}

/// Dosyanın mod projesinin yükleyicileri: `fabric`, `neoforge`, `forge`. Not seçmek içindir.
pub fn loaders(file: &Path) -> Vec<String> {
    let kinds =
        ["java", "kt", "json", "toml", "gradle", "kts", "properties", "accesswidener", "cfg"];
    let ext = file.extension().unwrap_or_default().to_string_lossy();
    if !kinds.contains(&&*ext) {
        return Vec::new();
    }
    let near = |d: &Path| build_text(d).filter(|t| loader(t));
    let Some(t) = file.ancestors().skip(1).take(14).find_map(near).map(|t| bare(&t)) else {
        return Vec::new();
    };
    let has = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let neo = has(&[
        "net.neoforged.moddev",
        "net.neoforged.gradle",
        "architectury.neoForge",
        "neoForge {",
    ]);
    let forge = has(&["net.minecraftforge.gradle", "architectury.forge", "legacyforge"]);
    let fabric = has(&["fabric-loom", "architectury.fabric"]) || (loom(&t) && !neo && !forge);
    let all =
        [("fabric", fabric), ("neoforge", neo && !t.contains("legacyforge")), ("forge", forge)];
    all.iter().filter(|x| x.1).map(|x| x.0.to_string()).collect()
}

// ---- sınıf adları ----

/// Mod dosyasındaki bir adın gösterdiği yer.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Tam adıyla bir sınıf.
    Class(String),
    /// Aynı kaynak klasöründeki dosya.
    File(PathBuf),
}

/// Dosya, içinde sınıf adları geçen bir mod ayarı.
pub fn is_config(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    name.ends_with(".mixins.json")
        || name.ends_with(".accesswidener")
        || name.ends_with(".classtweaker")
        || matches!(
            &*name,
            "fabric.mod.json" | "quilt.mod.json" | "mods.toml" | "neoforge.mods.toml"
        )
        || (name.ends_with(".cfg") && name.contains("transformer"))
}

/// İmlecin üstündeki sınıf ya da dosya adı.
pub fn target(file: &Path, text: &str, line: &str, col: usize) -> Option<Target> {
    let part = |c: char| c.is_alphanumeric() || "_$./:-".contains(c);
    let all: Vec<char> = line.chars().collect();
    let at = col.min(all.len());
    let start = (0..at).rev().find(|i| !part(all[*i])).map_or(0, |i| i + 1);
    let end = (at..all.len()).find(|i| !part(all[*i])).unwrap_or(all.len());
    let word: String = all[start..end].iter().collect();
    if word.is_empty() {
        return None;
    }
    let name = file.file_name()?.to_string_lossy();
    if [".json", ".accesswidener", ".cfg", ".classtweaker"].iter().any(|e| word.ends_with(e)) {
        // `META-INF` içindeki ayar da kaynak klasörünün kökünü gösterir.
        let near = file.parent()?;
        let p = [Some(near), near.parent()].into_iter().flatten().map(|d| d.join(&word));
        return p.into_iter().find(|p| p.is_file()).map(Target::File);
    }
    // `a.B::alan` ve `a.B::yöntem` biçiminde giriş noktaları.
    let word = word.split("::").next()?.trim_matches(['.', ':', '-']);
    // Tür imzası: `(Lnet/minecraft/item/Item;I)V`.
    let word = match word.strip_prefix('L') {
        Some(w) if w.contains('/') && w.starts_with(char::is_lowercase) => w,
        _ => word,
    };
    let word = word.trim_start_matches(|c: char| "()VZBCSIJFD[".contains(c) && word.contains('/'));
    let word = word.strip_prefix('L').filter(|w| w.contains('/')).unwrap_or(word);
    let class = word.replace('/', ".");
    if name.ends_with(".mixins.json") {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        let package = v["package"].as_str()?;
        let listed = ["mixins", "client", "server"]
            .iter()
            .filter_map(|k| v[*k].as_array())
            .flatten()
            .any(|x| x.as_str() == Some(&class));
        if listed {
            return Some(Target::Class(format!("{package}.{class}")));
        }
    }
    // Paketli bir sınıf adı: son parçası büyük harfle başlar.
    let last = class.rsplit('.').next()?;
    (class.contains('.') && last.starts_with(char::is_uppercase)).then_some(Target::Class(class))
}

/// Kaynak klasörleri: proje ve alt projelerindeki `src/*/java`, `src/*/kotlin`.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let list = |d: &Path| {
        std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()
    };
    let mut roots = vec![dir.to_path_buf()];
    roots.extend(list(dir).into_iter().filter(|d| d.join("src").is_dir()));
    let sets = roots.iter().flat_map(|r| list(&r.join("src")));
    sets.flat_map(|s| ["java", "kotlin"].map(|l| s.join(l))).filter(|p| p.is_dir()).collect()
}

/// Dosyanın bulunduğu Gradle projesinin en üst klasörü.
pub fn root(file: &Path, limit: &Path) -> Option<PathBuf> {
    let up = file.ancestors().skip(1).take_while(|d| d.starts_with(limit));
    let marks = ["settings.gradle", "settings.gradle.kts", "build.gradle", "build.gradle.kts"];
    up.filter(|d| marks.iter().any(|m| d.join(m).is_file())).last().map(Path::to_path_buf)
}

/// Projenin kendi sınıfının dosyası.
pub fn class_file(dir: &Path, class: &str) -> Option<PathBuf> {
    // Mixin dosyalarının adında `$` olabilir; değilse iç sınıf dıştakinin dosyasındadır.
    let whole = class.replace('.', "/");
    let outer = whole.split('$').next()?.to_string();
    let all = sources(dir);
    [whole.clone(), outer].iter().find_map(|n| {
        all.iter().find_map(|s| {
            ["java", "kt"].iter().map(|e| s.join(format!("{n}.{e}"))).find(|p| p.is_file())
        })
    })
}

// ---- mixin denetimi ----

/// Mixin listesindeki uyuşmazlıklar.
#[derive(Debug, Default, PartialEq)]
pub struct Check {
    /// Listede yazan ama bulunmayan sınıflar: oyun açılırken çöker.
    pub missing: Vec<String>,
    /// `@Mixin` yazılmış ama listeye eklenmemiş sınıflar: hiç uygulanmaz.
    pub unlisted: Vec<String>,
}

/// Projedeki mixin ayarlarını kaynaklarla karşılaştırır.
pub fn check(dir: &Path) -> Check {
    let all = sources(dir);
    let mut out = Check::default();
    let mut listed: BTreeSet<PathBuf> = BTreeSet::new();
    let mut packages: BTreeSet<String> = BTreeSet::new();
    let mut plugin = false;
    for s in &all {
        let Some(res) = s.parent().map(|p| p.join("resources")) else { continue };
        for f in std::fs::read_dir(res).into_iter().flatten().flatten().map(|e| e.path()) {
            if !f.to_string_lossy().ends_with(".mixins.json") {
                continue;
            }
            let t = std::fs::read_to_string(&f).unwrap_or_default();
            let v: Value = serde_json::from_str(&t).unwrap_or_default();
            let Some(package) = v["package"].as_str() else { continue };
            packages.insert(package.replace('.', "/"));
            // Eklenti sınıfı listeyi kendisi doldurabilir.
            plugin |= !v["plugin"].is_null();
            for n in ["mixins", "client", "server"] {
                for m in v[n].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    match class_file(dir, &format!("{package}.{m}")) {
                        Some(p) => drop(listed.insert(p)),
                        None if !out.missing.iter().any(|x| x == m) => out.missing.push(m.into()),
                        None => {}
                    }
                }
            }
        }
    }
    if plugin {
        return out;
    }
    let mut dirs: Vec<PathBuf> = all
        .iter()
        .flat_map(|s| packages.iter().map(|p| s.join(p)))
        .filter(|d| d.is_dir())
        .collect();
    while let Some(d) = dirs.pop() {
        for p in std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                dirs.push(p);
            } else if !listed.contains(&p)
                && std::fs::read_to_string(&p).is_ok_and(|t| annotated(&t))
            {
                let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if !out.unlisted.contains(&n) {
                    out.unlisted.push(n);
                }
            }
        }
    }
    out.unlisted.sort();
    out
}

/// Kaynakta yorum olmayan bir `@Mixin(` satırı var.
fn annotated(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("@Mixin(") || l.trim() == "@Mixin")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verilen dosyalarla geçici proje kurar.
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (n, s) in files {
            let p = t.path().join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        t
    }

    /// Görev adları.
    fn names(files: &[(&str, &str)]) -> Vec<String> {
        tasks(project(files).path()).into_iter().map(|t| t.name).collect()
    }

    /// Dört Gradle eklentisinin yazımından görevler çıkar.
    #[test]
    fn run_tasks() {
        let neo = "plugins { id 'net.neoforged.moddev' version '2.0.137' }\nneoForge {\n  runs {\n    // data { }\n    client {\n      client()\n      systemProperty 'a', { b { } }\n    }\n    server {\n      server()\n    }\n    gameTestServer {\n      type = \"gameTestServer\"\n    }\n    clientData { data() }\n    configureEach {\n      logLevel = 1\n    }\n  }\n  mods {\n    x { }\n  }\n}\n";
        let want = ["runClient", "runServer", "runGameTestServer", "runClientData"];
        assert_eq!(names(&[("build.gradle", neo)]), want);
        let loom = "plugins { id 'fabric-loom' version '1.11' }\nloom {\n runs {\n  datagen {\n   inherit server\n  }\n }\n}\n";
        assert_eq!(names(&[("build.gradle", loom)]), ["runClient", "runServer", "runDatagen"]);
        assert_eq!(
            names(&[("build.gradle", "plugins { id 'fabric-loom' }")]),
            ["runClient", "runServer"]
        );
        let forge = "plugins { id 'net.minecraftforge.gradle' }\nminecraft {\n runs {\n  client {\n  }\n  data {\n  }\n }\n}\n";
        assert_eq!(names(&[("build.gradle", forge)]), ["runClient", "runData"]);
        // Kotlin yazımı ve `runs` içindeki öteki bloklar.
        let kts = "plugins { id(\"net.neoforged.moddev\") }\nneoForge {\n runs {\n  configureEach {\n  }\n  val config = Action<RunModel> {\n  }\n  create(\"client\") {\n   client()\n  }\n  create(\"server\") {\n  }\n }\n}\n";
        assert_eq!(names(&[("build.gradle.kts", kts)]), ["runClient", "runServer"]);
        // Çok yükleyicili: her biri ayrı; ortak bölüm çalıştırılmaz.
        let multi = [
            (
                "build.gradle.kts",
                "plugins { id(\"dev.architectury.loom\") apply false }\nsubprojects { }\n",
            ),
            (
                "common/build.gradle.kts",
                "architectury {\n common {\n }\n}\nmodCompileOnly(\"net.fabricmc.fabric-api:fabric-api:1\")\n",
            ),
            (
                "fabric/build.gradle.kts",
                "architectury.fabric()\nloom {\n runs {\n  create(\"datagen\") {\n  }\n  getByName(\"client\") {\n  }\n }\n}\n",
            ),
            ("forge/build.gradle.kts", "architectury.forge()\nloom {\n}\n"),
        ];
        let want = [
            ":fabric:runClient",
            ":forge:runClient",
            ":fabric:runServer",
            ":forge:runServer",
            ":fabric:runDatagen",
        ];
        assert_eq!(names(&multi), want);
        assert!(
            names(&[(
                "build.gradle",
                "plugins { id 'java' }\nmaven { url 'https://maven.neoforged.net' }"
            )])
            .is_empty()
        );
        let url = "plugins { id 'java' }\nrepositories {\n maven { url = 'https://maven.fabricmc.net/' }\n}\n";
        assert!(names(&[("build.gradle", url)]).is_empty());
    }

    /// Ayar dosyalarındaki sınıf ve dosya adları tanınır.
    #[test]
    fn targets() {
        let t = project(&[
            ("src/main/resources/fabric.mod.json", ""),
            ("src/main/resources/a.mixins.json", ""),
            ("src/main/resources/META-INF/neoforge.mods.toml", ""),
            ("src/main/java/a/b/Ana.java", ""),
            ("src/client/java/a/b/mixin/client/EkranMixin.java", ""),
        ]);
        let res = t.path().join("src/main/resources");
        let at = |f: &str, text: &str, line: &str, w: &str| {
            let c = line[..line.find(w).unwrap()].chars().count() + 1;
            target(&res.join(f), text, line, c)
        };
        let class = |s: &str| Some(Target::Class(s.into()));
        let line = "      \"a.b.Ana::init\",";
        assert_eq!(at("fabric.mod.json", "", line, "a.b"), class("a.b.Ana"));
        let file = Some(Target::File(res.join("a.mixins.json")));
        assert_eq!(at("fabric.mod.json", "", "  \"a.mixins.json\"", "mixins"), file);
        assert_eq!(
            at("META-INF/neoforge.mods.toml", "", "config=\"a.mixins.json\"", "mixins"),
            file
        );
        let mix = "{\"package\": \"a.b.mixin\", \"client\": [\"client.EkranMixin\"], \"plugin\": \"a.b.Ek\"}";
        assert_eq!(
            at("a.mixins.json", mix, mix, "client.Ekran"),
            class("a.b.mixin.client.EkranMixin")
        );
        assert_eq!(at("a.mixins.json", mix, mix, "a.b.Ek"), class("a.b.Ek"));
        assert_eq!(at("a.mixins.json", mix, mix, "a.b.mixin"), None);
        let aw = "mutable field net/minecraft/item/ItemStack item Lnet/minecraft/item/Item;";
        assert_eq!(
            at("a.accesswidener", "", aw, "minecraft/item/ItemStack"),
            class("net.minecraft.item.ItemStack")
        );
        assert_eq!(at("a.accesswidener", "", aw, "Item;"), class("net.minecraft.item.Item"));
        let cfg = "public net.minecraft.client.gui.GuiGraphics draw(IILnet/minecraft/A;)V";
        assert_eq!(
            at("accesstransformer.cfg", "", cfg, "client.gui"),
            class("net.minecraft.client.gui.GuiGraphics")
        );
        assert_eq!(at("accesstransformer.cfg", "", cfg, "minecraft/A"), class("net.minecraft.A"));
        let found = class_file(t.path(), "a.b.mixin.client.EkranMixin").unwrap();
        assert!(found.ends_with("src/client/java/a/b/mixin/client/EkranMixin.java"));
    }

    /// Listede olmayan ve bulunmayan mixin'ler ayrılır.
    #[test]
    fn mixin_check() {
        let mix = "{\"package\": \"a.mixin\", \"mixins\": [\"BirMixin\", \"YokMixin\"], \"client\": [\"c.IkiMixin\"]}";
        let src = "package a.mixin;\n@Mixin(X.class)\nclass A {}\n";
        let files = [
            ("build.gradle", ""),
            ("src/main/resources/a.mixins.json", mix),
            ("src/main/java/a/mixin/BirMixin.java", src),
            ("src/main/java/a/mixin/Yardim.java", "// @Mixin(X.class)\n"),
            ("src/main/java/a/mixin/UnutulanMixin.java", src),
            ("src/client/java/a/mixin/c/IkiMixin.java", src),
        ];
        let c = check(project(&files).path());
        assert_eq!(
            (c.missing, c.unlisted),
            (vec!["YokMixin".into()], vec!["UnutulanMixin".into()])
        );
    }

    /// Yükleyici, dosyanın kendi alt projesinden okunur.
    #[test]
    fn note_loaders() {
        let t = project(&[
            (
                "build.gradle.kts",
                "plugins { id(\"dev.architectury.loom\") apply false }\nsubprojects { }\n",
            ),
            ("fabric/build.gradle.kts", "architectury.fabric()\n"),
            ("neo/build.gradle", "plugins { id 'net.neoforged.moddev' }\n"),
            ("duz/build.gradle", "plugins { id 'java' }\n"),
        ]);
        let at = |f: &str| loaders(&t.path().join(f));
        assert_eq!(at("fabric/src/A.java"), ["fabric"]);
        assert_eq!(at("neo/src/main/resources/a.mixins.json"), ["neoforge"]);
        assert!(at("duz/src/A.java").is_empty() && at("neo/README.md").is_empty());
    }

    /// Minecraft sürümü üst klasörden okunur.
    #[test]
    fn minecraft_version() {
        let t = project(&[
            ("gradle.properties", "org.gradle.jvmargs = -Xmx1G\nminecraft_version = 1.21.1\n"),
            ("fabric/src/A.java", ""),
        ]);
        assert_eq!(version(&t.path().join("fabric/src/A.java")).as_deref(), Some("1.21.1"));
    }
}
