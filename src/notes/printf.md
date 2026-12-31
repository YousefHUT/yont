---
title: printf
source: ISO C · Python docs
link: https://en.cppreference.com/w/c/io/fprintf
---
# printf
Sıra: `%[bayrak][genişlik][.kesinlik][boy]tür`‖Order: `%[flags][width][.precision][length]type`
| tür‖type | yazar‖prints | bayrak‖flag | ne yapar‖what it does |
|---|---|---|---|
| `%d` | tam sayı‖integer | `-` | sola yaslar‖aligns left |
| `%u` | işaretsiz‖unsigned | `0` | sıfırla doldurur‖pads with zeros |
| `%x` | onaltılık‖hexadecimal | `+` | + işaretini de yazar‖also writes + |
| `%o` | sekizlik‖octal | `#` | 0x ekler‖adds 0x |
| `%f` | 3.140000 | boşluk‖space | + yerine boşluk‖space instead of + |
| `%e` | 3.14e+00 | `*` | genişlik argümandan‖width from an argument |
| `%g` | kısa olanı‖the shorter one | | |
| `%c` | harf‖character | `h` | short |
| `%s` | metin‖text | `l` | long |
| `%p` | adres‖address | `ll` | long long |
| `%%` | % | `z` | size_t |
## Örnek‖Example
| kod‖code | çıktı‖output |
|---|---|
| `%8.3f` | `   3.142` |
| `%-6d\|` | `42    \|` |
| `%05d` | `00042` |
| `%.3s` | `mer` (merhaba) |
| `%#x` | `0x2a` |
