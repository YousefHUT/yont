<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · **Français** · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Un éditeur de code pour le terminal, utilisable à la souris comme au clavier. Il réunit onglets, Git, aperçus, débogueur, serveurs de langage et terminal intégré dans un seul fichier sans dépendance.

*Yontmak* signifie en turc tailler la pierre ou le bois.

![Yont : arborescence, minicarte et terminal intégré](../../assets/screenshots/en-main.png)

## Installation

| Système | Téléchargement | Étapes |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Extraire puis lancer `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Extraire dans un dossier et lancer `.\yont.exe` dans Windows Terminal |
| **macOS** (expérimental) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Extraire, lancer `xattr -d com.apple.quarantine yont`, placer `yont` dans un dossier du PATH |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | Dans Termux, extraire puis lancer `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** La recette du paquet est dans ce dépôt ; pacman l'installe et le retire.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Pour mettre à jour, lancez `git pull` et `makepkg -si` dans ce dossier ; pour le retirer, `sudo pacman -R yont-bin`.

**Bureau (Linux) :** le paquet pacman ajoute le lanceur, le menu contextuel de KDE et la complétion par Tab. Sinon, Yont les ajoute à son premier lancement depuis `~/.local/bin` ou `~/.cargo/bin` ; `yont --setup` les renouvelle, `yont --setup-remove` les retire. Pour zsh, ajoutez `~/.local/share/zsh/site-functions` à `fpath`. Un fichier ouvert depuis le gestionnaire de fichiers rejoint, sous forme d'onglet, la fenêtre de fichier seul déjà ouverte.

**Depuis les sources :** avec Rust 1.92 ou plus récent, `cargo install --git https://github.com/YousefHUT/yont`.

**Windows et macOS :** les paquets ne sont pas signés, le système peut vous avertir. Comparez la somme de contrôle avec [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). Sur ces deux systèmes, les versions ne sont vérifiées que par des compilations et tests automatiques ; Android a aussi été essayé à la main dans Termux.

## Utilisation

```bash
yont                    # écran d'accueil : sessions et dossiers récents
yont .                  # ouvre le dossier courant
yont project1 project2  # ouvre des dossiers comme espaces de travail
yont src/main.rs:42     # ouvre un fichier à la ligne 42
yont -c                 # rouvre la dernière fenêtre
yont -s work            # ouvre la session « work »
```

| Touche | Action |
|---|---|
| `Alt+M` | Menu |
| `Ctrl+E` | Toutes les commandes |
| `Ctrl+P` | Chercher un fichier |
| `Alt+F` | Rechercher dans le projet |
| `Alt+T` | Terminal |
| `F4` | Aperçu : moitié, entier, non |
| `F5` | Exécuter / arrêter |
| `Ctrl+F5` | Lancer le débogage |
| `F9` | Ajouter / retirer un point d'arrêt |
| `F6` | Changer de zone |
| `Ctrl+B` | Afficher / masquer le panneau latéral |
| `Alt+Y` | Réglages |
| `F1` | Tous les raccourcis |
| `Shift+F1` | Notes rapides de ce fichier |

Les raccourcis suivent ceux de l'éditeur micro et se changent dans les réglages (**Fichier → Réglages → Raccourcis**, `Alt+Y`).

## Captures d'écran

![Débogage : variables, pile d'appels et points d'arrêt](../../assets/screenshots/en-debug.png)

![Assembleur : registres, pile et exécution pas à pas d'un programme RISC-V](../../assets/screenshots/en-asm.png)

![Notes rapides : les registres du processeur sur un écran](../../assets/screenshots/en-notes.png)

| Commits et différences | Aperçu Markdown |
|---|---|
| ![Commits et différences](../../assets/screenshots/en-git.png) | ![Aperçu Markdown](../../assets/screenshots/en-markdown.png) |
| **Options d'exécution** | **Informations du programme** |
| ![Options d'exécution](../../assets/screenshots/en-run.png) | ![Informations du programme](../../assets/screenshots/en-hex.png) |
| **Thèmes** | **Fenêtres verticales** |
| ![Thèmes](../../assets/screenshots/en-theme.png) | ![Fenêtres verticales](../../assets/screenshots/en-tall.png) |

## Fonctionnalités

- **Éditeur :** 221 syntaxes, curseurs multiples, indentation et parenthèses automatiques, rechercher et remplacer, recherche dans le projet, indentation par fichier, minicarte. Le texte non enregistré est restauré après un plantage.
- **Touches Vim :** **Affichage → Touches Vim** active les modes Normal, Insert et Visual avec opérateurs, objets texte, registres, `.`, `/` et des commandes comme `:w` et `:%s`. Désactivé par défaut ; ni macros ni sélection par bloc.
- **Git :** état, diff, indexation bloc par bloc, commit, branches, pull et push.
- **Sessions :** **Fichier → Enregistrer la session** conserve sous un nom les espaces de travail, volets et onglets, et les met à jour pendant le travail. **Fichier → Ouvrir une session** (`Alt+L`) passe de l'une à l'autre. La liste permet aussi de créer, renommer (`F2`) et supprimer des sessions. **Fichier → Ouvrir une session vide** laisse la session actuelle telle quelle et commence une fenêtre sans nom que vous pouvez enregistrer plus tard.
- **SSH :** **Fichier → Se connecter avec SSH** liste les serveurs de `~/.ssh/config` ; vous pouvez aussi saisir `utilisateur@serveur`. Pour chaque serveur, vous choisissez la façon de travailler. **Monter le dossier** (nécessite `sshfs`) n'installe rien là-bas : fichiers, recherche, Git, terminal et `F5` fonctionnent sur le serveur. **Exécuter Yont là-bas** copie un fichier sur le serveur ; la complétion et le débogage s'y exécutent aussi, et il reste ouvert si la connexion tombe. C'est le `ssh` du système qui vous connecte : Yont ne voit jamais votre mot de passe. Dans la liste des serveurs, `F2` change le mode et `Suppr` oublie le serveur.
- **Docker :** **Outils → Docker** affiche les conteneurs, images, volumes, réseaux et projets compose avec leurs ports, leur CPU et leur mémoire. Des boutons démarrent, arrêtent, reconstruisent, affichent les journaux ou ouvrent un shell ; la saisie filtre. Les fichiers compose et les Dockerfile ont un bouton **▶** à côté de la ligne. Cela fonctionne aussi avec Podman et, dans un espace de travail SSH, avec le Docker du serveur. **Outils → Ports** montre quel programme utilise quel port et peut l'arrêter.
- **Panneau du projet :** glissez les fichiers pour les déplacer, avec `Ctrl` pour les copier ; `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` et `F2` y fonctionnent aussi. `Ctrl+clic` et `Shift+↑↓` sélectionnent plusieurs fichiers, `Ctrl+Z` annule la dernière opération, `/` filtre. Les fichiers non enregistrés, les erreurs et l'état Git s'affichent près du nom.
- **Réglages et outils :** `Alt+Y` ouvre une fenêtre de réglages avec recherche, raccourcis compris ; chaque changement s'applique aussitôt. **Outils → Outils de texte** met en forme le JSON et convertit Base64, URL, hachages, casse, nombres et dates dans la sélection.
- **Exécuter :** `F5` ou **▶** trouve le projet du fichier ouvert et liste ce qui peut être lancé : Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker ou le fichier lui-même. Le choix est mémorisé par projet ; vous pouvez saisir votre commande ou le chemin d'un outil. La flèche voisine (`Maj+F5`) ouvre les autres options.
- **Débogage :** cliquez sur un numéro de ligne ou appuyez sur `F9` pour poser un point d'arrêt, puis lancez avec `Ctrl+F5`. À l'arrêt, vous voyez les variables et la pile d'appels ; `F5` continue, `F10` exécute la ligne suivante, `F11` entre dans l'appel. Fonctionne avec Python (debugpy), Go, C, C++ et Rust (gdb 14 ou lldb-dap), JavaScript et TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) et GDScript de Godot.
- **Notes rapides :** `Shift+F1` ouvre un aide-mémoire d'un écran pour le langage, le processeur ou la bibliothèque du fichier ouvert : registres et règles d'appel, formats, fonctions courantes et nouveautés de chaque version. Le mot sous le curseur est sélectionné, la saisie filtre, `Entrée` copie. Les lignes absentes de la version de votre projet sont estompées. Ce sont des fichiers Markdown que vous pouvez modifier ou ajouter. Elles existent dans les neuf langues de l'interface. **Fichier → Thèmes, langages et notes** liste les vôtres ; supprimer une note modifiée rétablit l'originale.
- **Assembleur :** syntaxes NASM, FASM et GNU pour x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x et SPARC. `F5` assemble et exécute ; les programmes pour d'autres processeurs et pour les cartes Arduino Uno et ARM Cortex-M s'exécutent dans QEMU (Linux). En débogage, vous avancez instruction par instruction et voyez registres, drapeaux, pile et code machine. Le processeur est reconnu dans le fichier ; cliquez dessus dans la barre d'état pour le changer.
- **Cartes :** dans les projets PlatformIO, `Shift+F5` propose compiler, téléverser, téléverser et surveiller, et tester pour chaque carte. **Moniteur série**, dans la liste des commandes, permet de choisir le port et la vitesse, même sans projet.
- **Python :** la barre d'état affiche la version et l'environnement virtuel du fichier ouvert. Un clic permet de choisir une version installée ou un environnement du projet, ou d'en créer un. L'exécution, les nouveaux terminaux et le serveur de langage utilisent ce choix.
- **Packs de langage :** **Fichier → Thèmes, langages et notes** crée un petit fichier TOML qui apporte coloration, commentaires, indentation, serveur de langage, règles de plan et commandes à n'importe quel langage, y compris le vôtre.
- **Plan et commits :** `Alt+2` liste les définitions ou titres du fichier ouvert. Un clic sur un commit affiche son message et les fichiers modifiés ; chacun s'ouvre en diff coloré.
- **Fichiers binaires :** les programmes et autres fichiers non textuels s'ouvrent en octets que vous pouvez rechercher et remplacer. **Textes** liste les chaînes contenues ; **Infos** affiche architecture, bibliothèques, sections et symboles des fichiers ELF, PE et Mach-O. **Affichage → Ouvrir en hexadécimal** fait de même pour un fichier texte.
- **Aperçus :** Markdown, HTML, CSV et JSON ; images PNG, JPEG, GIF, WebP et BMP. `F4` divise l'onglet lui-même, puis le remplit, puis revient au texte.
- **Markdown :** mise en forme pendant la frappe, cases à cocher cliquables, `[[liens]]`, alignement des tableaux.
- **Serveurs de langage :** complétion et erreurs pour Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, assembleur, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java et GDScript. Cliquez sur le nom du langage dans la barre d'état pour installer, redémarrer ou supprimer un serveur. Yont installe ceux de Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig et Java et indique comment installer les autres. La copie du projet ou du système est utilisée en premier. Un serveur se ferme après trois minutes sans fichier ouvert ou dix minutes sans utiliser Yont ; la touche suivante le relance (`server_sleep`). La complétion GDScript vient de votre éditeur Godot ouvert, ou d'un éditeur que Yont lance sans fenêtre.
- **Java et mods Minecraft :** les projets Fabric, NeoForge et Forge ont leurs propres options de lancement, une par chargeur. Une méthode enregistrée s'applique sans fermer le jeu. Pendant le débogage, vous pouvez avancer pas à pas et poser des points d'arrêt dans le code de Minecraft. `F12` suit les noms de classe dans `fabric.mod.json`, les listes de mixins et les fichiers d'accès. Yont choisit un JDK compatible avec le Gradle du projet et signale les mixins absents de la liste.
- **Compatibilité IA :** les outils en ligne de commande comme `claude` et `opencode` fonctionnent dans le terminal intégré. Les lignes modifiées par un autre programme sont signalées et peuvent être annulées bloc par bloc. Votre texte non enregistré n'est jamais écrasé.
- **Graphe de contexte :** montre pourquoi les fichiers sont liés. `Alt+B` copie un résumé du fichier courant et de ses voisins. La sortie de [graphify](https://github.com/Graphify-Labs/graphify) est lue si elle existe.
- **Apparence :** 28 thèmes, vos propres thèmes sous forme de petits fichiers TOML (**Fichier → Thèmes, langages et notes**) et 9 langues (**Affichage → Langue**). Une fenêtre verticale propose deux types de menu : le bouton **Menu** en bas ouvre les panneaux sous l'éditeur ; avec **Affichage → Menu plein écran**, le bouton en haut à gauche les ouvre en plein écran. Les deux se ferment quand vous ouvrez ou changez d'onglet.

## Sécurité et vie privée

- Yont n'a pas de télémétrie et ne se connecte au réseau que si vous acceptez de télécharger un débogueur ou un serveur de complétion, ou si vous activez les schémas en ligne pour JSON et YAML. Les téléchargements ont une version fixe et sont vérifiés par leur empreinte. Git et les programmes du terminal établissent leurs propres connexions.
- Les serveurs de langage peuvent exécuter les scripts de build d'un projet ; Yont demande donc une fois par dossier.
- Les fichiers `.env` et de clés ne sont jamais ajoutés au contexte copié.
- Les copies de récupération restent sur cet ordinateur et ne sont lisibles que par vous.
- **Fichier → Mode privé** ou `yont --private` n'écrit ni historique, ni sessions, ni dispositions, ni copies de récupération. Les fichiers que vous enregistrez, les outils téléchargés et l'historique de votre shell ne sont pas concernés. **Réglages → Confidentialité** supprime le cache, l'historique, les serveurs SSH, les réglages ou tout.

## Limites

- L'aperçu HTML est simple : couleurs et mise en page de base, sans JavaScript ni CSS avancé. Pour la page complète, utilisez **Ouvrir dans le navigateur**.
- Les lignes pointillées du graphe sont des suppositions fondées sur des noms identiques.
- Dans un programme Java en cours, seules les modifications à l'intérieur de méthodes existantes s'appliquent. Une méthode ou un champ ajouté, ou un mixin modifié, demande un redémarrage.
- Si Retour arrière efface des mots entiers, votre terminal envoie un ancien code. Mettez `legacy_backspace = true` dans les réglages.
- Cette traduction n'a pas été relue par des locuteurs natifs ; les corrections de [`src/translations.tsv`](../../src/translations.tsv) sont bienvenues.

## Développement

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` lance le vrai programme dans un terminal, envoie des touches et des événements souris, puis vérifie le résultat sur le disque. Le moteur de texte est dans `src/text`, l'interface dans `src/app`.

Pour ajouter une langue, ajoutez une colonne à `src/translations.tsv` et une ligne à `ALL` dans `src/lang.rs`. Un test signale les textes manquants.

## Licence

[MIT](../../LICENSE). Les couleurs de syntaxe viennent du projet bat via [two-face](https://codeberg.org/CosmicHarper/two-face).
