<p align="center"><img src="../../assets/yont.svg" alt="Yont" width="120"></p>

# Yont

[English](../../README.md) · [Türkçe](README.tr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · **Português (Brasil)** · [Русский](README.ru.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

Um editor de código para o terminal que funciona com mouse e teclado. Reúne abas, Git, visualizações, depurador, servidores de linguagem e um terminal embutido em um único arquivo sem dependências.

*Yontmak* significa, em turco, esculpir pedra ou madeira.

![Yont: árvore de arquivos, minimapa e terminal embutido](../../assets/screenshots/en-main.png)

## Instalação

| Sistema | Download | Passos |
|---|---|---|
| **Linux** | [x86_64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-linux-aarch64.tar.gz) | Extraia e execute `install -Dm755 yont ~/.local/bin/yont` |
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/yont/releases/latest/download/yont-windows-x86_64.zip) | Extraia em uma pasta e execute `.\yont.exe` no Windows Terminal |
| **macOS** (experimental) | [Apple Silicon](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-arm64.tar.gz) · [Intel](https://github.com/YousefHUT/yont/releases/latest/download/yont-macos-x86_64.tar.gz) | Extraia, execute `xattr -d com.apple.quarantine yont` e mova `yont` para uma pasta do PATH |
| **Android / Termux** | [aarch64](https://github.com/YousefHUT/yont/releases/latest/download/yont-android-aarch64.tar.gz) | No Termux, extraia e execute `install -m755 yont $PREFIX/bin/yont` |

**Arch Linux:** A receita do pacote está neste repositório; o pacman instala e remove.

```bash
git clone --depth 1 https://github.com/YousefHUT/yont
cd yont/packaging/aur
makepkg -si
```

Para atualizar, execute `git pull` e `makepkg -si` nessa pasta; para remover, `sudo pacman -R yont-bin`.

**Área de trabalho (Linux):** o pacote pacman adiciona o atalho, o menu de contexto do KDE e o autocompletar com Tab. Nas outras instalações, isso ocorre na primeira execução a partir de `~/.local/bin` ou `~/.cargo/bin`; `yont --setup` atualiza e `yont --setup-remove` remove. No zsh, adicione `~/.local/share/zsh/site-functions` ao `fpath`. Um arquivo aberto pelo gerenciador de arquivos entra como aba na janela de arquivo único já aberta.

**Do código-fonte:** com Rust 1.92 ou mais novo, `cargo install --git https://github.com/YousefHUT/yont`.

**Windows e macOS:** os pacotes não são assinados e o sistema pode avisar. Compare a soma do download com [SHA256SUMS.txt](https://github.com/YousefHUT/yont/releases/latest/download/SHA256SUMS.txt). Nesses dois sistemas, as versões são verificadas apenas por compilações e testes automáticos; o Android também foi testado à mão no Termux.

## Uso

```bash
yont                    # tela inicial: sessões e pastas recentes
yont .                  # abre a pasta atual
yont project1 project2  # abre pastas como espaços de trabalho
yont src/main.rs:42     # abre um arquivo na linha 42
yont -c                 # reabre a última janela
yont -s work            # abre a sessão "work"
```

| Tecla | Ação |
|---|---|
| `Alt+M` | Menu |
| `Ctrl+E` | Todos os comandos |
| `Ctrl+P` | Buscar arquivo |
| `Alt+F` | Buscar no projeto |
| `Alt+T` | Terminal |
| `F4` | Visualização: metade, inteira, não |
| `F5` | Executar / parar |
| `Ctrl+F5` | Iniciar a depuração |
| `F9` | Adicionar / remover ponto de interrupção |
| `F6` | Alternar entre áreas |
| `Ctrl+B` | Mostrar / ocultar o painel lateral |
| `Alt+Y` | Configurações |
| `F1` | Todos os atalhos |
| `Shift+F1` | Notas rápidas deste arquivo |

Os atalhos seguem o editor micro e podem ser alterados nas configurações (**Arquivo → Configurações → Atalhos**, `Alt+Y`).

## Capturas de tela

![Depuração: variáveis, pilha de chamadas e pontos de interrupção](../../assets/screenshots/en-debug.png)

![Assembly: registradores, pilha e execução passo a passo de um programa RISC-V](../../assets/screenshots/en-asm.png)

![Notas rápidas: os registradores do processador em uma tela](../../assets/screenshots/en-notes.png)

| Commits e diferenças | Visualização de Markdown |
|---|---|
| ![Commits e diferenças](../../assets/screenshots/en-git.png) | ![Visualização de Markdown](../../assets/screenshots/en-markdown.png) |
| **Opções de execução** | **Informações do programa** |
| ![Opções de execução](../../assets/screenshots/en-run.png) | ![Informações do programa](../../assets/screenshots/en-hex.png) |
| **Temas** | **Janelas verticais** |
| ![Temas](../../assets/screenshots/en-theme.png) | ![Janelas verticais](../../assets/screenshots/en-tall.png) |

## Recursos

- **Editor:** 221 sintaxes, vários cursores, recuo e parênteses automáticos, localizar e substituir, busca no projeto, recuo por arquivo e minimapa. Texto não salvo é restaurado após uma falha.
- **Teclas do Vim:** **Exibir → Teclas do Vim** ativa os modos Normal, Insert e Visual com operadores, objetos de texto, registros, `.`, `/` e comandos como `:w` e `:%s`. Desativado por padrão; sem macros nem seleção em bloco.
- **Git:** status, diff, preparar trechos separados, commit, branches, pull e push.
- **Sessões:** **Arquivo → Salvar sessão** guarda com um nome os espaços de trabalho, painéis e abas e os atualiza enquanto você trabalha. **Arquivo → Abrir sessão** (`Alt+L`) alterna entre elas. A lista também cria, renomeia (`F2`) e exclui sessões. **Arquivo → Abrir uma sessão vazia** deixa a sessão atual como está e começa uma janela sem nome que você pode salvar depois.
- **SSH:** **Arquivo → Conectar com SSH** lista os servidores de `~/.ssh/config`; você também pode digitar `usuário@servidor`. Para cada servidor você escolhe como trabalhar. **Montar a pasta** (precisa do `sshfs`) não instala nada lá: arquivos, busca, Git, terminal e `F5` funcionam no servidor. **Executar Yont lá** copia um arquivo para o servidor; o preenchimento automático e a depuração também rodam lá, e ele continua aberto se a conexão cair. Quem faz o login é o `ssh` do sistema: o Yont nunca vê sua senha. Na lista de servidores, `F2` muda o modo e `Delete` esquece o servidor.
- **Docker:** **Ferramentas → Docker** mostra contêineres, imagens, volumes, redes e projetos compose com portas, CPU e memória. Os botões iniciam, param, reconstroem, mostram logs ou abrem um shell; digitar filtra. Arquivos compose e Dockerfiles têm um botão **▶** ao lado da linha. Também funciona com o Podman e, em um espaço de trabalho SSH, com o Docker do servidor. **Ferramentas → Portas** mostra qual programa usa cada porta e pode pará-lo.
- **Painel do projeto:** arraste arquivos para movê-los, com `Ctrl` para copiá-los; `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+D` e `F2` também funcionam ali. `Ctrl+clique` e `Shift+↑↓` selecionam vários, `Ctrl+Z` desfaz a última operação e `/` filtra. Arquivos não salvos, erros e o estado do Git aparecem ao lado do nome.
- **Configurações e ferramentas:** `Alt+Y` abre uma janela de configurações com busca, incluindo os atalhos; cada mudança vale na hora. **Ferramentas → Ferramentas de texto** formata JSON e converte Base64, URLs, hashes, maiúsculas, números e datas na seleção.
- **Executar:** `F5` ou **▶** encontra o projeto do arquivo aberto e lista o que pode ser executado: Cargo, Godot, npm, .NET, Gradle, Flutter, PlatformIO, ESP-IDF, ROS, CMake, Make, Docker ou o próprio arquivo. A escolha é lembrada por projeto; você também pode digitar seu comando ou o caminho da ferramenta. A seta ao lado (`Shift+F5`) abre as outras opções.
- **Depuração:** clique no número de uma linha ou pressione `F9` para criar um ponto de interrupção e inicie com `Ctrl+F5`. Quando o programa para, você vê as variáveis e a pilha de chamadas; `F5` continua, `F10` executa a próxima linha, `F11` entra na chamada. Funciona com Python (debugpy), Go, C, C++ e Rust (gdb 14 ou lldb-dap), JavaScript e TypeScript (js-debug), C# (netcoredbg), PHP (Xdebug), Ruby (rdbg), Zig (gdb), Java (java-debug) e GDScript do Godot.
- **Notas rápidas:** `Shift+F1` abre um lembrete de uma tela para a linguagem, o processador ou a biblioteca do arquivo aberto: registradores e regras de chamada, formatos, funções comuns e o que chegou em cada versão. A palavra sob o cursor vem selecionada, digitar filtra, `Enter` copia. Linhas que a versão do seu projeto não tem ficam esmaecidas. São arquivos Markdown que você pode mudar ou adicionar. Estão nos nove idiomas da interface. **Arquivo → Temas, linguagens e notas** lista as suas; excluir uma alterada traz a original de volta.
- **Assembly:** sintaxes NASM, FASM e GNU para x86, ARM, RISC-V, MIPS, PowerPC, LoongArch, s390x e SPARC. `F5` monta e executa; programas para outros processadores e para as placas Arduino Uno e ARM Cortex-M rodam no QEMU (Linux). Na depuração você avança uma instrução por vez e vê registradores, flags, pilha e código de máquina. O processador é reconhecido pelo arquivo; clique nele na barra de status para mudar.
- **Placas:** em projetos PlatformIO, `Shift+F5` lista compilar, enviar, enviar e monitorar e testar para cada placa. **Monitor serial**, na lista de comandos, permite escolher porta e velocidade mesmo sem projeto.
- **Python:** a barra de status mostra a versão e o ambiente virtual do arquivo aberto. Clique para escolher uma versão instalada ou um ambiente do projeto, ou criar um novo. Executar, novos terminais e o servidor de linguagem usam a sua escolha.
- **Pacotes de linguagem:** **Arquivo → Temas, linguagens e notas** cria um pequeno arquivo TOML que adiciona realce, comentários, recuo, servidor de linguagem, regras de estrutura e comandos para qualquer linguagem, inclusive a sua.
- **Estrutura e commits:** `Alt+2` lista as definições ou títulos do arquivo aberto. Clicar em um commit mostra a mensagem e os arquivos alterados; cada um abre como diff colorido.
- **Arquivos binários:** programas e outros arquivos que não são texto abrem como bytes que você pode buscar e sobrescrever. **Textos** lista as cadeias contidas; **Info** mostra arquitetura, bibliotecas, seções e símbolos de arquivos ELF, PE e Mach-O. **Exibir → Abrir como hex** faz o mesmo com arquivos de texto.
- **Visualização:** Markdown, HTML, CSV e JSON; imagens PNG, JPEG, GIF, WebP e BMP. `F4` divide a própria aba, depois a ocupa inteira e então volta ao texto.
- **Markdown:** formatação enquanto você digita, caixas de tarefa clicáveis, `[[links]]`, alinhamento de tabelas.
- **Servidores de linguagem:** autocompletar e erros para Rust, C, C++, Python, TypeScript, JavaScript, Go, Lua, C#, assembly, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig, Java e GDScript. Clique no nome da linguagem na barra de status para instalar, reiniciar ou remover um servidor. O Yont instala os de Python, TypeScript, JavaScript, Bash, HTML, CSS, JSON, YAML, PHP, Ruby, Zig e Java e mostra como instalar os outros. A cópia do projeto ou do sistema é usada primeiro. Um servidor fecha após três minutos sem arquivos abertos ou dez sem usar o Yont; a próxima tecla o inicia de novo (`server_sleep`). O autocompletar de GDScript vem do seu editor Godot aberto ou de um que o Yont executa sem janela.
- **Java e mods de Minecraft:** projetos Fabric, NeoForge e Forge têm suas próprias opções de execução, uma por carregador. Um método salvo é aplicado sem fechar o jogo. Ao depurar, você pode avançar passo a passo e criar pontos de interrupção no código do Minecraft. `F12` segue nomes de classe em `fabric.mod.json`, listas de mixins e arquivos de acesso. O Yont escolhe um JDK compatível com o Gradle do projeto e avisa sobre mixins que faltam na lista.
- **Compatibilidade com IA:** ferramentas de linha de comando como `claude` e `opencode` rodam no terminal embutido. Linhas alteradas por outro programa são marcadas e podem ser revertidas por partes. Seu texto não salvo nunca é sobrescrito.
- **Grafo de contexto:** mostra por que os arquivos se relacionam. `Alt+B` copia um resumo do arquivo atual e de seus vizinhos. A saída do [graphify](https://github.com/Graphify-Labs/graphify) é lida quando existe.
- **Aparência:** 28 temas, seus próprios temas em pequenos arquivos TOML (**Arquivo → Temas, linguagens e notas**) e 9 idiomas (**Exibir → Idioma**). Janelas verticais têm dois tipos de menu: o botão **Menu** embaixo abre os painéis abaixo do editor; com **Exibir → Menu em tela cheia**, o botão no canto superior esquerdo os abre em tela cheia. Ambos fecham quando você abre ou troca de aba.

## Segurança e privacidade

- O Yont não tem telemetria e só se conecta à rede se você aceitar baixar um depurador ou um servidor de autocompletar, ou se você ativar esquemas on-line para JSON e YAML. Os downloads têm versão fixa e são conferidos pelo hash. O Git e os programas do terminal fazem suas próprias conexões.
- Servidores de linguagem podem executar scripts de build do projeto; por isso o Yont pergunta uma vez por pasta.
- Arquivos `.env` e de chaves nunca entram no contexto copiado.
- As cópias de recuperação ficam neste computador e só você pode lê-las.
- **Arquivo → Modo privado** ou `yont --private` não grava histórico, sessões, layouts nem cópias de recuperação. Arquivos que você salva, ferramentas baixadas e o histórico do seu shell não são afetados. **Configurações → Privacidade** exclui o cache, o histórico, os servidores SSH, as configurações ou tudo.

## Limites

- A visualização de HTML é simples: cores e layout básicos, sem JavaScript nem CSS avançado. Para a página completa, use **Abrir no navegador**.
- As linhas tracejadas do grafo são suposições por nomes iguais.
- Em um programa Java em execução, só valem as mudanças dentro de métodos existentes. Um método ou campo novo, ou um mixin alterado, exige reiniciar.
- Se Backspace apaga palavras inteiras, seu terminal envia um código antigo. Defina `legacy_backspace = true` nas configurações.
- Esta tradução não foi revisada por falantes nativos; correções em [`src/translations.tsv`](../../src/translations.tsv) são bem-vindas.

## Desenvolvimento

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

`tests/e2e.rs` abre o programa real em um terminal, envia teclas e eventos de mouse e verifica o resultado no disco. O motor de texto fica em `src/text` e a interface em `src/app`.

Para adicionar um idioma, inclua uma coluna em `src/translations.tsv` e uma linha em `ALL` em `src/lang.rs`. Um teste informa os textos que faltam.

## Licença

[MIT](../../LICENSE). As cores de sintaxe vêm do projeto bat por meio do [two-face](https://codeberg.org/CosmicHarper/two-face).
