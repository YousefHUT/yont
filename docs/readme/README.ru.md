<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · **Русский** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Редактор кода для терминала, которым можно управлять и мышью, и клавиатурой. Вкладки, Git, предпросмотр, языковые серверы и встроенный терминал собраны в одном файле без зависимостей.

*Yontmak* по-турецки значит «обтёсывать камень или дерево».

![Yont: дерево файлов, миникарта и встроенный терминал](../../assets/screenshot.png)

## Установка

| Система | Загрузка | Шаги |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Распакуйте и выполните `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Распакуйте в папку и запустите `.\yont.exe` в Windows Terminal |
| **macOS** (экспериментально) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Распакуйте, выполните `xattr -d com.apple.quarantine yont`, переместите `yont` в папку из PATH |
| **Android / Termux** (экспериментально) | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | В Termux распакуйте и выполните `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** Рецепт пакета лежит в этом репозитории; установка и удаление — через pacman.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Для обновления выполните в этой папке `git pull` и `makepkg -si`, для удаления — `sudo pacman -R yont-bin`.

**Из исходников:** с Rust 1.92 или новее — `cargo install --git https://github.com/YousefHUT/yont`.

**Windows и macOS:** пакеты не подписаны, система может предупредить. Сверьте контрольную сумму с [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). На этих системах и на Android выпуски проверяются только автоматической сборкой и тестами.

## Использование

```bash
yont                    # открыть текущую папку
yont project1 project2  # открыть папки как рабочие области
yont src/main.rs:42     # открыть файл на строке 42
```

| Клавиша | Действие |
|---|---|
| `Alt+M` | Меню |
| `Ctrl+E` | Все команды |
| `Ctrl+P` | Найти файл |
| `Alt+F` | Поиск по проекту |
| `Alt+T` | Терминал |
| `F5` | Просмотр |
| `F6` | Переключение между областями |
| `Ctrl+B` | Показать / скрыть боковую панель |
| `F1` | Все сочетания клавиш |

Сочетания клавиш как в редакторе micro; их можно изменить в файле настроек (**Файл → Открыть файл настроек**).

## Возможности

- **Редактор:** 221 синтаксис, несколько курсоров, автоматические отступы и скобки, поиск и замена, поиск по проекту, отступы для каждого файла, миникарта. Несохранённый текст восстанавливается после сбоя.
- **Git:** состояние, различия, подготовка отдельных фрагментов, коммит, ветки, pull и push.
- **Просмотр:** Markdown, HTML, CSV и JSON; изображения PNG, JPEG, GIF, WebP и BMP.
- **Markdown:** оформление во время набора, флажки задач по щелчку, `[[ссылки]]`, выравнивание таблиц.
- **Языковые серверы:** автодополнение и ошибки через rust-analyzer, clangd, pyright, typescript-language-server, gopls и lua-language-server, если они установлены.
- **Совместимость с ИИ:** консольные инструменты вроде `claude` и `opencode` работают во встроенном терминале. Строки, изменённые другой программой, помечаются, и их можно вернуть по частям. Несохранённый текст никогда не перезаписывается.
- **Граф контекста:** показывает, почему файлы связаны. `Alt+B` копирует сводку текущего файла и его соседей. Если есть вывод [graphify](https://github.com/Graphify-Labs/graphify), он тоже читается.
- **Внешний вид:** 14 тем и 9 языков интерфейса (**Вид → Язык**). В узком или высоком окне раскладка становится похожей на телефонную, с нижней панелью.

## Безопасность и приватность

- Yont не выходит в сеть и не собирает телеметрию. Git и программы в терминале подключаются сами.
- Языковые серверы могут запускать сценарии сборки проекта, поэтому Yont один раз спрашивает разрешение для каждой папки.
- Файлы `.env` и ключи никогда не попадают в копируемый контекст.
- Копии для восстановления хранятся на этом компьютере и доступны только вам.

## Ограничения

- Просмотр HTML простой: основные цвета и разметка, без JavaScript и сложного CSS. Для полной страницы есть кнопка **Открыть в браузере**.
- Пунктирные линии графа — предположения по совпадению имён.
- Отладчика и системы расширений нет.
- Если Backspace удаляет целые слова, терминал отправляет старый код клавиши. Добавьте в настройки `legacy_backspace = true`.
- Этот перевод не проверялся носителями языка; исправления в [`src/translations.tsv`](../../src/translations.tsv) приветствуются.

## Разработка

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` запускает настоящую программу в терминале, отправляет нажатия и события мыши и проверяет результат на диске. Текстовый движок находится в `src/text`, интерфейс — в `src/app`.

Чтобы добавить язык, добавьте столбец в `src/translations.tsv` и строку в `ALL` в `src/lang.rs`. О недостающих текстах сообщит тест.

## Лицензия

[MIT](../../LICENSE). Цвета синтаксиса взяты из проекта bat через [two-face](https://codeberg.org/CosmicHarper/two-face).
