//! Seri monitör: takılı kapıyı ve hızı seçtirir, `pio device monitor`'ü terminalde açar.

use super::overlay::{Item, Kind as List, Overlay, Picker};
use super::{Act, App, Level};
use crate::run::{Env, quote};
use crate::{f, s, serial};
use std::path::Path;

impl App {
    /// Takılı kapıları arka planda bulup listeler.
    pub fn serial_menu(&mut self) {
        self.say(Level::Info, s!("Seri kapılar aranıyor…", "Looking for serial ports…"));
        self.job(
            || serial::ports(&Env::system()),
            |a, ports| {
                a.toast = None;
                let Some(mut ports) = ports else {
                    return a.say(
                        Level::Bad,
                        s!(
                            "PlatformIO kurulu değil. Kurmak için: pipx install platformio",
                            "PlatformIO is not installed. To install it: pipx install platformio"
                        ),
                    );
                };
                // Son kullanılan kapı başta durur.
                let last = a.state.serial.as_ref().map(|s| s.0.clone());
                ports.sort_by_key(|p| Some(&p.name) != last.as_ref());
                match ports.as_slice() {
                    [] => a.say(
                        Level::Info,
                        s!("Takılı bir kart bulunamadı", "No connected board was found"),
                    ),
                    [p] => a.serial_speed(p.name.clone()),
                    _ => {
                        let item = |p: &serial::Port| {
                            Item::new(
                                p.name.clone(),
                                p.about.clone(),
                                Act::SerialPort(p.name.clone()),
                            )
                        };
                        let title = s!("Seri kapı", "Serial port");
                        a.serial_list(title, ports.iter().map(item).collect());
                    }
                }
            },
        );
    }

    /// Seçim listesini açar; kullanıcı başka bir kutu açtıysa üstüne gelmez.
    fn serial_list(&mut self, title: &str, items: Vec<Item>) {
        if self.overlay.is_none() {
            let mut p = Picker::list(title, items);
            p.kind = List::List;
            self.overlay = Some(Overlay::Pick(p));
        }
    }

    /// Hızı sorar: projede yazan, sonra son kullanılan başta durur.
    pub fn serial_speed(&mut self, port: String) {
        let from = self.current_path().unwrap_or_else(|| self.root.join("x"));
        let ini = from.ancestors().map(|d| d.join("platformio.ini")).find(|p| p.is_file());
        let own = ini.and_then(|p| serial::speed(&std::fs::read_to_string(p).ok()?));
        let last = self.state.serial.as_ref().map(|s| s.1);
        let mut all: Vec<u32> = own.into_iter().chain(last).collect();
        all.extend(serial::SPEEDS);
        let mut seen = Vec::new();
        all.retain(|x| {
            !seen.contains(x) && {
                seen.push(*x);
                true
            }
        });
        let note = |x: u32| if Some(x) == own { "platformio.ini" } else { "" };
        let items = all
            .into_iter()
            .map(|x| Item::new(x.to_string(), note(x), Act::SerialOpen(port.clone(), x)))
            .collect();
        self.serial_list(&f!("{port} hızı", "Speed of {port}"; port), items);
    }

    /// Monitörü açar. Çalıştır'ın sekmesini kullanır; yükleme başlayınca kapanır ve kapı boşalır.
    pub fn serial_open(&mut self, port: String, speed: u32) {
        if let Some(group) = serial::denied(Path::new(&port)) {
            return self.say(
                Level::Bad,
                f!(
                    "{port} açılamıyor. Bir kez çalıştır: sudo usermod -aG {group} $USER, sonra oturumu kapatıp aç",
                    "Cannot open {port}. Run once: sudo usermod -aG {group} $USER, then log out and back in";
                    port, group
                ),
            );
        }
        let Some(pio) = Env::system().which("pio") else { return };
        let cmd = format!(
            "{} device monitor -p {} -b {speed}",
            quote(&pio.to_string_lossy()),
            quote(&port)
        );
        self.state.update(|s| s.serial = Some((port, speed)));
        let dir = self.root.clone();
        self.run_start(&cmd, &dir);
        self.focus = super::Focus::Terminal;
    }

    /// Yükleme komutuna eklenecek kapı: son seçilen, hâlâ takılıysa. Yoksa PlatformIO kendisi bulur.
    pub fn serial_target(&self) -> String {
        let port = self.state.serial.as_ref().map(|s| &s.0).filter(|p| Path::new(p).exists());
        port.map(|p| format!(" -p {}", quote(p))).unwrap_or_default()
    }
}
