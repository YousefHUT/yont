---
title: C kitaplığı‖C library
for: [c, h]
library: [stdio, stdlib, string, math, ctype, time, errno]
source: ISO C · man7.org
link: https://en.cppreference.com/w/c/header
---
# Metin ve bellek‖Text and memory
| kod‖code | ne yapar‖what it does |
|---|---|
| `strlen(s)` | uzunluk, `\0` hariç‖length without `\0` |
| `strcmp(s, t)` | eşitse 0‖0 if equal |
| `strncmp(s, t, 3)` | ilk 3‖first 3 |
| `snprintf(b, sizeof b, "%s", s)` | taşmadan yazar; `strcpy` yerine‖writes without overflow; not `strcpy` |
| `strchr(s, 'a')` | ilk a'nın adresi; `strrchr` son‖address of the first a; `strrchr` last |
| `strstr(s, t)` | içinde arar‖searches inside |
| `strtol(s, &son, 10)`‖`strtol(s, &end, 10)` | sayıya çevirir; `atoi` hata vermez‖to a number; `atoi` hides errors |
| `strtok(b, ",")` | böler, metni bozar‖splits, changes the text |
| `memcpy(b, s, 4)` | kopyalar; çakışırsa `memmove`‖copies; `memmove` if they overlap |
| `memset(b, 0, sizeof b)` | doldurur‖fills |
| `memcmp(b, s, 4)` | baytları karşılaştırır‖compares bytes |
| `isdigit((unsigned char)c)` | isalpha isspace toupper |

# Dosya ve öteki işler‖Files and other tasks
| kod‖code | ne yapar‖what it does |
|---|---|
| `FILE *f = fopen("a", "rb");` | yoksa `NULL`‖`NULL` if missing |
| `"r"` | oku; `"w"` baştan yaz, `"a"` ekle‖read; `"w"` write anew, `"a"` append |
| `fgets(b, sizeof b, f)` | satır; bitince `NULL`‖a line; `NULL` at the end |
| `fread(b, 1, sizeof b, f)` | okunan sayı döner‖returns the count |
| `fprintf(stderr, "x")` | hata akışına‖to the error stream |
| `fseek(f, 0, SEEK_END)` | sona gider; `ftell(f)` yeri‖goes to the end; `ftell(f)` position |
| `fclose(f)` | tamponu yazar ve kapatır‖writes the buffer and closes |
| `perror("aç")`‖`perror("open")` | `errno`'yu açıklar‖explains `errno` |
| `qsort(v, n, sizeof *v, kars)`‖`qsort(v, n, sizeof *v, cmp)` | sıralar‖sorts |
| `rand() % 6 + 1` | 1–6; önce `srand(time(NULL))`‖1–6; first `srand(time(NULL))` |
| `clock()` | işlemci süresi / `CLOCKS_PER_SEC`‖CPU time / `CLOCKS_PER_SEC` |
| `sqrt(x)` | `-lm` ile bağla; pow fabs floor‖link with `-lm`; pow fabs floor |
| `exit(1)` | çıkar; `atexit` temizler‖leaves; `atexit` cleans up |
