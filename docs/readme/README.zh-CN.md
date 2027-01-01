<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · **简体中文** · [日本語](README.ja.md)

一款在终端中运行的代码编辑器,鼠标和键盘都能使用。它把标签页、Git、预览、调试器、语言服务器和内置终端集成在一个没有依赖的文件中。

*Yontmak* 是土耳其语,意为雕琢石头或木材。

![Yont:文件树、小地图和内置终端](../../assets/screenshots/en-main.png)

## 安装

| 系统 | 下载 | 步骤 |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | 解压后运行 `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | 解压到文件夹,在 Windows Terminal 中运行 `.\yont.exe` |
| **macOS** (实验性) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | 解压后运行 `xattr -d com.apple.quarantine yont`,再将 `yont` 移到 PATH 中的文件夹 |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | 在 Termux 中解压并运行 `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** 软件包配方在本仓库中,可用 pacman 安装和卸载。

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

更新时在该文件夹中运行 `git pull` 和 `makepkg -si`;卸载运行 `sudo pacman -R yont-bin`。

**桌面集成(Linux):** pacman 软件包会添加应用启动器、KDE 右键菜单和 Tab 补全。其他安装方式在首次从 `~/.local/bin` 或 `~/.cargo/bin` 运行时添加;`yont --setup` 更新,`yont --setup-remove` 移除。使用 zsh 时,请将 `~/.local/share/zsh/site-functions` 加入 `fpath`。从文件管理器打开的文件会作为标签页加入已打开的单文件窗口。

**从源码安装:** 使用 Rust 1.92 或更高版本运行 `cargo install --git https://github.com/YousefHUT/yont`。

**Windows 和 macOS:** 软件包未签名,系统可能会发出警告。请用 [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt) 核对下载文件的校验和。在这两个系统上,发布版本仅通过自动构建和测试验证;Android 已在 Termux 中手动试用。

## 使用

```bash
yont                    # 起始页:会话和最近的文件夹
yont .                  # 打开当前文件夹
yont project1 project2  # 将多个文件夹作为工作区打开
yont src/main.rs:42     # 打开文件并跳到第 42 行
yont -c                 # 重新打开上次的窗口
yont -s work            # 打开名为“work”的会话
```

| 按键 | 操作 |
|---|---|
| `Alt+M` | 菜单 |
| `Ctrl+E` | 全部命令 |
| `Ctrl+P` | 查找文件 |
| `Alt+F` | 搜索项目 |
| `Alt+T` | 终端 |
| `F4` | 预览:半屏、全屏、关闭 |
| `F5` | 运行 / 停止 |
| `Ctrl+F5` | 开始调试 |
| `F9` | 添加 / 删除断点 |
| `F6` | 在区域间切换 |
| `Ctrl+B` | 显示 / 隐藏侧边栏 |
| `Alt+Y` | 设置 |
| `F1` | 全部快捷键 |
| `Shift+F1` | 此文件的速查笔记 |

快捷键沿用 micro 编辑器,可在设置中更改(**文件 → 设置 → 快捷键**,`Alt+Y`)。

## 截图

![调试:变量、调用堆栈和断点](../../assets/screenshots/en-debug.png)

![汇编:寄存器、栈与 RISC-V 程序的单步执行](../../assets/screenshots/en-asm.png)

![速查笔记:一屏显示处理器寄存器](../../assets/screenshots/en-notes.png)

| 提交与差异 | Markdown 预览 |
|---|---|
| ![提交与差异](../../assets/screenshots/en-git.png) | ![Markdown 预览](../../assets/screenshots/en-markdown.png) |
| **运行选项** | **程序信息** |
| ![运行选项](../../assets/screenshots/en-run.png) | ![程序信息](../../assets/screenshots/en-hex.png) |
| **主题** | **竖向窗口** |
| ![主题](../../assets/screenshots/en-theme.png) | ![竖向窗口](../../assets/screenshots/en-tall.png) |

## 功能

- **编辑器:** 221 种语法、多光标、自动缩进和括号、查找替换、项目搜索、按文件设置缩进、小地图。崩溃后可恢复未保存的文本。
- **Vim 按键:** **视图 → Vim 按键** 启用 Normal、Insert 和 Visual 模式,支持操作符、文本对象、寄存器、`.`、`/` 以及 `:w`、`:%s` 等命令。默认关闭;不支持宏和块选择。
- **Git:** 状态、差异、按块暂存、提交、分支、pull 和 push。
- **会话:** **文件 → 保存会话** 用一个名称保存工作区、窗格和标签页,并在工作时自动更新。**文件 → 打开会话**(`Alt+L`)可在会话间切换。列表中还可以新建、重命名(`F2`)和删除会话。**文件 → 打开空会话** 保留当前会话不变,并打开一个可稍后保存的未命名窗口。
- **SSH:** **文件 → 通过 SSH 连接** 列出 `~/.ssh/config` 中的服务器,也可以输入 `用户@服务器`。您可以为每台服务器选择工作方式。**挂载文件夹**(需要 `sshfs`)不会在服务器上安装任何东西:文件、搜索、Git、终端和 `F5` 都在服务器上运行。**在远程运行 Yont** 会向服务器复制一个文件;补全和调试也在那里运行,连接断开时它会保持打开。登录由系统的 `ssh` 完成,Yont 不会看到您的密码。在服务器列表中,`F2` 更改方式,`Delete` 忘记服务器。
- **Docker:** **工具 → Docker** 列出容器、镜像、卷、网络和 compose 项目,并显示端口、CPU 和内存。按钮可启动、停止、重新构建、查看日志或打开 Shell;直接输入即可筛选。compose 文件和 Dockerfile 的行旁有 **▶** 按钮。同样支持 Podman;在 SSH 工作区中使用服务器上的 Docker。**工具 → 端口** 显示哪个程序占用哪个端口,并可停止它。
- **项目面板:** 拖动文件即可移动,按住 `Ctrl` 则复制;`Ctrl+X`、`Ctrl+C`、`Ctrl+V`、`Ctrl+D` 和 `F2` 同样可用。`Ctrl+单击` 和 `Shift+↑↓` 选择多个文件,`Ctrl+Z` 撤销上次移动或复制,`/` 筛选。未保存的文件、错误和 Git 状态显示在名称旁。
- **设置与工具:** `Alt+Y` 打开可搜索的设置窗口,包含快捷键,更改立即生效。**工具 → 文本工具** 可格式化选区中的 JSON,并转换 Base64、URL、哈希、大小写、数字和日期。
- **运行:** `F5` 或 **▶** 会找到当前文件所属的项目并列出可运行的内容:Cargo、Godot、npm、.NET、Gradle、Flutter、PlatformIO、ESP-IDF、ROS、CMake、Make、Docker 或文件本身。选择会按项目记住,也可以输入自己的命令或工具路径。旁边的箭头(`Shift+F5`)可打开其他选项。
- **调试:** 点击行号或按 `F9` 设置断点,再按 `Ctrl+F5` 启动。程序停下时可查看变量和调用堆栈;`F5` 继续,`F10` 执行下一行,`F11` 进入调用。支持 Python(debugpy)、Go、C、C++ 和 Rust(gdb 14 或 lldb-dap)、JavaScript 和 TypeScript(js-debug)、C#(netcoredbg)、PHP(Xdebug)、Ruby(rdbg)、Zig(gdb)、Java(java-debug)以及 Godot 的 GDScript。
- **速查笔记:** `Shift+F1` 为当前文件的语言、处理器或库打开一屏速查:寄存器与调用约定、格式、常用函数,以及各版本新增的内容。光标处的词会被选中,输入即可筛选,`Enter` 复制。项目版本中没有的行会变暗。笔记是可修改、可添加的 Markdown 文件,提供全部九种界面语言。**文件 → 主题、语言和笔记** 列出您的笔记;删除改过的笔记即可恢复原版。
- **汇编:** 支持 x86、ARM、RISC-V、MIPS、PowerPC、LoongArch、s390x 和 SPARC 的 NASM、FASM 与 GNU 语法。`F5` 汇编并运行;其他处理器以及 Arduino Uno、ARM Cortex-M 开发板的程序在 QEMU 中运行(Linux)。调试时可逐条指令执行,并查看寄存器、标志位、栈和机器码。处理器从文件中识别,点击状态栏即可更改。
- **开发板:** 在 PlatformIO 项目中,`Shift+F5` 为每块开发板列出构建、上传、上传并监视以及测试。命令列表中的**串口监视器**可在没有项目时选择串口和速率。
- **Python:** 状态栏显示当前文件的版本和虚拟环境。点击可选择已安装的版本或项目中的环境,也可新建环境。运行、新终端和语言服务器都会使用你的选择。
- **语言包:** **文件 → 主题、语言和笔记** 会创建一个小型 TOML 文件,可为任何语言(包括您自己的语言)添加高亮、注释、缩进、语言服务器、大纲规则和运行命令。
- **大纲与提交:** `Alt+2` 列出当前文件的定义或标题。点击提交会显示其信息和更改的文件,每个文件以彩色差异打开。
- **二进制文件:** 程序和其他非文本文件以字节形式打开,可搜索和覆盖。**字符串** 列出其中的文本;**信息** 显示 ELF、PE 和 Mach-O 文件的架构、库、节和符号。**视图 → 以十六进制打开** 也可用于文本文件。
- **预览:** Markdown、HTML、CSV 和 JSON;PNG、JPEG、GIF、WebP 和 BMP 图片。按 `F4` 依次切换:标签页内对半显示、占满标签页、仅文本。
- **Markdown:** 边写边显示格式、可点击的任务框、`[[链接]]`、表格对齐。
- **语言服务器:** 为 Rust、C、C++、Python、TypeScript、JavaScript、Go、Lua、C#、汇编、Bash、HTML、CSS、JSON、YAML、PHP、Ruby、Zig、Java 和 GDScript 提供补全与错误提示。点击状态栏中的语言名称即可安装、重启或移除服务器。Python、TypeScript、JavaScript、Bash、HTML、CSS、JSON、YAML、PHP、Ruby、Zig 和 Java 的服务器由 Yont 安装,其他的会显示安装方法。优先使用项目或系统中的副本。三分钟内没有打开相关文件,或十分钟未操作 Yont 时,服务器会关闭;再次按键时会重新启动(`server_sleep`)。GDScript 的补全来自您已打开的 Godot 编辑器,或由 Yont 无窗口启动的编辑器。
- **Java 与 Minecraft 模组:** Fabric、NeoForge 和 Forge 项目按加载器分别提供运行选项。保存的方法无需关闭游戏即可生效。调试时还可以单步进入 Minecraft 自身的代码并设置断点。`F12` 可打开 `fabric.mod.json`、mixin 列表和访问权限文件中的类名。Yont 会选择项目的 Gradle 能够运行的 JDK,并提示未列入列表的 mixin。
- **AI 兼容性:** `claude`、`opencode` 等命令行工具可在内置终端中运行。其他程序修改的行会被标记,并可逐块还原。未保存的文本不会被覆盖。
- **上下文关系图:** 显示文件之间为何相关。`Alt+B` 复制当前文件及其相邻文件的摘要。如有 [graphify](https://github.com/Graphify-Labs/graphify) 输出,也会读取。
- **外观:** 28 种主题、用小型 TOML 文件制作的自定义主题(**文件 → 主题、语言和笔记**),以及 9 种界面语言(**视图 → 语言**)。竖向窗口有两种菜单:底部的 **菜单** 按钮在编辑器下方打开面板;启用 **视图 → 全屏菜单** 后,由左上角的按钮全屏打开。打开或切换标签页时两者都会自动关闭。

## 安全与隐私

- Yont 没有遥测,只有在您同意下载调试器或补全服务器,或为 JSON 和 YAML 开启在线架构时才会联网。下载的版本是固定的,并会校验哈希。Git 和终端中的程序自行建立连接。
- 语言服务器可能运行项目中的构建脚本,因此每个文件夹会询问一次。
- `.env` 和密钥文件不会加入复制的上下文。
- 未保存文本的恢复副本保存在本机,只有你能读取。
- **文件 → 隐私模式** 或 `yont --private` 不会写入历史、会话、布局和恢复副本。您保存的文件、下载的工具以及 Shell 自身的历史不受影响。**设置 → 隐私** 可删除缓存、历史、SSH 服务器、设置或全部内容。

## 限制

- HTML 预览较简单:仅支持基本颜色和布局,不支持 JavaScript 和高级 CSS。查看完整页面请使用**在浏览器中打开**。
- 关系图中的虚线是根据名称匹配作出的推测。
- 正在运行的 Java 程序只接受现有方法内部的更改。新增方法或字段以及修改 mixin 需要重新启动。
- 如果 Backspace 会删除整个单词,说明终端发送的是旧按键码。请在设置中写入 `legacy_backspace = true`。
- 此翻译未经母语者审校,欢迎修正 [`src/translations.tsv`](../../src/translations.tsv)。

## 开发

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` 会在终端中启动真实程序,发送按键和鼠标事件,并检查磁盘上的结果。文本引擎位于 `src/text`,界面位于 `src/app`。

要添加语言,请在 `src/translations.tsv` 中加一列,并在 `src/lang.rs` 的 `ALL` 中加一行。测试会报告缺失的文本。

## 许可证

[MIT](../../LICENSE)。语法颜色通过 [two-face](https://codeberg.org/CosmicHarper/two-face) 使用 bat 项目的语法和主题文件。
