---
title: Makefile
for: [makefile, mk]
source: GNU Make Manual
link: https://www.gnu.org/software/make/manual/make.html
---
# Kurallar‖Rules
`hedef: gerekenler`‖`target: needs`
Altındaki komutlar sekmeyle başlar, boşlukla değil‖The commands below start with a tab, not spaces
| yazım‖syntax | anlamı‖meaning |
|---|---|
| `$@` | hedefin adı‖name of the target |
| `$<` | ilk gereken‖first need |
| `$^` | bütün gerekenler‖all needs |
| `$*` | `%` yerine gelen‖what `%` stood for |
| `%.o: %.c` | her .o için kural‖rule for every .o |
| `.PHONY: clean` | dosya değil, iş adı‖a task, not a file |
| `a: \| dir` | yalnızca var olması yeter‖only needs to exist |
| `@komut`‖`@command` | komutu ekrana yazmaz‖does not print the command |
| `-komut`‖`-command` | hatası durdurmaz‖its failure does not stop make |
| `$$x` | kabuğun değişkeni‖a variable of the shell |

# Değişkenler ve komut satırı‖Variables and command line
| yazım‖syntax | anlamı‖meaning |
|---|---|
| `A = x` | her kullanımda açılır‖expanded on every use |
| `A := x` | bir kez açılır‖expanded once |
| `A ?= x` | tanımsızsa‖if not set |
| `A += x` | ekler‖adds |
| `$(A)` | değeri‖its value |
| `$(wildcard src/*.c)` | dosyalar‖files |
| `$(A:.c=.o)` | uzantı değiştirir‖changes the extension |
| `$(patsubst %.c,%.o,$(A))` | desenle değiştirir‖changes by pattern |
| `$(shell uname)` | komutun çıktısı‖output of a command |
| `ifeq ($(A),x)` | koşul; `else`, `endif`‖condition; `else`, `endif` |
| `-include a.d` | yoksa sorun etmez‖fine if missing |
| `make -j8` | 8 iş birden‖8 jobs at once |
| `make -n` | yapmadan gösterir‖shows without doing |
| `make -B` | hepsini baştan‖everything from the start |
| `make A=y` | değişkeni dışarıdan verir‖sets a variable from outside |
