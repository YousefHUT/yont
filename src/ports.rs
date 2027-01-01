//! Dinlenen kapılar: hangi program hangi kapıda bekliyor.

use crate::remote::Link;
use std::collections::BTreeMap;
use std::process::Command;

/// Dinlenen bir kapı.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    /// Numarası.
    pub port: u16,
    /// Süreç kimliği; başka kullanıcının süreciyse bilinmez.
    pub pid: Option<u32>,
    /// Programın adı; bilinmiyorsa boş.
    pub name: String,
    /// Yalnızca bu bilgisayardan erişilir.
    pub local: bool,
}

/// Adres yalnızca bu bilgisayara açık.
fn loopback(a: &str) -> bool {
    a.starts_with("127.")
        || matches!(a, "::1" | "[::1]" | "localhost")
        || a.starts_with("::ffff:127.")
}

/// Aynı kapının IPv4 ve IPv6 satırlarını birleştirir.
fn merge(all: Vec<Port>) -> Vec<Port> {
    let mut m: BTreeMap<(u16, Option<u32>), Port> = BTreeMap::new();
    for p in all {
        m.entry((p.port, p.pid)).and_modify(|o| o.local &= p.local).or_insert(p);
    }
    m.into_values().collect()
}

/// Dinlenen TCP kapıları, numara sırasıyla. Uzak alanda oradakiler.
pub fn list(far: Option<&Link>) -> Result<Vec<Port>, String> {
    let run = |mut c: Command| {
        let o = c.output().map_err(|e| crate::document::io_text(&e))?;
        Ok::<_, String>(String::from_utf8_lossy(&o.stdout).into_owned())
    };
    if let Some(l) = far {
        return Ok(merge(parse_ss(&run(l.sh("ss -Hltnp 2>/dev/null || true"))?)));
    }
    #[cfg(target_os = "linux")]
    return Ok(merge(from_proc()));
    #[cfg(windows)]
    {
        let mut c = Command::new("netstat");
        c.args(["-ano", "-p", "TCP"]);
        let mut t = Command::new("tasklist");
        t.args(["/FO", "CSV", "/NH"]);
        Ok(merge(parse_netstat(&run(c)?, &run(t)?)))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let mut c = Command::new("lsof");
        c.args(["-nP", "-iTCP", "-sTCP:LISTEN", "-FpcnT"]);
        Ok(merge(parse_lsof(&run(c)?)))
    }
}

/// `ss -Hltnp` çıktısı.
fn parse_ss(t: &str) -> Vec<Port> {
    t.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let (addr, port) = w.get(3)?.rsplit_once(':')?;
            let who = l.split_once("users:((\"").map(|x| x.1);
            let name = who.and_then(|w| w.split('"').next()).unwrap_or("").to_string();
            let pid = who.and_then(|w| w.split_once("pid=")?.1.split(',').next()?.parse().ok());
            Some(Port { port: port.parse().ok()?, pid, name, local: loopback(addr) })
        })
        .collect()
}

/// Çekirdeğin soket tablosu ile süreçlerin açık dosyalarını eşler.
#[cfg(target_os = "linux")]
fn from_proc() -> Vec<Port> {
    use std::collections::HashMap;
    let mut all: HashMap<u64, (u16, bool)> = HashMap::new();
    for (file, six) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
        for l in std::fs::read_to_string(file).unwrap_or_default().lines().skip(1) {
            if let Some((ino, port, local)) = proc_line(l, six) {
                all.insert(ino, (port, local));
            }
        }
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        // Başka kullanıcının sürecinin dosyaları okunamaz; kapısı adsız listelenir.
        for f in std::fs::read_dir(e.path().join("fd")).into_iter().flatten().flatten() {
            let Ok(t) = std::fs::read_link(f.path()) else { continue };
            let t = t.to_string_lossy();
            let ino = t.strip_prefix("socket:[").and_then(|t| t.trim_end_matches(']').parse().ok());
            if let Some((port, local)) = ino.and_then(|i: u64| all.remove(&i)) {
                let name = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
                out.push(Port { port, pid: Some(pid), name: name.trim().into(), local });
            }
        }
    }
    out.extend(all.into_values().map(|(port, local)| Port {
        port,
        pid: None,
        name: String::new(),
        local,
    }));
    out
}

/// `/proc/net/tcp` satırı: dinleyen soketin dosya numarası, kapısı ve yerelliği.
#[cfg(target_os = "linux")]
fn proc_line(l: &str, six: bool) -> Option<(u64, u16, bool)> {
    let w: Vec<&str> = l.split_whitespace().collect();
    // `0A` dinleme durumudur.
    if *w.get(3)? != "0A" {
        return None;
    }
    let (addr, port) = w.get(1)?.split_once(':')?;
    // IPv4 adresi ters sıradadır: 127.0.0.1 → 0100007F. IPv6'da son parça `::1` için 01000000'dır.
    let local = if six {
        addr == "00000000000000000000000001000000"
            || addr.starts_with("0000000000000000FFFF0000") && addr.ends_with("7F")
    } else {
        addr.ends_with("7F")
    };
    Some((w.get(9)?.parse().ok()?, u16::from_str_radix(port, 16).ok()?, local))
}

/// `lsof -F` çıktısı: `p` süreç, `c` ad, `n` adres satırı.
#[cfg(any(test, not(any(target_os = "linux", windows))))]
fn parse_lsof(t: &str) -> Vec<Port> {
    let (mut pid, mut name, mut out) = (None, String::new(), Vec::new());
    for l in t.lines().filter(|l| l.len() > 1) {
        let (k, v) = l.split_at(1);
        match k {
            "p" => pid = v.parse().ok(),
            "c" => name = v.into(),
            "n" => {
                if let Some((a, p)) = v.rsplit_once(':')
                    && let Ok(port) = p.parse()
                {
                    out.push(Port { port, pid, name: name.clone(), local: loopback(a) });
                }
            }
            _ => {}
        }
    }
    out
}

/// Windows'un `netstat` ve `tasklist` çıktıları. Durum sözcüğü sistem diline göre değişir;
/// dinleyen satırın karşı adresi sıfırdır.
#[cfg(any(test, windows))]
fn parse_netstat(t: &str, tasks: &str) -> Vec<Port> {
    let names: BTreeMap<u32, String> = tasks
        .lines()
        .filter_map(|l| {
            let mut w = l.trim_matches('"').split("\",\"");
            let n = w.next()?.trim_end_matches(".exe").to_string();
            Some((w.next()?.parse().ok()?, n))
        })
        .collect();
    t.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let [_, own, other, .., pid] = w.as_slice() else { return None };
            if !matches!(*other, "0.0.0.0:0" | "[::]:0") {
                return None;
            }
            let (a, p) = own.rsplit_once(':')?;
            let pid: u32 = pid.parse().ok()?;
            let name = names.get(&pid).cloned().unwrap_or_default();
            Some(Port { port: p.parse().ok()?, pid: Some(pid), name, local: loopback(a) })
        })
        .collect()
}

/// Sürece kapanmasını söyler.
pub fn stop(pid: u32, far: Option<&Link>) -> Result<(), String> {
    let mut c = match far {
        Some(l) => l.sh(&format!("kill {pid}")),
        None if cfg!(windows) => {
            let mut c = Command::new("taskkill");
            c.args(["/PID", &pid.to_string(), "/T", "/F"]);
            c
        }
        None => {
            let mut c = Command::new("kill");
            c.arg(pid.to_string());
            c
        }
    };
    let o = c.output().map_err(|e| crate::document::io_text(&e))?;
    if o.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her sistemin çıktısı aynı biçime çevrilir.
    #[test]
    fn parses_every_system() {
        let p = |port, pid, name: &str, local| Port { port, pid, name: name.into(), local };
        let ss = "LISTEN 0 128 127.0.0.1:631 0.0.0.0:*\n\
                  LISTEN 0 511 0.0.0.0:3000 0.0.0.0:* users:((\"node\",pid=42,fd=20))\n\
                  LISTEN 0 511 [::]:3000 [::]:* users:((\"node\",pid=42,fd=21))\n";
        assert_eq!(merge(parse_ss(ss)), [p(631, None, "", true), p(3000, Some(42), "node", false)]);
        let lsof = "p7\ncpostgres\nf5\nn127.0.0.1:5432\nn[::1]:5432\np9\ncnode\nn*:80\n";
        assert_eq!(
            merge(parse_lsof(lsof)),
            [p(80, Some(9), "node", false), p(5432, Some(7), "postgres", true)]
        );
        let net = "  Proto  Yerel Adres  Yabancı Adres  Durum  PID\n  TCP    0.0.0.0:135   0.0.0.0:0   DİNLİYOR   4\n  TCP    [::1]:5000   [::]:0   LISTENING   8\n  TCP   10.0.0.1:99   1.2.3.4:443   ESTABLISHED  8\n";
        let tasks = "\"System\",\"4\",\"Services\",\"0\",\"1 K\"\n\"node.exe\",\"8\",\"Console\",\"1\",\"2 K\"\n";
        assert_eq!(
            merge(parse_netstat(net, tasks)),
            [p(135, Some(4), "System", false), p(5000, Some(8), "node", true)]
        );
    }

    /// Bu sürecin açtığı kapı, kendi kimliğiyle bulunur.
    #[cfg(target_os = "linux")]
    #[test]
    fn finds_own_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let n = l.local_addr().unwrap().port();
        let me = std::process::id();
        let all = list(None).unwrap();
        let p = all.iter().find(|p| p.port == n).expect("kapı");
        assert!(p.pid == Some(me) && p.local && !p.name.is_empty());
    }
}
