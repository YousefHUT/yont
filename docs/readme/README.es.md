<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · **Español** · [Français](README.fr.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Un editor de código para la terminal que se maneja con ratón y teclado. Reúne pestañas, Git, vistas previas, depurador, servidores de lenguaje y una terminal integrada en un solo archivo sin dependencias.

*Yontmak* significa en turco tallar piedra o madera para darle forma.

![Yont: árbol de archivos, minimapa y terminal integrada](../../assets/screenshots/en-main.png)

## Instalación

| Sistema | Descarga | Pasos |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Extrae y ejecuta `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Extrae en una carpeta y ejecuta `.\yont.exe` en Windows Terminal |
| **macOS** (experimental) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Extrae, ejecuta `xattr -d com.apple.quarantine yont` y mueve `yont` a una carpeta del PATH |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | En Termux, extrae y ejecuta `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** La receta del paquete está en este repositorio; se instala y se quita con pacman.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Para actualizar, ejecuta `git pull` y `makepkg -si` en esa carpeta; para quitarlo, `sudo pacman -R yont-bin`.

**Escritorio (Linux):** el paquete de pacman añade el lanzador, el menú contextual de KDE y el autocompletado con Tab. En otras instalaciones se añaden al abrir Yont por primera vez desde `~/.local/bin` o `~/.cargo/bin`; `yont --setup` los renueva y `yont --setup-remove` los quita. En zsh, añade `~/.local/share/zsh/site-functions` a `fpath`. Un archivo abierto desde el gestor de archivos se añade como pestaña a la ventana de archivo único abierta.

**Desde el código fuente:** con Rust 1.92 o posterior, `cargo install --git https://github.com/YousefHUT/yont`.

**Windows y macOS:** los paquetes no están firmados y el sistema puede avisar. Compara la suma de tu descarga con [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). En estos dos sistemas las versiones solo se comprueban con compilaciones y pruebas automáticas; Android también se ha probado a mano en Termux.

## Uso

```bash
yont                    # pantalla de inicio: sesiones y carpetas recientes
yont .                  # abre la carpeta actual
yont project1 project2  # abre carpetas como espacios de trabajo
yont src/main.rs:42     # abre un archivo en la línea 42
yont -c                 # reabre la última ventana
yont -s work            # abre la sesión «work»
```

| Tecla | Acción |
|---|---|
| `Alt+M` | Menú |
| `Ctrl+E` | Todos los comandos |
| `Ctrl+P` | Buscar archivo |
| `Alt+F` | Buscar en el proyecto |
| `Alt+T` | Terminal |
| `F4` | Vista previa: mitad, completa, no |
| `F5` | Ejecutar / detener |
| `Ctrl+F5` | Iniciar la depuración |
| `F9` | Poner / quitar punto de interrupción |
| `F6` | Cambiar de zona |
| `Ctrl+B` | Mostrar / ocultar el panel lateral |
| `Alt+Y` | Ajustes |
| `F1` | Todos los atajos |
| `Shift+F1` | Notas rápidas de este archivo |

Los atajos siguen al editor micro y se cambian en los ajustes (**Archivo → Ajustes → Atajos**, `Alt+Y`).

## Capturas de pantalla

![Depuración: variables, pila de llamadas y puntos de interrupción](../../assets/screenshots/en-debug.png)

![Ensamblador: registros, pila y ejecución paso a paso de un programa RISC-V](../../assets/screenshots/en-asm.png)

![Notas rápidas: los registros del procesador en una pantalla](../../assets/screenshots/en-notes.png)

| Commits y diferencias | Vista previa de Markdown |
|---|---|
| ![Commits y diferencias](../../assets/screenshots/en-git.png) | ![Vista previa de Markdown](../../assets/screenshots/en-markdown.png) |
| **Opciones de ejecución** | **Información del programa** |
| ![Opciones de ejecución](../../assets/screenshots/en-run.png) | ![Información del programa](../../assets/screenshots/en-hex.png) |
| **Temas** | **Ventanas verticales** |
| ![Temas](../../assets/screenshots/en-theme.png) | ![Ventanas verticales](../../assets/screenshots/en-tall.png) |

## Funciones

- **Editor:** 221 sintaxis, varios cursores, sangría y paréntesis automáticos, buscar y reemplazar, búsqueda en el proyecto, sangría por archivo y minimapa. El texto sin guardar se recupera tras un fallo.
- **Teclas de Vim:** **Ver → Teclas de Vim** activa los modos Normal, Insert y Visual con operadores, objetos de texto, registros, `.`, `/` y comandos como `:w` y `:%s`. Desactivado por defecto; sin macros ni selección en bloque.
- **Git:** estado, diferencias, preparar fragmentos sueltos, commit, ramas, pull y push.
- **Sesiones:** **Archivo → Guardar sesión** guarda con un nombre los espacios de trabajo, paneles y pestañas, y los actualiza mientras trabajas. **Archivo → Abrir sesión** (`Alt+L`) cambia entre ellas. La lista también crea, renombra (`F2`) y elimina sesiones. **Archivo → Abrir una sesión vacía** deja la sesión actual como está y empieza una ventana sin nombre que puedes guardar después.
- **SSH:** **Archivo → Conectar con SSH** muestra los servidores de `~/.ssh/config`; también puedes escribir `usuario@servidor`. Para cada servidor eliges cómo trabajar. **Montar la carpeta** (necesita `sshfs`) no instala nada allí: archivos, búsqueda, Git, terminal y `F5` funcionan en el servidor. **Ejecutar Yont allí** copia un archivo al servidor; el autocompletado y la depuración también se ejecutan allí, y sigue abierto si se corta la conexión. El inicio de sesión lo hace el `ssh` del sistema: Yont nunca ve tu contraseña. En la lista de servidores, `F2` cambia el modo y `Supr` olvida el servidor.
- **Docker:** **Herramientas → Docker** muestra contenedores, imágenes, volúmenes, redes y proyectos de compose con sus puertos, CPU y memoria. Los botones inician, detienen, reconstruyen, muestran los registros o abren una shell; al escribir se filtra. En los archivos de compose y los Dockerfile hay un botón **▶** junto a la línea. También funciona con Podman y, en un espacio de trabajo SSH, con el Docker del servidor. **Herramientas → Puertos** muestra qué programa usa cada puerto y puede detenerlo.
- **Panel del proyecto:** arrastra archivos para moverlos, con `Ctrl` se copian; también funcionan `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` y `F2`. `Ctrl+clic` y `Shift+↑↓` seleccionan varios, `Ctrl+Z` deshace la última operación y `/` filtra. Junto al nombre se ven los archivos sin guardar, los errores y el estado de Git.
- **Ajustes y herramientas:** `Alt+Y` abre una ventana de ajustes con búsqueda, atajos incluidos; los cambios se aplican al instante. **Herramientas → Herramientas de texto** da formato a JSON y convierte Base64, URL, hashes, mayúsculas, números y fechas en la selección.
- **Ejecutar:** `F5` o **▶** encuentra el proyecto del archivo abierto y muestra lo que se puede ejecutar: Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker o el propio archivo. La elección se recuerda por proyecto; también puedes escribir tu comando o la ruta de la herramienta. La flecha de al lado (`Shift+F5`) abre las demás opciones.
- **Depuración:** pulsa un número de línea o `F9` para poner un punto de interrupción e inicia con `Ctrl+F5`. Cuando el programa se detiene ves sus variables y la pila de llamadas; `F5` continúa, `F10` ejecuta la línea siguiente y `F11` entra en la llamada. Funciona con Python (debugpy), Go, C, C++ y Rust (gdb 14 o lldb-dap), JavaScript y TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) y GDScript de Godot.
- **Notas rápidas:** `Shift+F1` abre un recordatorio de una pantalla para el lenguaje, procesador o biblioteca del archivo abierto: registros y reglas de llamada, formatos, funciones comunes y qué llegó en cada versión. La palabra bajo el cursor queda seleccionada, escribir filtra, `Enter` copia. Las líneas que no existen en la versión de tu proyecto aparecen atenuadas. Son archivos Markdown que puedes cambiar o añadir. Están en los nueve idiomas de la interfaz. **Archivo → Temas, lenguajes y notas** muestra las tuyas; al borrar una modificada vuelve la original.
- **Ensamblador:** sintaxis NASM, FASM y GNU para x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x y SPARC. `F5` ensambla y ejecuta; los programas para otros procesadores y para Arduino Uno y ARM Cortex-M se ejecutan en QEMU (Linux). Al depurar avanzas instrucción a instrucción y ves registros, indicadores, pila y código máquina. El procesador se reconoce en el archivo; haz clic en la barra de estado para cambiarlo.
- **Placas:** en proyectos PlatformIO, `Shift+F5` muestra compilar, subir, subir y monitorizar y probar para cada placa. **Monitor serie**, en la lista de comandos, permite elegir puerto y velocidad incluso sin proyecto.
- **Python:** la barra de estado muestra la versión y el entorno virtual del archivo abierto. Al pulsarla eliges una versión instalada o un entorno del proyecto, o creas uno nuevo. Ejecutar, las terminales nuevas y el servidor de lenguaje usan tu elección.
- **Paquetes de lenguaje:** **Archivo → Temas, lenguajes y notas** crea un pequeño archivo TOML que añade resaltado, comentarios, sangría, servidor de lenguaje, reglas de esquema y comandos para cualquier lenguaje, incluso el tuyo.
- **Esquema y commits:** `Alt+2` lista las definiciones o títulos del archivo abierto. Al pulsar un commit ves su mensaje y los archivos cambiados; cada uno se abre como diff en color.
- **Archivos binarios:** los programas y otros archivos que no son texto se abren como bytes que puedes buscar y sobrescribir. **Textos** lista las cadenas que contienen; **Info** muestra arquitectura, bibliotecas, secciones y símbolos de archivos ELF, PE y Mach-O. **Ver → Abrir como hex** hace lo mismo con archivos de texto.
- **Vista previa:** Markdown, HTML, CSV y JSON; imágenes PNG, JPEG, GIF, WebP y BMP. `F4` divide la propia pestaña, luego la ocupa entera y después vuelve al texto.
- **Markdown:** formato mientras escribes, casillas de tareas con clic, `[[enlaces]]`, alineación de tablas.
- **Servidores de lenguaje:** autocompletado y errores para Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, ensamblador, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java y GDScript. Haz clic en el nombre del lenguaje en la barra de estado para instalar, reiniciar o quitar un servidor. Yont instala los de Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig y Java y muestra cómo instalar los demás. Primero se usa la copia del proyecto o del sistema. Un servidor se cierra tras tres minutos sin archivos abiertos o diez sin usar Yont; la siguiente tecla lo inicia de nuevo (`server_sleep`). El autocompletado de GDScript viene de tu editor de Godot abierto o de uno que Yont ejecuta sin ventana.
- **Java y mods de Minecraft:** los proyectos de Fabric, NeoForge y Forge tienen sus propias opciones de ejecución, una por cargador. Un método guardado se aplica sin cerrar el juego. Al depurar puedes avanzar paso a paso y poner puntos de interrupción en el código de Minecraft. `F12` sigue los nombres de clase en `fabric.mod.json`, las listas de mixins y los archivos de acceso. Yont elige un JDK compatible con el Gradle del proyecto y avisa de los mixins que faltan en la lista.
- **Compatibilidad con IA:** herramientas de línea de comandos como `claude` y `opencode` funcionan en la terminal integrada. Las líneas cambiadas por otro programa se marcan y se pueden revertir por partes. Tu texto sin guardar nunca se sobrescribe.
- **Grafo de contexto:** muestra por qué se relacionan los archivos. `Alt+B` copia un resumen del archivo actual y sus vecinos. También lee la salida de [graphify](https://github.com/Graphify-Labs/graphify) si existe.
- **Aspecto:** 28 temas, tus propios temas como pequeños archivos TOML (**Archivo → Temas, lenguajes y notas**) y 9 idiomas (**Ver → Idioma**). Las ventanas verticales tienen dos tipos de menú: el botón **Menú** de abajo abre los paneles debajo del editor; con **Ver → Menú a pantalla completa** los abre el botón de arriba a la izquierda. Ambos se cierran al abrir o cambiar de pestaña.

## Seguridad y privacidad

- Yont no tiene telemetría y solo se conecta a la red si aceptas descargar un depurador o un servidor de autocompletado, o si activas los esquemas en línea de JSON y YAML. Las descargas tienen versión fija y se comprueban con su hash. Git y los programas de la terminal hacen sus propias conexiones.
- Los servidores de lenguaje pueden ejecutar scripts de compilación del proyecto, por eso se pregunta una vez por carpeta.
- Los archivos `.env` y de claves nunca se añaden al contexto copiado.
- Las copias de recuperación se quedan en este equipo y solo tú puedes leerlas.
- **Archivo → Modo privado** o `yont --private` no escribe historial, sesiones, diseños ni copias de recuperación. No afecta a los archivos que guardas, las herramientas descargadas ni el historial de tu shell. **Ajustes → Privacidad** elimina la caché, el historial, los servidores SSH, los ajustes o todo.

## Límites

- La vista previa de HTML es sencilla: colores y diseño básicos, sin JavaScript ni CSS avanzado. Para la página completa usa **Abrir en el navegador**.
- Las líneas discontinuas del grafo son suposiciones por nombres coincidentes.
- En un programa Java en marcha solo se aplican los cambios dentro de métodos existentes. Un método o campo nuevo, o un mixin modificado, requiere reiniciar.
- Si Retroceso borra palabras enteras, tu terminal envía un código antiguo. Pon `legacy_backspace = true` en los ajustes.
- Esta traducción no ha sido revisada por hablantes nativos; se agradecen correcciones en [`src/translations.tsv`](../../src/translations.tsv).

## Desarrollo

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` abre el programa real en una terminal, envía teclas y eventos de ratón y comprueba el resultado en el disco. El motor de texto está en `src/text` y la interfaz en `src/app`.

Para añadir un idioma, agrega una columna a `src/translations.tsv` y una línea a `ALL` en `src/lang.rs`. Una prueba avisa de los textos que falten.

## Licencia

[MIT](../../LICENSE). Los colores de sintaxis provienen del proyecto bat a través de [two-face](https://codeberg.org/CosmicHarper/two-face).
