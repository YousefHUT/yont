<p align="center"><img src="assets/yont.svg" alt="Yont" width="120"></p>

# Yont

**English** · [Türkçe](docs/readme/README.tr.md) · [Deutsch](docs/readme/README.de.md) · [Español](docs/readme/README.es.md) · [Français](docs/readme/README.fr.md) · [Português (Brasil)](docs/readme/README.pt-BR.md) · [Русский](docs/readme/README.ru.md) · [简体中文](docs/readme/README.zh-CN.md) · [日本語](docs/readme/README.ja.md)

A code editor that runs in your terminal and works with the mouse as well as the keyboard. It brings tabs, Git, previews, a debugger, language servers and an embedded terminal together in a single file with no dependencies.

*Yontmak* is Turkish for carving stone or wood into shape.

![Yont: file tree, minimap and embedded terminal](assets/screenshots/en-main.png)

## Installation

| System | Download | Steps |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Extract, then run `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Extract to a folder, run `.\yont.exe` in Windows Terminal |
| **macOS** (experimental) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Extract, run `xattr -d com.apple.quarantine yont`, move `yont` to a folder in your PATH |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | In Termux, extract and run `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** The package recipe is in this repository, so pacman installs and removes it.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

To update, run `git pull` and `makepkg -si` in that folder. To remove it, run `sudo pacman -R yont-bin`.

**Desktop (Linux):** the pacman package adds the app launcher, the KDE right-click menu and Tab completion. Other installs add them when you first run Yont from `~/.local/bin` or `~/.cargo/bin`; `yont --setup` refreshes them and `yont --setup-remove` removes them. For zsh, add `~/.local/share/zsh/site-functions` to `fpath`. A file opened from the file manager joins the open single-file window as a tab.

**From source:** with Rust 1.92 or newer, run `cargo install --git https://github.com/YousefHUT/yont`.

**Windows and macOS:** the packages are not signed, so the system may warn you. Compare the checksum of your download with [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). On these two systems, releases are checked only by automated builds and tests; Android has also been tried by hand in Termux.

## Usage

```bash
yont                    # start screen: sessions and recent folders
yont .                  # open the current folder
yont project1 project2  # open folders as workspaces
yont src/main.rs:42     # open a file at line 42
yont -c                 # reopen the last window
yont -s work            # open the session named "work"
```

| Key | Action |
|---|---|
| `Alt+M` | Menu |
| `Ctrl+E` | All commands |
| `Ctrl+P` | Find file |
| `Alt+F` | Search project |
| `Alt+T` | Terminal |
| `F4` | Preview: half, full, off |
| `F5` | Run / stop |
| `Ctrl+F5` | Start debugging |
| `F9` | Set / clear a breakpoint |
| `F6` | Move between areas |
| `Ctrl+B` | Show / hide the side panel |
| `Alt+Y` | Settings |
| `F1` | All shortcuts |
| `Shift+F1` | Quick notes for this file |

Shortcuts follow the micro editor and can be changed in the settings (**File → Settings → Shortcuts**, `Alt+Y`).

## Screenshots

![Debugging: variables, call stack and breakpoints](assets/screenshots/en-debug.png)

![Assembly: registers, stack and stepping through a RISC-V program](assets/screenshots/en-asm.png)

![Quick notes: registers of the processor in one screen](assets/screenshots/en-notes.png)

| Commits and diffs | Markdown preview |
|---|---|
| ![Commits and diffs](assets/screenshots/en-git.png) | ![Markdown preview](assets/screenshots/en-markdown.png) |
| **Run options** | **Program info** |
| ![Run options](assets/screenshots/en-run.png) | ![Program info](assets/screenshots/en-hex.png) |
| **Themes** | **Tall windows** |
| ![Themes](assets/screenshots/en-theme.png) | ![Tall windows](assets/screenshots/en-tall.png) |

## Features

- **Editor:** 221 syntaxes, multiple cursors, automatic indentation and brackets, find and replace, project search, per-file indentation, a minimap. Unsaved text is restored after a crash.
- **Vim keys:** **View → Vim keys** turns on Normal, Insert and Visual modes with operators, text objects, registers, `.`, `/` and commands such as `:w` and `:%s`. Off by default; no macros or block selection.
- **Git:** status, diff, staging single hunks, commit, branches, pull and push.
- **Sessions:** **File → Save session** keeps your workspaces, panes and tabs under a name and updates them as you work. **File → Open session** (`Alt+L`) switches between them. The list also creates, renames (`F2`) and deletes sessions. **File → Open an empty session** leaves the current one as it is and starts an unnamed window you can save later.
- **SSH:** **File → Connect with SSH** lists the servers in `~/.ssh/config`; you can also type `user@server`. For each server you choose how to work. **Mount the folder** (needs `sshfs`) installs nothing there: files, search, Git, terminal and `F5` work on the server. **Run Yont there** copies one file to the server; completion and debugging run there too, and it stays open if the connection drops. The system's `ssh` signs in, so Yont never sees your password. In the server list `F2` changes the way and `Delete` forgets the server.
- **Docker:** **Tools → Docker** lists containers, images, volumes, networks and compose projects with their ports, CPU and memory. Buttons start, stop, rebuild, show logs or open a shell; typing filters. Compose files and Dockerfiles get a **▶** button next to the line. It also works with Podman and, in an SSH workspace, with the Docker on the server. **Tools → Ports** shows which program uses which port and can stop it.
- **Project panel:** drag files to move them, hold `Ctrl` to copy; `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` and `F2` work there too. `Ctrl+click` and `Shift+↑↓` select several files, `Ctrl+Z` undoes the last move or copy, `/` filters. Unsaved files, errors and Git state show next to the name.
- **Settings and tools:** `Alt+Y` opens a searchable settings window, shortcuts included; every change applies at once. **Tools → Text tools** formats JSON and converts Base64, URLs, hashes, letter case, numbers and dates in the selection.
- **Run:** `F5` or **▶** finds the project of the open file and lists what can be run: Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker or the file itself. Your choice is remembered per project; you can type your own command or the path of a tool. The arrow next to it (`Shift+F5`) opens the other options.
- **Debugging:** click a line number or press `F9` to set a breakpoint, then start with `Ctrl+F5`. When the program stops you see its variables and call stack; `F5` continues, `F10` runs the next line, `F11` steps into a call. Works with Python (debugpy), Go, C, C++ and Rust (gdb 14 or lldb-dap), JavaScript and TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) and Godot's GDScript.
- **Quick notes:** `Shift+F1` opens a one-screen reminder for the language, processor or library of the open file: registers and call rules, formats, common functions, and what came in which version. The word under the cursor is selected, typing filters, `Enter` copies. Lines your project's version does not have are dimmed. Notes are Markdown files you can change or add. They come in all nine interface languages. **File → Themes, languages and notes** lists yours; deleting a changed note brings back the original.
- **Assembly:** NASM, FASM and GNU syntax for x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x and SPARC. `F5` assembles and runs; programs for other processors and for Arduino Uno and ARM Cortex-M boards run in QEMU (Linux). While debugging you step one instruction at a time and see registers, flags, the stack and machine code. The processor is recognized from the file; click it in the status bar to change it.
- **Boards:** in PlatformIO projects `Shift+F5` lists build, upload, upload and monitor, and test for every board. **Serial monitor** in the command list lets you pick a port and speed, even without a project.
- **Python:** the status bar shows the version and virtual environment of the open file. Click it to choose an installed version, select an environment in the project or create a new one. Run, new terminals and the language server use your choice.
- **Language packs:** **File → Themes, languages and notes** creates a small TOML file that adds highlighting, comments, indentation, a language server, outline rules and run commands for any language, including your own.
- **Outline and commits:** `Alt+2` lists the definitions or headings of the open file. Clicking a commit shows its message and changed files; each file opens as a colored diff.
- **Binary files:** programs and other non-text files open as bytes that you can search and overwrite. **Strings** lists the text inside; **Info** shows architecture, libraries, sections and symbols of ELF, PE and Mach-O files. **View → Open as hex** does the same for text files.
- **Previews:** Markdown, HTML, CSV and JSON; PNG, JPEG, GIF, WebP and BMP images. `F4` splits the tab itself, then fills it, then returns to the text.
- **Markdown:** formatting while you type, clickable task boxes, `[[links]]`, table alignment.
- **Language servers:** completion and errors for Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, assembly, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java and GDScript. Click the language name in the status bar to install, restart or remove a server. Yont installs the servers for Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig and Java itself and shows how to install the others. A copy inside the project or on your system is used first. A server closes when none of its files has been open for three minutes, or when Yont has not been touched for ten; the next key starts it again (`server_sleep`). GDScript completion comes from your open Godot editor, or from one Yont runs without a window.
- **Java and Minecraft mods:** Fabric, NeoForge and Forge projects get their own run options, one per loader. A saved method applies without closing the game. While debugging you can step into and set breakpoints in Minecraft's own code. `F12` follows class names in `fabric.mod.json`, mixin lists and access files. Yont picks a JDK that the project's Gradle can run on and warns about mixins missing from the list.
- **AI compatibility:** command-line tools such as `claude` and `opencode` run in the embedded terminal. Lines changed by any other program are marked and can be reverted piece by piece. Your unsaved text is never overwritten.
- **Context graph:** shows why files are related. `Alt+B` copies a summary of the current file and its neighbors. [graphify](https://github.com/Graphify-Labs/graphify) output is read when present.
- **Look:** 28 themes, your own themes as small TOML files (**File → Themes, languages and notes**) and 9 interface languages (**View → Language**). Tall windows have two menu types: a **Menu** button at the bottom that opens the panels below the editor, or **View → Full-screen menu**, opened from the top left. Both close when you open or switch a tab.

## Security and privacy

- Yont has no telemetry and connects to the network only when you agree to download a debugger or a completion server, or turn on online schemas for JSON and YAML. Downloads have fixed versions and are checked against their hashes. Git and the programs in the terminal make their own connections.
- Language servers can run build scripts from a project, so Yont asks once per folder.
- `.env` and key files are never added to the copied context.
- Recovery copies of unsaved text stay on this computer, readable only by you.
- **File → Private mode** or `yont --private` opens Yont without writing history, sessions, layouts or recovery copies. Files you save, downloaded tools and your shell's own history are not affected. **Settings → Privacy** deletes the cache, the history, SSH servers, the settings or everything.

## Limits

- The HTML preview is simple: basic colors and layout, no JavaScript or advanced CSS. Use **Open in browser** for the full page.
- Dashed lines in the graph are guesses based on matching names.
- While a Java program runs, only changes inside existing methods apply. A new method or field, or a changed mixin, needs a restart.
- If Backspace deletes whole words, your terminal sends an old key code. Set `legacy_backspace = true` in the settings.
- Turkish and English are maintained by the author. The other translations have not been reviewed by native speakers; corrections to [`src/translations.tsv`](src/translations.tsv) are welcome.

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` starts the real program in a terminal, sends keys and mouse events, and checks the result on disk. The text engine is in `src/text` and the interface in `src/app`; Git, terminal, graph and language servers are independent modules.

To add an interface language, add a column to `src/translations.tsv` and a line to `ALL` in `src/lang.rs`. A test reports missing texts.

## License

[MIT](LICENSE). Syntax colors come from the bat project's syntax and theme files through [two-face](https://codeberg.org/CosmicHarper/two-face).
