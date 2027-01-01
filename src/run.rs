//! ▶ Çalıştır: açık dosyanın projesini ve çalıştırma seçeneklerini bulur. Hiçbir şey çalıştırmaz.

use crate::document::ext_of;
use crate::packs::Pack;
use crate::s;
use std::path::{Path, PathBuf};

/// Çalıştır listesindeki bir seçenek.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Ne yaptığı; boşsa komutun kendisi yeter.
    pub label: String,
    /// `{program}` ve `{file}` gibi yer tutucuları açılmamış komut.
    pub cmd: String,
    /// `{program}` yerine geçecek aracın adı.
    pub tool: String,
    /// Aracın bulunan yolu; yoksa kurulu değildir.
    pub program: Option<PathBuf>,
    /// Komutun çalışacağı klasör.
    pub dir: PathBuf,
}

/// Çalıştırılacak proje ve seçenekleri.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Seçimin hatırlandığı anahtar: proje klasörü ya da tek dosyada `klasör/*.uzantı`.
    pub key: PathBuf,
    /// Projenin klasörü.
    pub dir: PathBuf,
    /// Bulunan seçenekler, en uygunu başta.
    pub choices: Vec<Choice>,
}

/// Araç arama; testlerde sahte klasörlerle kurulur.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// Programların arandığı klasörler.
    pub path: Vec<PathBuf>,
    /// Uygulama menüsü kayıtlarının bulunduğu klasörler.
    pub apps: Vec<PathBuf>,
    /// Seçilmiş ya da projede bulunmuş Python.
    pub python: Option<PathBuf>,
    /// Assembly dosyası için seçilmiş işlemci.
    pub asm: Option<String>,
    /// Uzak alanda oradaki programlar; yerel klasörlere bakılmaz.
    pub far: Option<std::collections::HashMap<String, PathBuf>>,
}

impl Env {
    /// Bu bilgisayarın gerçek klasörleri.
    pub fn system() -> Self {
        let home = crate::config::home();
        let mut path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        // Masaüstünden açılan yont'un PATH'inde bunlar olmayabilir.
        path.extend(
            [
                ".cargo/bin",
                ".local/bin",
                "go/bin",
                ".bun/bin",
                ".deno/bin",
                ".dotnet",
                ".dotnet/tools",
                ".platformio/penv/bin",
                ".platformio/penv/Scripts",
            ]
            .map(|d| home.join(d)),
        );
        let apps = if cfg!(all(unix, not(target_os = "macos"))) {
            vec![home.join(".local/share/applications"), "/usr/share/applications".into()]
        } else {
            Vec::new()
        };
        Self { path, apps, python: None, asm: None, far: None }
    }

    /// Programı `PATH`'te arar; yol verilmişse dosyanın varlığına bakar.
    pub fn which(&self, name: &str) -> Option<PathBuf> {
        let p = Path::new(name);
        if p.components().count() > 1 {
            return p.is_file().then(|| p.into());
        }
        if let Some(m) = &self.far {
            return m.get(name).cloned();
        }
        let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
        self.path
            .iter()
            .flat_map(|d| exts.iter().map(move |e| d.join(format!("{name}{e}"))))
            .find(|p| p.is_file())
    }

    /// Uygulama menüsünde kayıtlı programlar; PATH'te olmayan AppImage ve benzerleri böyle bulunur.
    pub fn from_menu(&self, tool: &str) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for e in self.apps.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten() {
            if e.path().extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
            let Some(x) = t.lines().find_map(|l| l.strip_prefix("Exec=")) else { continue };
            let bin = match x.strip_prefix('"') {
                Some(q) => q.split('"').next().unwrap_or(""),
                None => x.split_whitespace().next().unwrap_or(""),
            };
            let p = PathBuf::from(bin);
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            // `GodotHub` gibi yöneticiler aracın kendisi değildir.
            let rest = name.strip_prefix(tool);
            let ok = rest.is_some_and(|r| !r.starts_with(char::is_alphabetic));
            if ok && p.is_file() && !out.contains(&p) {
                out.push(p);
            }
        }
        out.sort();
        out
    }
}

/// Kurulu Godot sürümleri; `dir` projesinin istediği sürüm başa gelir.
pub fn godots(env: &Env, dir: &Path) -> Vec<PathBuf> {
    let t = std::fs::read_to_string(dir.join("project.godot")).unwrap_or_default();
    // config/features=PackedStringArray("4.7", "Mobile")
    let want: Option<&str> = t.lines().find(|l| l.starts_with("config/features")).and_then(|l| {
        l.split('"').skip(1).step_by(2).find(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    });
    let mut all: Vec<PathBuf> = ["godot", "godot4"].iter().filter_map(|n| env.which(n)).collect();
    all.extend(env.from_menu("godot"));
    let mono = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "csproj"));
    // Sürümü tutan önce; C# projesinde mono derlemesi, değilse düz olanı.
    all.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let version = want.is_some_and(|w| n.contains(&format!("v{w}")));
        (!version, n.contains("mono") != mono, std::cmp::Reverse(n))
    });
    all
}

/// Bir klasörün seçeneklerini toplayan yardımcı.
struct Find<'a> {
    /// Araçların arandığı yerler.
    env: &'a Env,
    /// İncelenen klasör.
    dir: PathBuf,
    /// Bulunan seçenekler.
    out: Vec<Choice>,
}

impl Find<'_> {
    /// `PATH`'teki aracı kullanan seçenek ekler.
    fn add(&mut self, tool: &str, label: &str, cmd: &str) {
        let program = self.env.which(tool);
        self.put(tool, program, label, cmd);
    }

    /// Programı belli seçenek ekler; aynısı varsa atlar.
    fn put(&mut self, tool: &str, program: Option<PathBuf>, label: &str, cmd: &str) {
        let c = Choice {
            label: label.into(),
            cmd: cmd.into(),
            tool: tool.into(),
            program,
            dir: self.dir.clone(),
        };
        if !self.out.iter().any(|o| o.cmd == c.cmd && o.program == c.program) {
            self.out.push(c);
        }
    }

    /// Klasördeki dosyanın metni; yoksa boş.
    fn read(&self, n: &str) -> String {
        std::fs::read_to_string(self.dir.join(n)).unwrap_or_default()
    }

    /// Cargo projesinin program, örnek ve test komutları.
    fn cargo(&mut self, file: Option<&Path>) {
        let t: toml::Table = self.read("Cargo.toml").parse().unwrap_or_default();
        let mut bins: Vec<String> = t
            .get("bin")
            .and_then(|b| b.as_array())
            .into_iter()
            .flatten()
            .filter_map(|b| b.get("name")?.as_str().map(String::from))
            .collect();
        for e in std::fs::read_dir(self.dir.join("src/bin")).into_iter().flatten().flatten() {
            bins.extend(e.path().file_stem().map(|s| s.to_string_lossy().into_owned()));
        }
        if self.dir.join("src/main.rs").is_file() {
            let name = t.get("package").and_then(|p| p.get("name")?.as_str());
            bins.extend(name.map(String::from));
        }
        bins.sort();
        bins.dedup();
        if let Some(n) =
            file.filter(|p| p.starts_with(self.dir.join("examples"))).and_then(|p| p.file_stem())
        {
            self.add("cargo", "", &format!("{{program}} run --example {}", n.to_string_lossy()));
        }
        // Açık dosya programlardan biriyse o başa gelir.
        if let Some(n) = file.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned())
            && let Some(i) = bins.iter().position(|b| *b == n)
        {
            let b = bins.remove(i);
            bins.insert(0, b);
        }
        let lib = bins.is_empty() && t.contains_key("package");
        match bins.as_slice() {
            _ if lib => {}
            [] | [_] => self.add("cargo", "", "{program} run"),
            many => {
                for b in many {
                    self.add("cargo", "", &format!("{{program}} run --bin {b}"));
                }
            }
        }
        self.add("cargo", "", "{program} test");
    }

    /// `package.json` içindeki betikler.
    fn node(&mut self) {
        let v: serde_json::Value =
            serde_json::from_str(&self.read("package.json")).unwrap_or_default();
        let has = |f: &str| self.dir.ancestors().take(4).any(|d| d.join(f).is_file());
        let pm = if has("pnpm-lock.yaml") {
            "pnpm"
        } else if has("yarn.lock") {
            "yarn"
        } else if has("bun.lock") || has("bun.lockb") {
            "bun"
        } else {
            "npm"
        };
        let mut names: Vec<&String> =
            v["scripts"].as_object().map(|o| o.keys().collect()).unwrap_or_default();
        names.sort_by_key(|n| match n.as_str() {
            "dev" => 0,
            "start" => 1,
            _ => 2,
        });
        for n in names.into_iter().take(20) {
            self.add(pm, v["scripts"][n].as_str().unwrap_or(""), &format!("{{program}} run {n}"));
        }
    }

    /// Godot sürümleri; projenin istediği sürüm başa gelir.
    fn godot(&mut self) {
        let all = godots(self.env, &self.dir);
        let mut list: Vec<Option<PathBuf>> = all.into_iter().map(Some).collect();
        if list.is_empty() {
            list.push(None);
        }
        for (label, cmd) in [
            (s!("Oyunu çalıştır", "Run the game"), "{program} --path {project}"),
            (s!("Düzenleyicide aç", "Open in the editor"), "{program} -e --path {project}"),
        ] {
            for p in &list {
                self.put("godot", p.clone(), label, cmd);
            }
        }
    }

    /// Gradle görevleri: Android, Minecraft modu ya da düz Java.
    fn gradle(&mut self) {
        let mut t = self.read("build.gradle") + &self.read("build.gradle.kts");
        for e in std::fs::read_dir(&self.dir).into_iter().flatten().flatten().take(200) {
            for n in ["build.gradle", "build.gradle.kts"] {
                t += &std::fs::read_to_string(e.path().join(n)).unwrap_or_default();
            }
        }
        let wrap = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };
        let w = self.dir.join(wrap);
        let p = if w.is_file() { Some(w) } else { self.env.which("gradle") };
        let has = |v: &[&str]| v.iter().any(|x| t.contains(x));
        let mods = crate::mods::tasks(&self.dir);
        for m in &mods {
            let l = match m.run.as_str() {
                "client" => s!("Oyunu modla aç", "Start the game with the mod"),
                "server" => s!("Sunucuyu modla aç", "Start the server with the mod"),
                "data" | "clientData" | "serverData" | "datagen" => {
                    s!("Veri dosyalarını üret", "Generate the data files")
                }
                _ => "",
            };
            let l = match (l, m.part.as_str()) {
                ("", _) | (_, "") => l.to_string(),
                (l, part) => format!("{l} · {part}"),
            };
            self.put("gradle", p.clone(), &l, &format!("{{program}} {}", m.name));
        }
        if !mods.is_empty() && crate::mods::loom(&t) {
            // Fabric'te Minecraft'ın kaynağı ancak bu görevden sonra okunur adlarla görünür.
            let l = s!("Minecraft kaynaklarını hazırla", "Prepare the Minecraft sources");
            self.put("gradle", p.clone(), l, "{program} genSources");
        }
        let mut tasks: Vec<(&str, &str)> = Vec::new();
        if has(&["com.android.application", "libs.plugins.android.application"]) {
            tasks.push((s!("Telefona kur", "Install on the device"), "installDebug"));
        } else if mods.is_empty() {
            tasks.push(("", "run"));
        }
        tasks.push(("", "build"));
        for (l, k) in tasks {
            self.put("gradle", p.clone(), l, &format!("{{program}} {k}"));
        }
    }

    /// CMake programlarını derleyip çalıştıran komutlar.
    fn cmake(&mut self) {
        let build = "{program} -B build && {program} --build build";
        for l in self.read("CMakeLists.txt").lines() {
            let Some(r) = l.trim().strip_prefix("add_executable(") else { continue };
            let n = r.split(|c: char| c.is_whitespace() || c == ')').next().unwrap_or("");
            if !n.is_empty() && !n.contains('$') {
                let run =
                    if cfg!(windows) { format!("build\\{n}.exe") } else { format!("./build/{n}") };
                self.add(
                    "cmake",
                    s!("Derle ve çalıştır", "Build and run"),
                    &format!("{build} && {run}"),
                );
            }
        }
        self.add("cmake", s!("Derle", "Build"), build);
    }

    /// Makefile hedefleri; `run` başa gelir.
    fn make(&mut self) {
        let t = self.read("Makefile") + &self.read("makefile");
        let mut names: Vec<&str> = t
            .lines()
            .filter(|l| !l.starts_with(['\t', ' ', '#', '.']))
            .filter_map(|l| l.split_once(':').filter(|x| !x.1.starts_with('=')).map(|x| x.0.trim()))
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)))
            .collect();
        names.sort_by_key(|n| *n != "run");
        names.dedup();
        if names.first() == Some(&"run") {
            self.add("make", "", "{program} run");
        }
        self.add("make", "", "{program}");
        for n in names.into_iter().filter(|n| *n != "run").take(12) {
            self.add("make", "", &format!("{{program}} {n}"));
        }
    }

    /// PlatformIO işleri; birden çok kart ortamı varsa yükleme her biri için ayrı satırdır.
    fn platformio(&mut self) {
        let all = crate::serial::environments(&self.read("platformio.ini"));
        let each = if all.len() > 1 { all } else { vec![String::new()] };
        for e in &each {
            let own = if e.is_empty() { String::new() } else { format!(" -e {}", quote(e)) };
            for (label, t) in [
                (s!("Derle ve karta yükle", "Build and upload"), " -t upload{port}"),
                (s!("Yükle ve izle", "Upload and monitor"), " -t upload -t monitor{port}"),
                (s!("Derle", "Build"), ""),
            ] {
                self.add("pio", label, &format!("{{program}} run{own}{t}"));
            }
        }
        for (label, t) in [
            (s!("Seri monitör", "Serial monitor"), "device monitor{port}"),
            (s!("Kart üstünde test", "Test on the board"), "test"),
            (s!("Temizle", "Clean"), "run -t clean"),
            (s!("Kod tamamlamayı hazırla", "Prepare code completion"), "run -t compiledb"),
        ] {
            self.add("pio", label, &format!("{{program}} {t}"));
        }
    }

    /// .NET projelerinin çalıştırma, test ve derleme komutları.
    fn dotnet(&mut self, projects: &[String]) {
        let mut test = false;
        for p in projects {
            let t = self.read(p).to_lowercase();
            let has = |v: &[&str]| v.iter().any(|x| t.contains(x));
            let tests = has(&["microsoft.net.test.sdk", "mstest.sdk", "tunit", "xunit.v3"]);
            test |= tests;
            let windows = has(&["<usewindowsforms>true", "<usewpf>true"]);
            let program = has(&[
                "<outputtype>exe",
                "<outputtype>winexe",
                "sdk.web\"",
                "sdk.worker\"",
                "sdk.blazorwebassembly\"",
            ]);
            // Türü yazmayan proje kitaplıktır; hiç okunamayan projede denemek kullanıcıya kalır.
            if (program || !t.contains("<project")) && !tests && (cfg!(windows) || !windows) {
                self.add("dotnet", "", &format!("{{program}} run --project {}", quote(p)));
            }
        }
        if test {
            self.add("dotnet", "", "{program} test");
        }
        self.add("dotnet", "", "{program} build");
    }

    /// TypeScript dosyası: projedeki `tsx`, `bun`, sonra tür yazımını kendisi atlayan `node`.
    fn typescript(&mut self) {
        if self.dir.ancestors().take(6).any(|d| d.join("node_modules/tsx").is_dir()) {
            self.add("node", "", "{program} --import tsx {file}");
        }
        if self.env.which("bun").is_some() {
            self.add("bun", "", "{program} {file}");
        }
        self.add("node", "", "{program} {file}");
    }

    /// Projenin sanal ortamındaki Python, yoksa sistemdeki.
    fn python(&mut self) -> (String, Option<PathBuf>) {
        let venv = crate::python::envs(&self.dir)
            .into_iter()
            .find(|p| p.missing.is_none())
            .map(|p| p.path);
        (
            "python".into(),
            self.env
                .python
                .clone()
                .or(venv)
                .or_else(|| self.env.which("python3"))
                .or_else(|| self.env.which("python")),
        )
    }

    /// Klasördeki işaretlere göre seçenekler; işaret yoksa hiçbir şey eklemez.
    fn project(&mut self, file: Option<&Path>, root: &Path) {
        // Açık dosya imaj tarifiyse önce onun işleri gelir.
        if let Some(f) =
            file.filter(|f| f.parent() == Some(&*self.dir) && crate::docker::is_dockerfile(f))
        {
            let name = crate::docker::image_name(f.parent().unwrap_or(&self.dir));
            let build = format!("{{program}} build -t {name} -f {{file}} {{folder}}");
            self.add("docker", s!("İmajı derle", "Build the image"), &build);
            let run = format!("{build} && {{program}} run --rm -it {name}");
            self.add("docker", s!("Derle ve çalıştır", "Build and run"), &run);
        }
        let names: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let has = |n: &str| names.iter().any(|x| x == n);
        let ext = |e: &str| names.iter().find(|x| x.ends_with(e)).cloned();
        if has("project.godot") {
            self.godot();
        }
        if has("package.xml") && has("CMakeLists.txt") || has("package.xml") && has("setup.py") {
            // ROS paketi çalışma alanının kökünde derlenir.
            let ws = self.dir.ancestors().find(|d| d.file_name().is_some_and(|n| n == "src"));
            let ws =
                ws.and_then(Path::parent).filter(|w| w.starts_with(root)).map(Path::to_path_buf);
            let keep = self.dir.clone();
            let pkg = keep.file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.dir = ws.unwrap_or(keep.clone());
            self.add("colcon", "", &format!("{{program}} build --packages-select {pkg}"));
            self.add("colcon", "", "{program} build");
            self.dir = keep;
        }
        if has("Cargo.toml") {
            self.cargo(file);
        }
        if has("package.json") {
            self.node();
        }
        if has("pubspec.yaml") {
            if self.read("pubspec.yaml").contains("sdk: flutter") {
                self.add("flutter", "", "{program} run");
            } else {
                self.add("dart", "", "{program} run");
            }
        }
        if has("platformio.ini") {
            self.platformio();
        }
        if has("build.gradle")
            || has("build.gradle.kts")
            || has("settings.gradle")
            || has("settings.gradle.kts")
        {
            self.gradle();
        }
        // Unity projesi kendi düzenleyicisinden çalışır; csproj dosyalarını o üretir.
        let unity = self.dir.join("ProjectSettings/ProjectVersion.txt").is_file();
        if !unity && !has("project.godot") {
            if let Some(p) = ext(".slnx").or_else(|| ext(".sln")) {
                let text = self.read(&p);
                // İki biçimde de proje yolları tırnak içindedir; Windows ayracıyla yazılmış olabilir.
                let list: Vec<String> = text
                    .split('"')
                    .filter(|s| [".csproj", ".fsproj", ".vbproj"].iter().any(|e| s.ends_with(e)))
                    .map(|s| s.replace('\\', "/"))
                    .collect();
                self.dotnet(&list);
            } else if let Some(p) =
                ext(".csproj").or_else(|| ext(".fsproj")).or_else(|| ext(".vbproj"))
            {
                self.dotnet(&[p]);
            }
        }
        if has("go.mod") {
            self.add("go", "", "{program} run .");
            self.add("go", "", "{program} test ./...");
        }
        if has("CMakeLists.txt") && !has("package.xml") {
            if self.read("CMakeLists.txt").contains("IDF_PATH") {
                let l = s!("Derle ve karta yükle", "Build and upload");
                self.add("idf.py", l, "{program} build flash monitor");
                self.add("idf.py", s!("Derle", "Build"), "{program} build");
            } else {
                self.cmake();
            }
        }
        if has("Makefile") || has("makefile") {
            self.make();
        }
        if has("build.zig") {
            for t in ["build run", "build test", "build"] {
                self.add("zig", "", &format!("{{program}} {t}"));
            }
        }
        if self.dir.join("bin/rails").is_file() {
            self.add("ruby", "Rails", "{program} bin/rails server");
            self.add("ruby", "", "{program} bin/rails test");
        } else if has("Rakefile") {
            self.add("rake", "", "{program}");
        }
        if has("artisan") {
            self.add("php", "Laravel", "{program} artisan serve");
            self.add("php", "", "{program} artisan test");
        }
        if has("composer.json") {
            let v: serde_json::Value =
                serde_json::from_str(&self.read("composer.json")).unwrap_or_default();
            let names = v["scripts"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>());
            // Composer'ın kendi olaylarına bağlı betikler elle çalıştırılmaz.
            let own = |n: &&String| !n.starts_with("post-") && !n.starts_with("pre-");
            for n in names.unwrap_or_default().iter().filter(own).take(12) {
                self.add("composer", "", &format!("{{program}} run-script {n}"));
            }
        }
        // Genel klasörü `public` olan site, yoksa kökteki `index.php`.
        let site =
            ["public", "."].into_iter().find(|d| self.dir.join(d).join("index.php").is_file());
        // `public` klasörünün kendisi proje değildir; asıl proje üstündedir.
        let inner = self.dir.ends_with("public");
        if let Some(d) = site.filter(|_| !has("artisan") && !inner) {
            let label = s!("Siteyi aç: 127.0.0.1:8000", "Serve the site: 127.0.0.1:8000");
            self.add("php", label, &format!("{{program}} -S 127.0.0.1:8000 -t {d}"));
        }
        if has("manage.py") {
            let (t, p) = self.python();
            self.put(&t, p, "Django", "{program} manage.py runserver");
        }
        if has("pyproject.toml") || has("requirements.txt") {
            for n in ["main.py", "app.py", "run.py"].iter().filter(|n| has(n)) {
                let (t, p) = self.python();
                self.put(&t, p, "", &format!("{{program}} {n}"));
            }
        }
        if ["compose.yaml", "compose.yml", "docker-compose.yml", "docker-compose.yaml"]
            .iter()
            .any(|n| has(n))
        {
            self.add("docker", "", "{program} compose up");
        }
    }

    /// Proje işareti yoksa dosyanın kendisi.
    fn single(&mut self, file: &Path) {
        let e = ext_of(file);
        let name = if cfg!(windows) { "run.exe" } else { "run" };
        let out = crate::config::cache_dir().join(name).to_string_lossy().into_owned();
        let compile = format!("{{program}} {{file}} -o {} && {}", quote(&out), quote(&out));
        let (tool, cmd): (&str, &str) = match e.as_str() {
            "py" | "pyw" => {
                let (t, p) = self.python();
                return self.put(&t, p, "", "{program} {file}");
            }
            _ if crate::asm::is_asm(&e) => {
                let env = self.env;
                for (label, tool, cmd) in crate::asm::choices(file, env.asm.as_deref(), env) {
                    self.add(&tool, &label, &cmd);
                }
                return;
            }
            "sh" | "bash" => ("bash", "{program} {file}"),
            "fish" => ("fish", "{program} {file}"),
            "zsh" => ("zsh", "{program} {file}"),
            "js" | "mjs" | "cjs" => ("node", "{program} {file}"),
            "ts" | "mts" | "cts" => return self.typescript(),
            // Unity betiği kendi başına çalışmaz.
            "cs" if self
                .dir
                .ancestors()
                .any(|d| d.join("ProjectSettings/ProjectVersion.txt").is_file()) =>
            {
                return;
            }
            "cs" => ("dotnet", "{program} run {file}"),
            "fsx" => ("dotnet", "{program} fsi {file}"),
            "lua" => ("lua", "{program} {file}"),
            "rb" => ("ruby", "{program} {file}"),
            "php" => ("php", "{program} {file}"),
            "pl" => ("perl", "{program} {file}"),
            "r" => ("Rscript", "{program} {file}"),
            "jl" => ("julia", "{program} {file}"),
            "go" => ("go", "{program} run {file}"),
            "java" => ("java", "{program} {file}"),
            "dart" => ("dart", "{program} run {file}"),
            "swift" => ("swift", "{program} {file}"),
            "zig" => ("zig", "{program} run {file}"),
            "ps1" => ("pwsh", "{program} -File {file}"),
            "c" => ("cc", &compile),
            "cpp" | "cc" | "cxx" => ("c++", &compile),
            "rs" => ("rustc", &compile),
            _ => return,
        };
        self.add(tool, "", cmd);
    }
}

/// Kabuk için tek sözcük; bash, zsh ve fish'te aynı anlama gelir.
pub fn quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "/._-+:@%=,".contains(c)) {
        return s.into();
    }
    if cfg!(windows) {
        return format!("\"{s}\"");
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Yer tutucuları doldurur. `{file}` gereken komutta dosya yoksa `None`.
pub fn expand(
    cmd: &str,
    program: Option<&Path>,
    tool: &str,
    file: Option<&Path>,
    dir: &Path,
) -> Option<String> {
    let path = |p: &Path| quote(&p.to_string_lossy());
    let prog = program.map_or_else(|| quote(tool), path);
    let mut out = String::new();
    let mut rest = cmd;
    while let Some(i) = rest.find('{') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find('}').map_or(rest.len(), |e| e + 1);
        match &rest[..end] {
            "{program}" => out += &prog,
            "{file}" | "{dosya}" => out += &path(file?),
            "{name}" | "{ad}" => out += &quote(&file?.file_stem()?.to_string_lossy()),
            "{folder}" | "{klasor}" => out += &path(file?.parent()?),
            "{project}" | "{proje}" => out += &path(dir),
            other => out += other,
        }
        rest = &rest[end..];
    }
    Some(out + rest)
}

/// Klasörde bu işaret var mı; `*.uzanti` da olur.
fn marker(names: &[String], m: &str) -> bool {
    match m.strip_prefix('*') {
        Some(e) => names.iter().any(|n| n.ends_with(e)),
        None => names.iter().any(|n| n == m),
    }
}

/// Dosyadan köke doğru en yakın projeyi bulur. `root` yoksa (tek dosya penceresi) Git kökünde ya da evde durur.
pub fn find(file: Option<&Path>, root: Option<&Path>, packs: &[Pack], env: &Env) -> Option<Target> {
    let start = file.and_then(Path::parent).or(root)?.to_path_buf();
    let home = crate::config::home();
    let top = root.filter(|r| start.starts_with(r)).map(Path::to_path_buf).unwrap_or_else(|| {
        let git = start.ancestors().find(|a| a.join(".git").exists());
        git.unwrap_or(&start).to_path_buf()
    });
    let ext = file.map(ext_of).unwrap_or_default();
    let pack = |f: &mut Find, p: &Pack| {
        let tool = p.program.clone().unwrap_or_else(|| p.name.to_lowercase());
        for s in &p.run {
            f.add(&tool, if s.name.is_empty() { &p.name } else { &s.name }, &s.command);
        }
    };
    for d in start.ancestors().take_while(|d| d.starts_with(&top) && **d != home) {
        let names: Vec<String> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let mut f = Find { env, dir: d.into(), out: Vec::new() };
        for p in packs.iter().filter(|p| p.markers.iter().any(|m| marker(&names, m))) {
            pack(&mut f, p);
        }
        f.project(file, &top);
        if !f.out.is_empty() {
            // Projenin yanında açık dosyayı tek başına çalıştırmak da seçenektir.
            if let Some(p) = file.filter(|_| {
                let own = [
                    "py", "sh", "bash", "js", "mjs", "cjs", "ts", "mts", "cts", "lua", "rb", "php",
                    "zig",
                ];
                own.contains(&ext.as_str()) || crate::asm::is_asm(&ext)
            }) {
                let n = f.out.len();
                f.single(p);
                // Makefile'ın kullanmadığı assembly dosyasında kendi seçenekleri başa gelir.
                let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let make = f.read("Makefile") + &f.read("makefile");
                if crate::asm::is_asm(&ext) && !make.contains(&name) {
                    f.out.rotate_left(n);
                }
            }
            return Some(Target { key: d.into(), dir: d.into(), choices: f.out });
        }
    }
    let file = file?;
    let mut f = Find { env, dir: start.clone(), out: Vec::new() };
    for p in packs.iter().filter(|p| p.has_ext(&ext)) {
        pack(&mut f, p);
    }
    f.single(file);
    // Aynı klasördeki assembly dosyaları ayrı işlemciler için olabilir; seçim dosyaya aittir.
    let key = match crate::asm::is_asm(&ext) {
        true => file.to_path_buf(),
        false => start.join(format!("*.{ext}")),
    };
    Some(Target { key, dir: start, choices: f.out })
}

/// Listede görünen satır: dosya ve proje adları yerine konmuş.
pub fn label(c: &Choice, file: Option<&Path>) -> String {
    let name = |p: Option<&Path>| {
        p.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let mut s = show(c);
    for (k, v) in [
        ("{dosya}", name(file)),
        ("{file}", name(file)),
        ("{proje}", name(Some(&c.dir))),
        ("{project}", name(Some(&c.dir))),
    ] {
        s = s.replace(k, &v);
    }
    s
}

/// Komut, araç adıyla ve tam yol olmadan.
pub fn show(c: &Choice) -> String {
    let tool = match &c.program {
        // Birden çok kurulumdan hangisi olduğu görünsün.
        Some(p) if c.tool == "godot" => {
            p.file_name().unwrap_or_default().to_string_lossy().into_owned()
        }
        _ => c.tool.rsplit('/').next().unwrap_or(&c.tool).to_string(),
    };
    // Assembly'nin uzun derleme zinciri yerine işlemci ve çevirici yazar.
    if crate::asm::of_command(&c.cmd).is_some() {
        return format!("{} · {tool}", c.label);
    }
    let cmd = c.cmd.replace("{program}", &tool).replace("{port}", "");
    if c.label.is_empty() { cmd } else { format!("{}: {cmd}", c.label) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Geçici proje ve sahte araçlar.
    struct D(tempfile::TempDir, Env);

    /// Dosyaları ve boş araç programlarını oluşturur.
    fn d(files: &[(&str, &str)], tools: &[&str]) -> D {
        let t = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let p = t.path().join("p").join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        let bin = t.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for n in tools {
            std::fs::write(
                bin.join(if cfg!(windows) { format!("{n}.exe") } else { n.to_string() }),
                "",
            )
            .unwrap();
        }
        let env = Env { path: vec![bin], apps: vec![t.path().join("apps")], ..Default::default() };
        D(t, env)
    }

    impl D {
        /// Projenin kökü.
        fn root(&self) -> PathBuf {
            self.0.path().join("p")
        }
        /// Dosya için bulunan seçenekler, yazıyla.
        fn at(&self, f: &str, packs: &[Pack]) -> Vec<String> {
            let r = self.root();
            let file = (!f.is_empty()).then(|| r.join(f));
            find(file.as_deref(), Some(&r), packs, &self.1)
                .map(|t| t.choices.iter().map(show).collect())
                .unwrap_or_default()
        }
    }

    /// Her proje türü kendi komutlarını verir.
    #[test]
    fn projects() {
        let t = d(
            &[
                ("rs/Cargo.toml", "[package]\nname = \"ana\"\n"),
                ("rs/src/main.rs", ""),
                ("rs/src/bin/yan.rs", ""),
                ("lib/Cargo.toml", "[package]\nname = \"k\"\n"),
                ("lib/src/lib.rs", ""),
                (
                    "web/package.json",
                    r#"{"scripts":{"build":"vite build","dev":"vite","test":"x"}}"#,
                ),
                ("web/pnpm-lock.yaml", ""),
                ("web/src/a.ts", ""),
                ("cs/A.csproj", ""),
                ("cs/A.cs", ""),
                (
                    "net/N.sln",
                    "Project(\"{9A}\") = \"Web\", \"src\\Web\\Web.csproj\", \"{1}\"\nProject(\"{9A}\") = \"Ortak\", \"src\\Ortak\\Ortak.csproj\", \"{2}\"\nProject(\"{9A}\") = \"T\", \"test\\T.csproj\", \"{3}\"\nProject(\"{9A}\") = \"Form\", \"Form.csproj\", \"{4}\"\n",
                ),
                ("net/readme.txt", ""),
                ("net/src/Web/Web.csproj", "<Project Sdk=\"Microsoft.NET.Sdk.Web\"/>"),
                ("net/src/Ortak/Ortak.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\"/>"),
                (
                    "net/test/T.csproj",
                    "<Project><PackageReference Include=\"Microsoft.NET.Test.Sdk\"/></Project>",
                ),
                (
                    "net/Form.csproj",
                    "<Project><OutputType>WinExe</OutputType><UseWPF>true</UseWPF></Project>",
                ),
                ("tek/d.cs", ""),
                ("zig/build.zig", ""),
                ("zig/src/a.zig", ""),
                (
                    "site/composer.json",
                    "{\"scripts\": {\"kontrol\": \"x\", \"post-install-cmd\": \"y\"}}",
                ),
                ("site/public/index.php", ""),
                ("rails/bin/rails", ""),
                ("rails/app/a.rb", ""),
                ("tsx/a.ts", ""),
                ("tsx/node_modules/tsx/package.json", ""),
                ("unity/U.csproj", ""),
                ("unity/ProjectSettings/ProjectVersion.txt", ""),
                ("unity/Assets/O.cs", ""),
                ("mod/build.gradle", "plugins { id 'fabric-loom' }"),
                ("mod/src/M.java", ""),
                ("app/settings.gradle.kts", ""),
                ("app/app/build.gradle.kts", "plugins { id(\"com.android.application\") }"),
                ("fl/pubspec.yaml", "dependencies:\n  flutter:\n    sdk: flutter\n"),
                ("pio/platformio.ini", ""),
                ("pio2/platformio.ini", "[env:uno]\n[env:esp32]\n"),
                ("ros/src/paket/package.xml", ""),
                ("ros/src/paket/CMakeLists.txt", ""),
                ("ros/src/paket/src/d.cpp", ""),
                ("cm/CMakeLists.txt", "project(x)\nadd_executable(oyun main.cpp)\n"),
                ("mk/Makefile", "CC := gcc\nall: x\n\tcc\nrun: all\n\t./x\n.PHONY: all\n"),
                ("go/go.mod", ""),
                ("dj/manage.py", ""),
                ("dj/.venv/bin/python", ""),
                ("dc/compose.yaml", ""),
                ("dc/Dockerfile", ""),
                ("esp/CMakeLists.txt", "include($ENV{IDF_PATH}/tools/cmake/project.cmake)"),
                ("pp/pyproject.toml", ""),
                ("pp/main.py", ""),
                ("pp/src/z.txt", ""),
                ("tek/a.py", ""),
                ("tek/b.cpp", ""),
                ("tek/c.txt", ""),
            ],
            &["cargo", "python3", "make"],
        );
        assert_eq!(
            t.at("rs/src/main.rs", &[]),
            ["cargo run --bin ana", "cargo run --bin yan", "cargo test"]
        );
        assert_eq!(t.at("rs/src/bin/yan.rs", &[])[0], "cargo run --bin yan");
        assert_eq!(t.at("lib/src/lib.rs", &[]), ["cargo test"]);
        assert_eq!(
            t.at("web/src/a.ts", &[]),
            ["vite: pnpm run dev", "vite build: pnpm run build", "x: pnpm run test", "node {file}"]
        );
        assert_eq!(t.at("cs/A.cs", &[]), ["dotnet run --project A.csproj", "dotnet build"]);
        // Pencere uygulaması yalnızca Windows'ta çalışır.
        let mut net =
            vec!["dotnet run --project src/Web/Web.csproj", "dotnet test", "dotnet build"];
        if cfg!(windows) {
            net.insert(1, "dotnet run --project Form.csproj");
        }
        assert_eq!(t.at("net/readme.txt", &[]), net);
        assert_eq!(t.at("tek/d.cs", &[]), ["dotnet run {file}"]);
        assert_eq!(
            t.at("zig/src/a.zig", &[]),
            ["zig build run", "zig build test", "zig build", "zig run {file}"]
        );
        let v = t.at("site/public/index.php", &[]);
        assert_eq!(
            v,
            [
                "composer run-script kontrol",
                "Siteyi aç: 127.0.0.1:8000: php -S 127.0.0.1:8000 -t public",
                "php {file}"
            ]
        );
        assert_eq!(t.at("rails/app/a.rb", &[])[0], "Rails: ruby bin/rails server");
        assert_eq!(t.at("tsx/a.ts", &[]), ["node --import tsx {file}", "node {file}"]);
        assert!(t.at("unity/Assets/O.cs", &[]).is_empty());
        assert_eq!(t.at("mod/src/M.java", &[])[0], "Oyunu modla aç: gradle runClient");
        assert_eq!(t.at("app/settings.gradle.kts", &[])[0], "Telefona kur: gradle installDebug");
        assert_eq!(t.at("fl/pubspec.yaml", &[]), ["flutter run"]);
        let v = t.at("pio/platformio.ini", &[]);
        assert_eq!((v[0].as_str(), v.len()), ("Derle ve karta yükle: pio run -t upload", 7));
        let v = t.at("pio2/platformio.ini", &[]);
        assert_eq!(v[4], "Yükle ve izle: pio run -e esp32 -t upload -t monitor");
        assert_eq!(t.at("cm/CMakeLists.txt", &[]).len(), 2);
        assert_eq!(t.at("mk/Makefile", &[]), ["make run", "make", "make all"]);
        assert_eq!(t.at("go/go.mod", &[])[0], "go run .");
        assert_eq!(t.at("dc/compose.yaml", &[]), ["docker compose up"]);
        // Açık dosya imaj tarifiyse derleme önce gelir.
        let v = t.at("dc/Dockerfile", &[]);
        assert!(v[0].contains("docker build -t dc -f {file}") && v[1].contains("run --rm -it dc"));
        assert_eq!((v.len(), v[2].as_str()), (3, "docker compose up"), "{v:?}");
        assert_eq!(t.at("esp/CMakeLists.txt", &[])[1], "Derle: idf.py build");
        assert_eq!(t.at("pp/src/z.txt", &[]), ["python main.py"]);
        assert_eq!(t.at("tek/a.py", &[]), ["python {file}"]);
        assert_eq!(t.at("tek/b.cpp", &[]).len(), 1);
        assert!(t.at("tek/c.txt", &[]).is_empty());
        // ROS paketi çalışma alanının kökünde derlenir.
        let r = t.root();
        let x = find(Some(&r.join("ros/src/paket/src/d.cpp")), Some(&r), &[], &t.1).unwrap();
        assert_eq!((x.key, x.choices[0].dir.clone()), (r.join("ros/src/paket"), r.join("ros")));
        assert_eq!(show(&x.choices[0]), "colcon build --packages-select paket");
        // Kurulu olmayan araç işaretlenir; sanal ortamdaki Python seçilir.
        assert!(x.choices[0].program.is_none());
        if !cfg!(windows) {
            let x = find(Some(&r.join("dj/manage.py")), Some(&r), &[], &t.1).unwrap();
            assert!(x.choices[0].program.as_ref().unwrap().ends_with(".venv/bin/python"));
        }
        // Kökte işaret yoksa ve dosya açık değilse öneri olmaz.
        assert!(find(None, Some(&r), &[], &t.1).is_none_or(|t| t.choices.is_empty()));
    }

    /// Projenin istediği Godot sürümü başa gelir.
    #[cfg(unix)]
    #[test]
    fn godot_version() {
        let t = d(
            &[
                ("o/project.godot", "config/features=PackedStringArray(\"4.7\", \"Mobile\")\n"),
                ("o/a.gd", ""),
            ],
            &[],
        );
        let apps = t.0.path().join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        for (i, n) in
            ["Godot_v4.3-stable", "Godot_v4.7.1-stable", "Godot_v4.7.1-stable_mono", "GodotHub-1.5"]
                .iter()
                .enumerate()
        {
            let p = t.0.path().join(n);
            std::fs::write(&p, "").unwrap();
            std::fs::write(
                apps.join(format!("{i}.desktop")),
                format!("[Desktop Entry]\nExec={} %f\n", p.display()),
            )
            .unwrap();
        }
        let v = t.at("o/a.gd", &[]);
        assert_eq!(v[0], "Oyunu çalıştır: Godot_v4.7.1-stable --path {project}");
        assert_eq!(v.len(), 6);
        assert!(v.iter().all(|x| !x.contains("Hub")));
    }

    /// Dil paketinin komutları listelenir, yer tutucular açılır.
    #[test]
    fn packs_and_command() {
        let p = Pack {
            name: "Balta".into(),
            extensions: vec!["blt".into()],
            markers: vec!["*.proje".into()],
            program: Some("balta".into()),
            run: vec![crate::packs::Step {
                name: "Yont".into(),
                command: "{program} {file}".into(),
            }],
            ..Default::default()
        };
        let t = d(&[("x/a.proje", ""), ("x/src/b.blt", ""), ("tek/c.blt", "")], &["balta"]);
        let packs = std::slice::from_ref(&p);
        assert_eq!(t.at("x/src/b.blt", packs), ["Yont: balta {file}"]);
        assert_eq!(t.at("tek/c.blt", packs), ["Yont: balta {file}"]);
        let r = t.root();
        let x = find(Some(&r.join("tek/c.blt")), Some(&r), packs, &t.1).unwrap();
        assert!(x.key.ends_with("*.blt") && x.choices[0].program.is_some());
        // Yer tutucular kaçışla açılır.
        let e = |c: &str, f: Option<&str>| {
            expand(c, Some(Path::new("/o p/b")), "b", f.map(Path::new), Path::new("/pr"))
        };
        if !cfg!(windows) {
            // Yer tutucuların 0.5 ve öncesindeki Türkçe adları da geçerlidir.
            for c in [
                "{program} {file} {name} {folder} {project} ${X}",
                "{program} {dosya} {ad} {klasor} {proje} ${X}",
            ] {
                assert_eq!(
                    e(c, Some("/a b/c'd.x")).unwrap(),
                    r"'/o p/b' '/a b/c'\''d.x' 'c'\''d' '/a b' /pr ${X}"
                );
            }
        }
        assert_eq!(e("{file}", None), None);
        assert_eq!(e("make", None).unwrap(), "make");
    }
}
