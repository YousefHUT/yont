<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · **日本語**

ターミナルで動くコードエディターです。キーボードだけでなくマウスでも操作できます。タブ、Git、プレビュー、デバッガー、言語サーバー、内蔵ターミナルを、依存関係のない 1 つのファイルにまとめました。

*Yontmak* はトルコ語で「石や木を削って形づくる」という意味です。

![Yont: ファイルツリー、ミニマップ、内蔵ターミナル](../../assets/screenshots/en-main.png)

## インストール

| システム | ダウンロード | 手順 |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | 展開して `install -Dm755 yont ~/.local/bin/yont` を実行 |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | フォルダーに展開し、Windows Terminal で `.\yont.exe` を実行 |
| **macOS** (試験的) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | 展開して `xattr -d com.apple.quarantine yont` を実行し、`yont` を PATH のフォルダーへ移動 |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | Termux で展開し、`install -m755 yont $PREFIX/bin/yont` を実行 |

**Arch Linux:** パッケージのレシピはこのリポジトリにあり、pacman でインストールと削除ができます。

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

更新はそのフォルダーで `git pull` と `makepkg -si`、削除は `sudo pacman -R yont-bin` です。

**デスクトップ連携 (Linux):** pacman パッケージはランチャー、KDE の右クリックメニュー、Tab 補完を追加します。それ以外では、`~/.local/bin` か `~/.cargo/bin` から初めて起動したときに追加します。`yont --setup` で更新、`yont --setup-remove` で削除できます。zsh では `~/.local/share/zsh/site-functions` を `fpath` に加えてください。ファイルマネージャーから開いたファイルは、開いている単一ファイルウィンドウにタブとして追加されます。

**ソースから:** Rust 1.92 以降で `cargo install --git https://github.com/YousefHUT/yont` を実行します。

**Windows と macOS:** パッケージは署名されていないため、警告が出ることがあります。ダウンロードしたファイルを [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt) と照合してください。この 2 つのシステムでは、リリースは自動ビルドとテストでのみ確認しています。Android は Termux で実際に動作を確認しました。

## 使い方

```bash
yont                    # スタート画面: セッションと最近のフォルダー
yont .                  # 現在のフォルダーを開く
yont project1 project2  # フォルダーをワークスペースとして開く
yont src/main.rs:42     # ファイルの 42 行目を開く
yont -c                 # 最後のウィンドウを開き直す
yont -s work            # 「work」というセッションを開く
```

| キー | 操作 |
|---|---|
| `Alt+M` | メニュー |
| `Ctrl+E` | すべてのコマンド |
| `Ctrl+P` | ファイルを検索 |
| `Alt+F` | プロジェクトを検索 |
| `Alt+T` | ターミナル |
| `F4` | プレビュー: 半分、全体、なし |
| `F5` | 実行 / 停止 |
| `Ctrl+F5` | デバッグを開始 |
| `F9` | ブレークポイントを設定 / 解除 |
| `F6` | 領域を切り替え |
| `Ctrl+B` | サイドパネルを表示 / 非表示 |
| `Alt+Y` | 設定 |
| `F1` | すべてのショートカット |
| `Shift+F1` | このファイルの早見メモ |

ショートカットは micro エディターに準じ、設定で変更できます(**ファイル → 設定 → ショートカット**、`Alt+Y`)。

## スクリーンショット

![デバッグ:変数、コールスタック、ブレークポイント](../../assets/screenshots/en-debug.png)

![アセンブリ:レジスタ、スタック、RISC-V プログラムのステップ実行](../../assets/screenshots/en-asm.png)

![早見メモ:プロセッサのレジスタを 1 画面で](../../assets/screenshots/en-notes.png)

| コミットと差分 | Markdown プレビュー |
|---|---|
| ![コミットと差分](../../assets/screenshots/en-git.png) | ![Markdown プレビュー](../../assets/screenshots/en-markdown.png) |
| **実行の選択肢** | **プログラム情報** |
| ![実行の選択肢](../../assets/screenshots/en-run.png) | ![プログラム情報](../../assets/screenshots/en-hex.png) |
| **テーマ** | **縦長のウィンドウ** |
| ![テーマ](../../assets/screenshots/en-theme.png) | ![縦長のウィンドウ](../../assets/screenshots/en-tall.png) |

## 機能

- **エディター:** 221 種の構文、マルチカーソル、自動インデントと括弧、検索と置換、プロジェクト検索、ファイルごとのインデント、ミニマップ。クラッシュ後も未保存の文章を復元します。
- **Vim キー:** **表示 → Vim キー** で Normal、Insert、Visual モードを有効にします。オペレーター、テキストオブジェクト、レジスター、`.`、`/`、`:w` や `:%s` などのコマンドに対応。既定ではオフで、マクロと矩形選択はありません。
- **Git:** 状態、差分、ハンク単位のステージ、コミット、ブランチ、pull、push。
- **セッション:** **ファイル → セッションを保存** で、ワークスペース、ペイン、タブを名前付きで保存し、作業に合わせて更新します。**ファイル → セッションを開く**(`Alt+L`)で切り替えます。一覧ではセッションの作成、名前の変更(`F2`)、削除もできます。**ファイル → 空のセッションを開く** は現在のセッションをそのまま残し、後で保存できる名前なしのウィンドウを開きます。
- **SSH:** **ファイル → SSH で接続** で `~/.ssh/config` のサーバーを一覧します。`ユーザー@サーバー` と入力することもできます。作業方法はサーバーごとに選べます。**フォルダーをマウント**(`sshfs` が必要)はサーバーに何もインストールせず、ファイル、検索、Git、ターミナル、`F5` がサーバー上で動きます。**リモートで Yont を実行** はサーバーにファイルを 1 つコピーします。補完とデバッグもサーバー上で動き、接続が切れても開いたままです。サインインはシステムの `ssh` が行い、Yont がパスワードを見ることはありません。サーバー一覧では `F2` で方法を変更、`Delete` で登録を解除します。
- **Docker:** **ツール → Docker** でコンテナー、イメージ、ボリューム、ネットワーク、compose プロジェクトを、ポート・CPU・メモリとともに一覧します。ボタンで起動、停止、再ビルド、ログ表示、シェルの起動ができ、入力すると絞り込めます。compose ファイルと Dockerfile では行の横に **▶** ボタンが出ます。Podman でも動き、SSH ワークスペースではサーバー側の Docker を使います。**ツール → ポート** はどのプログラムがどのポートを使っているかを表示し、停止もできます。
- **プロジェクトパネル:** ファイルはドラッグで移動、`Ctrl` を押しながらでコピーします。`Ctrl+X`、`Ctrl+C`、`Ctrl+V`、`Ctrl+D`、`F2` も使えます。`Ctrl+クリック` と `Shift+↑↓` で複数選択、`Ctrl+Z` で直前の移動やコピーを取り消し、`/` で絞り込みます。未保存、エラー、Git の状態は名前の横に表示されます。
- **設定とツール:** `Alt+Y` で、ショートカットも含めて検索できる設定ウィンドウを開きます。変更はすぐに反映されます。**ツール → テキストツール** は、選択範囲の JSON を整形し、Base64、URL、ハッシュ、大文字と小文字、数値、日付を変換します。
- **実行:** `F5` または **▶** で、開いているファイルのプロジェクトを見つけ、実行できるものを一覧します: Cargo、Godot、npm、.NET、Gradle、Flutter、PlatformIO、ESP-IDF、ROS、CMake、Make、Docker、またはファイル自体。選択はプロジェクトごとに記憶され、独自のコマンドやツールのパスも入力できます。隣の矢印(`Shift+F5`)で他の選択肢を開きます。
- **デバッグ:** 行番号をクリックするか `F9` でブレークポイントを置き、`Ctrl+F5` で開始します。停止すると変数とコールスタックを確認でき、`F5` で続行、`F10` で次の行、`F11` で呼び出しの中へ進みます。Python(debugpy)、Go、C、C++、Rust(gdb 14 か lldb-dap)、JavaScript と TypeScript(js-debug)、C#(netcoredbg)、PHP(Xdebug)、Ruby(rdbg)、Zig(gdb)、Java(java-debug)、Godot の GDScript に対応しています。
- **早見メモ:** `Shift+F1` で、開いているファイルの言語、プロセッサ、ライブラリの要点を 1 画面で表示します。レジスタと呼び出し規約、書式、よく使う関数、どのバージョンで何が増えたかを確認できます。カーソル位置の単語が選択され、入力で絞り込み、`Enter` でコピーします。プロジェクトのバージョンにない行は薄く表示されます。メモは変更や追加ができる Markdown ファイルで、9 つの表示言語すべてに対応しています。**ファイル → テーマ、言語、メモ** で自分のメモを管理でき、変更したメモを削除すると元のメモに戻ります。
- **アセンブリ:** x86、ARM、RISC-V、MIPS、PowerPC、LoongArch、s390x、SPARC の NASM、FASM、GNU 構文に対応します。`F5` でアセンブルして実行し、他のプロセッサや Arduino Uno、ARM Cortex-M ボードのプログラムは QEMU で動きます(Linux)。デバッグでは 1 命令ずつ進み、レジスタ、フラグ、スタック、機械語を確認できます。プロセッサはファイルから判別され、ステータスバーのクリックで変更できます。
- **ボード:** PlatformIO プロジェクトでは `Shift+F5` がボードごとにビルド、書き込み、書き込みと監視、テストを一覧表示します。コマンド一覧の**シリアルモニター**では、プロジェクトがなくてもポートと速度を選べます。
- **Python:** ステータスバーに、開いているファイルのバージョンと仮想環境を表示します。クリックすると、インストール済みのバージョンやプロジェクト内の環境を選んだり、新しい環境を作成したりできます。実行、新しいターミナル、言語サーバーがその選択を使います。
- **言語パック:** **ファイル → テーマ、言語、メモ** で小さな TOML ファイルを作成し、自作の言語を含むあらゆる言語に、ハイライト、コメント、インデント、言語サーバー、アウトラインのルール、実行コマンドを追加できます。
- **アウトラインとコミット:** `Alt+2` で開いているファイルの定義や見出しを一覧します。コミットをクリックするとメッセージと変更ファイルが表示され、各ファイルは色付きの差分で開きます。
- **バイナリファイル:** プログラムなどテキスト以外のファイルはバイト列で開き、検索と上書きができます。**文字列** は中のテキストを一覧し、**情報** は ELF、PE、Mach-O のアーキテクチャ、ライブラリ、セクション、シンボルを表示します。**表示 → 16 進で開く** でテキストファイルも同様に開けます。
- **プレビュー:** Markdown、HTML、CSV、JSON と、PNG、JPEG、GIF、WebP、BMP 画像。`F4` を押すたびに、タブ内の半分、タブ全体、テキストのみに切り替わります。
- **Markdown:** 入力中の書式表示、クリックできるタスク、`[[リンク]]`、表の整列。
- **言語サーバー:** Rust、C、C++、Python、TypeScript、JavaScript、Go、Lua、C#、アセンブリ、Bash、HTML、CSS、JSON、YAML、PHP、Ruby、Zig、Java、GDScript の補完とエラー表示。ステータスバーの言語名をクリックすると、サーバーのインストール、再起動、削除ができます。Python、TypeScript、JavaScript、Bash、HTML、CSS、JSON、YAML、PHP、Ruby、Zig、Java のサーバーは Yont がインストールし、ほかは方法を表示します。プロジェクトやシステムにあるコピーを優先します。3 分間ファイルが開かれていないか、Yont を 10 分間操作しないとサーバーは終了し、次のキー入力で再び起動します(`server_sleep`)。GDScript の補完には、開いている Godot エディターか、Yont がウィンドウなしで起動したエディターを使います。
- **Java と Minecraft mod:** Fabric、NeoForge、Forge のプロジェクトでは、ローダーごとに実行項目が用意されます。保存したメソッドはゲームを閉じずに反映されます。デバッグ中は Minecraft 自体のコードにもステップインやブレークポイントを使えます。`F12` で `fabric.mod.json`、mixin の一覧、アクセス設定ファイルのクラス名を開きます。Yont はプロジェクトの Gradle が動く JDK を選び、一覧から漏れた mixin を知らせます。
- **AI との互換性:** `claude` や `opencode` などのコマンドラインツールを内蔵ターミナルで使えます。他のプログラムが変更した行には印が付き、部分ごとに元へ戻せます。未保存の文章は上書きされません。
- **コンテキストグラフ:** ファイル同士が関係する理由を表示します。`Alt+B` で現在のファイルと隣接ファイルの要約をコピーします。[graphify](https://github.com/Graphify-Labs/graphify) の出力があれば読み込みます。
- **外観:** 28 種のテーマ、小さな TOML ファイルで作る自分のテーマ(**ファイル → テーマ、言語、メモ**)、9 つの表示言語(**表示 → 言語**)。縦長のウィンドウには 2 種類のメニューがあります。下の **メニュー** ボタンはパネルをエディターの下に開きます。**表示 → 全画面メニュー** を選ぶと、左上のボタンで全画面に開きます。どちらもタブを開くか切り替えると閉じます。

## 安全性とプライバシー

- Yont にテレメトリーはなく、ネットワークに接続するのはデバッガーか補完サーバーのダウンロードに同意したとき、または JSON と YAML のオンラインスキーマを有効にしたときだけです。ダウンロードするバージョンは固定され、ハッシュで検証されます。Git とターミナル内のプログラムはそれぞれ接続します。
- 言語サーバーはプロジェクトのビルドスクリプトを実行することがあるため、フォルダーごとに一度確認します。
- `.env` と鍵ファイルは、コピーするコンテキストに含まれません。
- 未保存の文章の復元用コピーはこのコンピューターに保存され、本人だけが読めます。
- **ファイル → プライベートモード** または `yont --private` では、履歴、セッション、レイアウト、復元用コピーを書き込みません。保存したファイル、ダウンロードしたツール、シェル自身の履歴は対象外です。**設定 → プライバシー** でキャッシュ、履歴、SSH サーバー、設定、またはすべてを削除できます。

## 制限

- HTML プレビューは簡易的です。基本的な色と配置のみで、JavaScript や高度な CSS には対応しません。完全な表示には**ブラウザーで開く**を使ってください。
- グラフの破線は、名前の一致に基づく推測です。
- 実行中の Java プログラムに反映できるのは、既存のメソッド内の変更だけです。メソッドやフィールドの追加、mixin の変更には再起動が必要です。
- Backspace で単語ごと消える場合、ターミナルが古いキーコードを送っています。設定に `legacy_backspace = true` を追加してください。
- この翻訳は母語話者の確認を受けていません。[`src/translations.tsv`](../../src/translations.tsv) の修正を歓迎します。

## 開発

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` は実際のプログラムをターミナルで起動し、キーとマウスの操作を送り、ディスク上の結果を確認します。テキスト処理は `src/text`、画面は `src/app` にあります。

言語を追加するには、`src/translations.tsv` に列を、`src/lang.rs` の `ALL` に行を追加します。不足している文字列はテストが知らせます。

## ライセンス

[MIT](../../LICENSE)。構文の色は [two-face](https://codeberg.org/CosmicHarper/two-face) を通じて bat プロジェクトのファイルを使用しています。
