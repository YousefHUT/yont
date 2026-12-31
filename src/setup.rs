//! Masaüstüyle bütünleşme: başlat kısayolu, simge, KDE sağ tık menüsü ve kabuk tamamlamaları.
//!
//! Paket yöneticisiyle kurulumda bunlar paketten gelir. Tek dosya ya da cargo ile kurulumda yont ilk açılışta
//! eksik olanları kullanıcının klasörüne yazar; `--setup` yeniler, `--setup-remove` kaldırır.

use crate::config::{self, State};
use std::path::{Path, PathBuf};

/// Uygulama menüsü kaydının şablonu.
const DESKTOP: &str = include_str!("../assets/yont.desktop");
/// KDE sağ tık menüsü kaydının şablonu.
const MENU: &str = include_str!("../assets/yont-servicemenu.desktop");
/// yont'un yazdığı kayıtları tanıtan satır.
const MARK: &str = "X-Yont-Setup=true";
/// Yeni bir parça eklenince artar; ilk açılış denetimi bir kez daha çalışır.
const VERSION: u32 = 3;

/// Kurulumun yazdığı bir dosya.
struct Part {
    /// Veri klasörüne göre yol.
    path: &'static str,
    /// Dosyanın içeriği.
    data: Vec<u8>,
    /// KDE, kullanıcı klasöründeki sağ tık menüsünü yalnızca çalıştırılabilirse gösterir.
    #[cfg_attr(not(unix), allow(dead_code))]
    exec: bool,
}

/// `.desktop` dosyasında program yolu; boşluk ve özel karakter tırnak ister.
fn quoted(exe: &Path) -> String {
    let s = exe.to_string_lossy();
    if s.chars().all(|c| c.is_alphanumeric() || "/._-+".contains(c)) {
        return s.into_owned();
    }
    let s: String = s
        .chars()
        .flat_map(|c| {
            let esc = if "\"`$\\".contains(c) { "\\\\" } else { "" };
            esc.chars().chain([c])
        })
        .collect();
    format!("\"{}\"", s.replace('%', "%%"))
}

/// Kurulacak dosyalar; komutlar bu yont'un yolunu gösterir.
fn parts(exe: &Path) -> Vec<Part> {
    let own = |s: &str| {
        s.replace("Exec=yont ", &format!("Exec={} ", quoted(exe))).replacen(
            "[Desktop Entry]\n",
            &format!("[Desktop Entry]\n{MARK}\n"),
            1,
        )
    };
    let p = |path, text: &str| Part { path, data: text.into(), exec: false };
    let png = |path, data: &[u8]| Part { path, data: data.into(), exec: false };
    vec![
        p("applications/yont.desktop", &own(DESKTOP)),
        p("icons/hicolor/scalable/apps/yont.svg", include_str!("../assets/yont.svg")),
        // Başka programların yazdığı eksik `index.theme` SVG klasörünü gizleyebilir; PNG'ler o zaman da bulunur.
        png("icons/hicolor/48x48/apps/yont.png", include_bytes!("../assets/icons/48.png")),
        png("icons/hicolor/64x64/apps/yont.png", include_bytes!("../assets/icons/64.png")),
        png("icons/hicolor/128x128/apps/yont.png", include_bytes!("../assets/icons/128.png")),
        png("icons/hicolor/256x256/apps/yont.png", include_bytes!("../assets/icons/256.png")),
        Part { exec: true, ..p("kio/servicemenus/yont.desktop", &own(MENU)) },
        p("fish/vendor_completions.d/yont.fish", include_str!("../assets/completions/yont.fish")),
        p("bash-completion/completions/yont", include_str!("../assets/completions/yont.bash")),
        p("zsh/site-functions/_yont", include_str!("../assets/completions/_yont")),
    ]
}

/// Kullanıcının uygulama verileri klasörü.
fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| config::home().join(".local/share"))
}

/// Paketle gelmiş parça ikinci kez yazılmaz.
fn system(path: &str) -> bool {
    ["/usr/share", "/usr/local/share"].iter().any(|d| Path::new(d).join(path).exists())
}

/// Kurulumun ne kadarını yazacağı.
#[derive(Clone, Copy, PartialEq)]
enum Write {
    /// Hepsini; kullanıcının kendi eklediği dosya `.backup` adıyla saklanır.
    All,
    /// Eksikleri ve yont'un eski sürümünün yazdıklarını.
    Missing,
    /// Yalnızca yont'un yazmış olduğu, içeriği eskiyenleri. Silinmiş parça geri gelmez.
    Update,
}

/// Parçaları yazar, yazılanları döndürür.
fn write(data: &Path, exe: &Path, how: Write) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in parts(exe) {
        let to = data.join(p.path);
        let old = std::fs::read(&to);
        let mine = old.as_ref().is_ok_and(|o| ours(&p, o));
        let skip = match how {
            Write::All => false,
            Write::Missing => to.exists() && !mine,
            Write::Update => !mine,
        };
        if skip || old.as_ref().is_ok_and(|o| *o == p.data) {
            continue;
        }
        if old.is_ok() && !mine {
            let mut name = to.clone().into_os_string();
            name.push(".backup");
            std::fs::rename(&to, name)?;
        }
        config::write_atomic(&to, &p.data)?;
        #[cfg(unix)]
        if p.exec {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))?;
        }
        out.push(to);
    }
    Ok(out)
}

/// Dosyayı yont yazmış; kullanıcının kendi dosyasına dokunulmaz.
fn ours(p: &Part, data: &[u8]) -> bool {
    data == p.data || String::from_utf8_lossy(data).contains(MARK)
}

/// yont'un yazdığı dosyaları siler, silinenleri döndürür.
fn erase(data: &Path, exe: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in parts(exe) {
        let to = data.join(p.path);
        if std::fs::read(&to).is_ok_and(|d| ours(&p, &d)) {
            std::fs::remove_file(&to)?;
            out.push(to);
        }
    }
    Ok(out)
}

/// Masaüstüne yeni dosyaları duyurur; araçlardan biri yoksa sorun değildir.
fn refresh(data: &Path) {
    let run = |cmd: &str, args: &[&str]| {
        let _ = std::process::Command::new(cmd)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    };
    run("update-desktop-database", &[&data.join("applications").to_string_lossy()]);
    // GTK eski önbelleği, KDE bulunamayan simgeyi hatırlar.
    if let Ok(d) = std::fs::File::open(data.join("icons/hicolor")) {
        let _ = d.set_modified(std::time::SystemTime::now());
    }
    let signal = ["--session", "--type=signal", "/KIconLoader"];
    let icons = [&signal[..], &["org.kde.KIconLoader.iconChanged", "int32:0"]].concat();
    run("dbus-send", &icons);
}

/// Menü kaydı bu sistemde destekleniyor.
pub fn supported() -> bool {
    cfg!(all(unix, not(any(target_os = "macos", target_os = "android"))))
}

/// Program paketle kurulmuşsa bütün parçalar sistemdedir.
pub fn packaged() -> bool {
    system("applications/yont.desktop") && system("kio/servicemenus/yont.desktop")
}

/// Menü kayıtlarını ekler, yazılanları döndürür.
pub fn install() -> std::io::Result<Vec<PathBuf>> {
    let (data, exe) = (data_dir(), std::env::current_exe()?);
    let v = write(&data, &exe, Write::All)?;
    refresh(&data);
    State::load().update(|s| s.setup = VERSION);
    Ok(v)
}

/// Menü kayıtlarını kaldırır, silinenleri döndürür.
pub fn remove() -> std::io::Result<Vec<PathBuf>> {
    let (data, exe) = (data_dir(), std::env::current_exe()?);
    let v = erase(&data, &exe)?;
    refresh(&data);
    // Kaldıran kullanıcıya ilk açılışta yeniden eklenmez.
    State::load().update(|s| s.setup = VERSION);
    Ok(v)
}

/// Kurulu yont ilk kez açılınca eksik parçaları ekler; bir şey eklediyse `true`.
pub fn first_run() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let home = config::home();
    // Derleme klasöründen ya da taşınabilir kullanılan yont masaüstüne dokunmaz.
    let installed = [home.join(".cargo/bin"), home.join(".local/bin"), "/usr/local/bin".into()];
    if !supported()
        || std::env::var_os("YONT_HOME").is_some()
        || !exe.parent().is_some_and(|d| installed.iter().any(|i| i == d))
        || State::load().setup >= VERSION
        || packaged()
    {
        return false;
    }
    let data = data_dir();
    // Daha önce kurulmuşsa yalnızca eski kayıtlar yenilenir ve kullanıcıya bir şey söylenmez.
    let first = State::load().setup == 0;
    let done = write(&data, &exe, if first { Write::Missing } else { Write::Update });
    State::load().update(|s| s.setup = VERSION);
    refresh(&data);
    first && done.is_ok_and(|v| !v.is_empty())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Menü kaydı eklenir; kullanıcının dosyası ne ezilir ne silinir.
    #[test]
    fn installs_keeps_removes() {
        let d = tempfile::tempdir().unwrap();
        let (data, exe) = (d.path(), Path::new("/ev/iki söz/yont"));
        let app = data.join("applications/yont.desktop");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::write(&app, "[Desktop Entry]\nExec=elle\n").unwrap();
        // İlk açılış kullanıcının kendi dosyasına dokunmaz, eksikleri tamamlar.
        assert_eq!(write(data, exe, Write::Missing).unwrap().len(), 9);
        assert!(std::fs::read_to_string(&app).unwrap().contains("elle"));
        let menu = data.join("kio/servicemenus/yont.desktop");
        let text = std::fs::read_to_string(&menu).unwrap();
        assert!(text.contains("Exec=\"/ev/iki söz/yont\" %F"), "{text}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&menu).unwrap().permissions().mode() & 0o777, 0o755);
        // `--setup` yeniler, elle yazılanı yedekler; ikinci kez yapacak iş kalmaz.
        assert_eq!(write(data, exe, Write::All).unwrap(), std::slice::from_ref(&app));
        let old = data.join("applications/yont.desktop.backup");
        assert!(std::fs::read_to_string(&old).unwrap().contains("elle"));
        assert!(write(data, exe, Write::All).unwrap().is_empty());
        // Yeni sürüm eski kaydı yeniler; silinmiş parçayı geri getirmez, kullanıcınınkine dokunmaz.
        let now = std::fs::read_to_string(&app).unwrap();
        std::fs::write(&app, now.replace("Terminal=false", "Terminal=true")).unwrap();
        let gone = data.join("icons/hicolor/48x48/apps/yont.png");
        std::fs::remove_file(&gone).unwrap();
        assert_eq!(write(data, exe, Write::Update).unwrap(), std::slice::from_ref(&app));
        assert_eq!(std::fs::read_to_string(&app).unwrap(), now);
        assert!(!gone.exists());
        assert_eq!(write(data, exe, Write::Missing).unwrap(), std::slice::from_ref(&gone));
        // Program taşınınca kendi dosyaları yedeksiz yenilenir.
        assert_eq!(write(data, Path::new("/usr/local/bin/yont"), Write::All).unwrap().len(), 2);
        assert_eq!(erase(data, exe).unwrap().len(), 10);
        assert!(!app.exists() && old.exists());
    }
}
