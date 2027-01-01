<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · **Deutsch** · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Ein Code-Editor für das Terminal, der sich mit Maus und Tastatur bedienen lässt. Er vereint Tabs, Git, Vorschauen, Debugger, Sprachserver und ein eingebautes Terminal in einer einzigen Datei ohne Abhängigkeiten.

*Yontmak* ist Türkisch und bedeutet, Stein oder Holz in Form zu hauen.

![Yont: Dateibaum, Minimap und eingebautes Terminal](../../assets/screenshots/en-main.png)

## Installation

| System | Download | Schritte |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Entpacken, dann `install -Dm755 yont ~/.local/bin/yont` ausführen |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | In einen Ordner entpacken, `.\yont.exe` im Windows Terminal starten |
| **macOS** (experimentell) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Entpacken, `xattr -d com.apple.quarantine yont` ausführen, `yont` in einen Ordner im PATH verschieben |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | In Termux entpacken und `install -m755 yont $PREFIX/bin/yont` ausführen |

**Arch Linux:** Das Paketrezept liegt in diesem Repository; installiert und entfernt wird mit pacman.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Zum Aktualisieren im Ordner `git pull` und `makepkg -si` ausführen, zum Entfernen `sudo pacman -R yont-bin`.

**Desktop (Linux):** Das pacman-Paket richtet Starter, KDE-Kontextmenü und Tab-Vervollständigung ein. Sonst geschieht das beim ersten Start aus `~/.local/bin` oder `~/.cargo/bin`; `yont --setup` erneuert, `yont --setup-remove` entfernt sie. Für zsh `~/.local/share/zsh/site-functions` zu `fpath` hinzufügen. Eine im Dateimanager geöffnete Datei wird als Tab im offenen Einzeldatei-Fenster geöffnet.

**Aus dem Quellcode:** mit Rust 1.92 oder neuer `cargo install --git https://github.com/YousefHUT/yont`.

**Windows und macOS:** Die Pakete sind nicht signiert, das System kann warnen. Vergleiche die Prüfsumme mit [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). Auf diesen beiden Systemen werden Versionen nur durch automatische Builds und Tests geprüft; Android wurde in Termux auch von Hand ausprobiert.

## Verwendung

```bash
yont                    # Startbildschirm: Sitzungen und letzte Ordner
yont .                  # aktuellen Ordner öffnen
yont project1 project2  # Ordner als Arbeitsbereiche öffnen
yont src/main.rs:42     # Datei in Zeile 42 öffnen
yont -c                 # letztes Fenster wieder öffnen
yont -s work            # Sitzung „work“ öffnen
```

| Taste | Aktion |
|---|---|
| `Alt+M` | Menü |
| `Ctrl+E` | Alle Befehle |
| `Ctrl+P` | Datei suchen |
| `Alt+F` | Projekt durchsuchen |
| `Alt+T` | Terminal |
| `F4` | Vorschau: halb, ganz, aus |
| `F5` | Ausführen / stoppen |
| `Ctrl+F5` | Debuggen starten |
| `F9` | Haltepunkt setzen / entfernen |
| `F6` | Zwischen Bereichen wechseln |
| `Ctrl+B` | Seitenleiste ein- / ausblenden |
| `Alt+Y` | Einstellungen |
| `F1` | Alle Tastenkürzel |
| `Shift+F1` | Kurznotizen zu dieser Datei |

Die Tastenkürzel orientieren sich am Editor micro und lassen sich in den Einstellungen ändern (**Datei → Einstellungen → Tastenkombinationen**, `Alt+Y`).

## Screenshots

![Debuggen: Variablen, Aufrufliste und Haltepunkte](../../assets/screenshots/en-debug.png)

![Assembler: Register, Stack und schrittweise Ausführung eines RISC-V-Programms](../../assets/screenshots/en-asm.png)

![Kurznotizen: die Register des Prozessors auf einer Seite](../../assets/screenshots/en-notes.png)

| Commits und Diffs | Markdown-Vorschau |
|---|---|
| ![Commits und Diffs](../../assets/screenshots/en-git.png) | ![Markdown-Vorschau](../../assets/screenshots/en-markdown.png) |
| **Startoptionen** | **Programminfos** |
| ![Startoptionen](../../assets/screenshots/en-run.png) | ![Programminfos](../../assets/screenshots/en-hex.png) |
| **Designs** | **Hohe Fenster** |
| ![Designs](../../assets/screenshots/en-theme.png) | ![Hohe Fenster](../../assets/screenshots/en-tall.png) |

## Funktionen

- **Editor:** 221 Syntaxen, mehrere Cursor, automatische Einrückung und Klammern, Suchen und Ersetzen, Projektsuche, Einrückung pro Datei, Minimap. Ungespeicherter Text wird nach einem Absturz wiederhergestellt.
- **Vim-Tasten:** **Ansicht → Vim-Tasten** aktiviert die Modi Normal, Insert und Visual mit Operatoren, Textobjekten, Registern, `.`, `/` und Befehlen wie `:w` und `:%s`. Standardmäßig aus; keine Makros und keine Blockauswahl.
- **Git:** Status, Diff, einzelne Abschnitte vormerken, Commit, Branches, Pull und Push.
- **Sitzungen:** **Datei → Sitzung speichern** merkt sich Arbeitsbereiche, Bereiche und Tabs unter einem Namen und hält sie beim Arbeiten aktuell. **Datei → Sitzung öffnen** (`Alt+L`) wechselt zwischen ihnen. Die Liste legt auch Sitzungen an, benennt sie um (`F2`) und löscht sie. **Datei → Leere Sitzung öffnen** lässt die aktuelle Sitzung unverändert und beginnt ein Fenster ohne Namen, das du später speichern kannst.
- **SSH:** **Datei → Mit SSH verbinden** listet die Server aus `~/.ssh/config`; du kannst auch `benutzer@server` eingeben. Für jeden Server wählst du die Arbeitsweise. **Ordner einbinden** (braucht `sshfs`) installiert dort nichts: Dateien, Suche, Git, Terminal und `F5` arbeiten auf dem Server. **Yont dort ausführen** kopiert eine Datei auf den Server; Vervollständigung und Debugging laufen ebenfalls dort, und es bleibt offen, wenn die Verbindung abbricht. Die Anmeldung macht das `ssh` des Systems, Yont sieht dein Passwort nie. In der Serverliste ändert `F2` die Art der Verbindung, `Entf` vergisst den Server.
- **Docker:** **Werkzeuge → Docker** zeigt Container, Images, Volumes, Netzwerke und Compose-Projekte mit Ports, CPU und Speicher. Schaltflächen starten, stoppen, erstellen neu, zeigen Logs oder öffnen eine Shell; Tippen filtert. In Compose-Dateien und Dockerfiles steht neben der Zeile eine **▶**-Schaltfläche. Das geht auch mit Podman und in einem SSH-Arbeitsbereich mit dem Docker auf dem Server. **Werkzeuge → Ports** zeigt, welches Programm welchen Port benutzt, und kann es stoppen.
- **Projekt-Panel:** Dateien verschiebst du durch Ziehen, mit `Ctrl` werden sie kopiert; auch `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` und `F2` funktionieren dort. `Ctrl+Klick` und `Shift+↑↓` wählen mehrere Dateien, `Ctrl+Z` macht die letzte Aktion rückgängig, `/` filtert. Ungespeicherte Dateien, Fehler und Git-Status stehen neben dem Namen.
- **Einstellungen und Werkzeuge:** `Alt+Y` öffnet ein durchsuchbares Einstellungsfenster samt Tastenkürzeln; Änderungen gelten sofort. **Werkzeuge → Textwerkzeuge** formatiert JSON und wandelt Base64, URLs, Hashes, Schreibweisen, Zahlen und Daten in der Auswahl um.
- **Ausführen:** `F5` oder **▶** findet das Projekt der offenen Datei und zeigt, was sich starten lässt: Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker oder die Datei selbst. Die Auswahl wird pro Projekt gemerkt; eigene Befehle und Programmpfade sind möglich. Der Pfeil daneben (`Shift+F5`) öffnet die übrigen Optionen.
- **Debuggen:** Klicke auf eine Zeilennummer oder drücke `F9` für einen Haltepunkt und starte mit `Ctrl+F5`. Hält das Programm an, siehst du Variablen und Aufrufliste; `F5` setzt fort, `F10` führt die nächste Zeile aus, `F11` springt in den Aufruf. Funktioniert mit Python (debugpy), Go, C, C++ und Rust (gdb 14 oder lldb-dap), JavaScript und TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) sowie GDScript in Godot.
- **Kurznotizen:** `Shift+F1` öffnet eine Bildschirmseite zur Sprache, zum Prozessor oder zur Bibliothek der offenen Datei: Register und Aufrufregeln, Formate, häufige Funktionen und welche Version was gebracht hat. Das Wort am Cursor ist ausgewählt, Tippen filtert, `Enter` kopiert. Zeilen, die deine Projektversion nicht kennt, sind blass. Notizen sind Markdown-Dateien, die du ändern und ergänzen kannst. Es gibt sie in allen neun Sprachen der Oberfläche. **Datei → Designs, Sprachen und Notizen** listet deine auf; löschst du eine geänderte, kommt das Original zurück.
- **Assembler:** NASM-, FASM- und GNU-Syntax für x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x und SPARC. `F5` übersetzt und startet; Programme für andere Prozessoren sowie für Arduino Uno und ARM Cortex-M laufen in QEMU (Linux). Beim Debuggen gehst du Befehl für Befehl vor und siehst Register, Flags, Stack und Maschinencode. Der Prozessor wird aus der Datei erkannt; ein Klick in der Statusleiste ändert ihn.
- **Boards:** In PlatformIO-Projekten zeigt `Shift+F5` für jedes Board Bauen, Hochladen, Hochladen mit Monitor und Testen. **Serieller Monitor** in der Befehlsliste lässt dich Schnittstelle und Geschwindigkeit wählen, auch ohne Projekt.
- **Python:** Die Statusleiste zeigt Version und virtuelle Umgebung der offenen Datei. Ein Klick wählt eine installierte Version oder eine Umgebung im Projekt oder erstellt eine neue. Ausführen, neue Terminals und der Sprachserver verwenden die Auswahl.
- **Sprachpakete:** **Datei → Designs, Sprachen und Notizen** erstellt eine kleine TOML-Datei, die für jede Sprache, auch deine eigene, Hervorhebung, Kommentare, Einrückung, Sprachserver, Gliederungsregeln und Startbefehle ergänzt.
- **Gliederung und Commits:** `Alt+2` listet Definitionen oder Überschriften der offenen Datei. Ein Klick auf einen Commit zeigt Nachricht und geänderte Dateien; jede öffnet sich als farbiger Diff.
- **Binärdateien:** Programme und andere Nicht-Textdateien öffnen sich als Bytes, die du durchsuchen und überschreiben kannst. **Texte** listet enthaltene Zeichenketten; **Info** zeigt Architektur, Bibliotheken, Abschnitte und Symbole von ELF-, PE- und Mach-O-Dateien. **Ansicht → Als Hex öffnen** geht auch mit Textdateien.
- **Vorschau:** Markdown, HTML, CSV und JSON; Bilder in PNG, JPEG, GIF, WebP und BMP. `F4` teilt den Tab selbst, füllt ihn dann ganz und kehrt danach zum Text zurück.
- **Markdown:** Formatierung beim Tippen, anklickbare Aufgaben, `[[Links]]`, Tabellenausrichtung.
- **Sprachserver:** Vervollständigung und Fehler für Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, Assembler, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java und GDScript. Ein Klick auf den Sprachnamen in der Statusleiste installiert, startet neu oder entfernt einen Server. Die Server für Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig und Java installiert Yont selbst, für die anderen zeigt es den Weg. Eine Kopie im Projekt oder im System hat Vorrang. Ist drei Minuten keine passende Datei offen oder wird Yont zehn Minuten nicht benutzt, wird der Server beendet; der nächste Tastendruck startet ihn wieder (`server_sleep`). Die Vervollständigung für GDScript kommt aus deinem geöffneten Godot-Editor oder aus einem, den Yont ohne Fenster startet.
- **Java und Minecraft-Mods:** Projekte für Fabric, NeoForge und Forge bekommen eigene Startoptionen, je Loader eine. Eine gespeicherte Methode wirkt, ohne das Spiel zu schließen. Beim Debuggen kannst du auch im Code von Minecraft Schritte ausführen und Haltepunkte setzen. `F12` folgt Klassennamen in `fabric.mod.json`, Mixin-Listen und Access-Dateien. Yont wählt ein JDK, mit dem das Gradle des Projekts läuft, und warnt vor Mixins, die in der Liste fehlen.
- **KI-Kompatibilität:** Kommandozeilenwerkzeuge wie `claude` und `opencode` laufen im eingebauten Terminal. Von anderen Programmen geänderte Zeilen werden markiert und lassen sich abschnittsweise zurücksetzen. Ungespeicherter Text wird nie überschrieben.
- **Kontextgraph:** zeigt, warum Dateien zusammenhängen. `Alt+B` kopiert eine Zusammenfassung der aktuellen Datei und ihrer Nachbarn. Vorhandene Ausgaben von [graphify](https://github.com/Graphify-Labs/graphify) werden gelesen.
- **Aussehen:** 28 Designs, eigene Designs als kleine TOML-Dateien (**Datei → Designs, Sprachen und Notizen**) und 9 Oberflächensprachen (**Ansicht → Sprache**). Hohe Fenster haben zwei Menüarten: Die Schaltfläche **Menü** unten öffnet die Panels unter dem Editor; mit **Ansicht → Vollbildmenü** öffnet sie der Knopf oben links im Vollbild. Beide schließen sich, wenn du einen Tab öffnest oder wechselst.

## Sicherheit und Datenschutz

- Yont hat keine Telemetrie und verbindet sich nur mit dem Netz, wenn du dem Herunterladen eines Debuggers oder Sprachservers zustimmst oder Online-Schemas für JSON und YAML einschaltest. Downloads haben feste Versionen und werden anhand ihrer Prüfsummen geprüft. Git und Programme im Terminal verbinden sich selbst.
- Sprachserver können Build-Skripte eines Projekts ausführen; deshalb fragt Yont einmal pro Ordner.
- `.env`- und Schlüsseldateien gelangen nie in den kopierten Kontext.
- Wiederherstellungskopien bleiben auf diesem Computer und sind nur für dich lesbar.
- **Datei → Privater Modus** oder `yont --private` schreibt weder Verlauf noch Sitzungen, Layouts oder Wiederherstellungskopien. Gespeicherte Dateien, heruntergeladene Werkzeuge und der Verlauf deiner Shell sind davon nicht betroffen. **Einstellungen → Datenschutz** löscht den Cache, den Verlauf, SSH-Server, die Einstellungen oder alles.

## Grenzen

- Die HTML-Vorschau ist einfach: Grundfarben und Layout, kein JavaScript oder komplexes CSS. Für die ganze Seite gibt es **Im Browser öffnen**.
- Gestrichelte Linien im Graphen sind Vermutungen anhand gleicher Namen.
- In ein laufendes Java-Programm gelangen nur Änderungen innerhalb vorhandener Methoden. Neue Methoden oder Felder und geänderte Mixins brauchen einen Neustart.
- Löscht die Rücktaste ganze Wörter, sendet dein Terminal einen alten Tastencode. Setze `legacy_backspace = true` in den Einstellungen.
- Diese Übersetzung wurde nicht von Muttersprachlern geprüft; Korrekturen an [`src/translations.tsv`](../../src/translations.tsv) sind willkommen.

## Entwicklung

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` startet das echte Programm in einem Terminal, sendet Tasten- und Mausereignisse und prüft das Ergebnis auf der Festplatte. Die Textverarbeitung liegt in `src/text`, die Oberfläche in `src/app`.

Für eine neue Sprache genügen eine Spalte in `src/translations.tsv` und eine Zeile in `ALL` in `src/lang.rs`. Ein Test meldet fehlende Texte.

## Lizenz

[MIT](../../LICENSE). Die Syntaxfarben stammen über [two-face](https://codeberg.org/CosmicHarper/two-face) aus dem Projekt bat.
