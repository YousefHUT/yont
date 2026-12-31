//! PlatformIO: kart ortamları, takılı seri kapılar ve kapı izni. Arayüzü bilmez.

use crate::run::Env;
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

/// Sık kullanılan seri hızlar.
pub const SPEEDS: &[u32] =
    &[9600, 115_200, 19_200, 38_400, 57_600, 74_880, 230_400, 460_800, 921_600, 1_000_000];

/// Takılı bir seri kapı.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    /// Adresi, ör. `/dev/ttyUSB0` ya da `COM3`.
    pub name: String,
    /// Aygıtın kendini tanıttığı ad.
    pub about: String,
}

/// `platformio.ini` içindeki kart ortamlarının adları.
pub fn environments(ini: &str) -> Vec<String> {
    let name =
        |l: &str| Some(l.trim().strip_prefix("[env:")?.split(']').next()?.trim().to_string());
    ini.lines().filter_map(name).filter(|n| !n.is_empty()).collect()
}

/// `platformio.ini` içinde yazan monitör hızı.
pub fn speed(ini: &str) -> Option<u32> {
    let value = |l: &str| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "monitor_speed").then(|| v.split(';').next()?.trim().parse().ok())?
    };
    ini.lines().find_map(value)
}

/// `pio device list --json-output` yanıtındaki gerçek aygıtlar.
fn parse(text: &str) -> Vec<Port> {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    v.as_array()
        .into_iter()
        .flatten()
        // Linux, takılı olmayan otuz kadar eski kapıyı da sayar; onların kimliği yoktur.
        .filter(|p| p["hwid"].as_str().is_some_and(|h| h != "n/a"))
        .map(|p| Port { name: text(&p["port"]), about: text(&p["description"]).replace("n/a", "") })
        .collect()
}

/// Takılı seri kapılar; `pio` yoksa `None`.
pub fn ports(env: &Env) -> Option<Vec<Port>> {
    let mut c = Command::new(env.which("pio")?);
    let o = c
        .args(["device", "list", "--serial", "--json-output"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(parse(&String::from_utf8_lossy(&o.stdout)))
}

/// Kapı açılamıyorsa kullanıcının eklenmesi gereken grup; izin varsa ya da bilinmiyorsa `None`.
#[cfg(unix)]
pub fn denied(port: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let gid = port.metadata().ok()?.gid().to_string();
    let c = std::ffi::CString::new(port.as_os_str().as_bytes()).ok()?;
    // SAFETY: geçerli, sıfırla biten bir yol verilir; yalnızca izin sorulur.
    if unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0 {
        return None;
    }
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let name = groups.lines().find_map(|l| {
        let w: Vec<&str> = l.split(':').collect();
        (w.get(2) == Some(&gid.as_str())).then(|| w[0].to_string())
    });
    Some(name.unwrap_or(gid))
}

/// Windows'ta kapılar gruplarla korunmaz.
#[cfg(not(unix))]
pub fn denied(_port: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ortamlar, hız ve kapı listesi okunur.
    #[test]
    fn reads_platformio() {
        let ini = "[platformio]\ndefault_envs = uno\n[env:uno]\nboard = uno\nmonitor_speed = 115200 ; hız\n[env:esp32]\n";
        assert_eq!(environments(ini), ["uno", "esp32"]);
        assert_eq!((speed(ini), speed("[env:a]\n")), (Some(115_200), None));
        let list = r#"[{"port": "/dev/ttyS0", "description": "n/a", "hwid": "n/a"},
            {"port": "/dev/ttyUSB0", "description": "CP2102", "hwid": "USB VID:PID=10C4:EA60"}]"#;
        assert_eq!(parse(list), [Port { name: "/dev/ttyUSB0".into(), about: "CP2102".into() }]);
        assert!(parse("bozuk").is_empty());
    }

    /// Okunup yazılamayan kapıda grubun adı söylenir.
    #[cfg(target_os = "linux")]
    #[test]
    fn port_permission() {
        assert_eq!(denied(Path::new("/dev/null")), None);
        // SAFETY: yalnızca kullanıcının kimliğini okur.
        if unsafe { libc::geteuid() } != 0 {
            // Dağıtıma göre dosyanın grubu değişir.
            let group = denied(Path::new("/etc/shadow"));
            assert!(group.as_deref().is_some_and(|g| ["root", "shadow"].contains(&g)), "{group:?}");
        }
    }
}
