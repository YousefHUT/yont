---
title: Assembly ARM 64
for: [arm64]
source: Arm ARM (ARMv8-A) · AAPCS64
link: https://developer.arm.com/documentation/ddi0487/latest/
---
# Yazmaçlar‖Registers
| 64 | 32 | görevi‖role | çağrıda korunur‖kept over a call |
|---|---|---|---|
| x0–x7 | w0–w7 | argüman, x0 dönüş değeri‖argument, x0 return value | hayır‖no |
| x8 | w8 | çağrı no, büyük dönüş adresi‖call number, large return address | hayır‖no |
| x9–x15 | w9–w15 | geçici‖temporary | hayır‖no |
| x16 x17 | w16 w17 | bağlayıcı kullanır‖used by the linker | hayır‖no |
| x18 | w18 | işletim sisteminin, dokunma‖reserved for the system | – |
| x19–x28 | w19–w28 | serbest‖free | evet‖yes |
| x29 | fp | çerçeve‖frame | evet‖yes |
| x30 | lr | dönüş adresi‖return address | hayır‖no |
| sp | wsp | yığın, hep 16'nın katı‖stack, always a multiple of 16 | evet‖yes |
| xzr | wzr | okununca 0‖reads as 0 | – |
| v0–v7 | d0 s0 | ondalık argüman‖float argument | hayır‖no |
| v8–v15 | d8 | yalnızca alt 64 biti korunur‖only the low 64 bits are kept | evet‖yes |
`w` yazmacına yazmak üst yarıyı sıfırlar‖Writing a `w` register clears the upper half

# Komutlar‖Instructions
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `mov x0, #5` | küçük sabit‖small constant |
| `movz x0, #0x1234, lsl #16` | 16 bitlik parça, kalanı 0‖16-bit part, rest 0 |
| `movk x0, #0x5678` | kalanına dokunmaz‖keeps the rest |
| `ldr x0, =0x123456789` | her sabit‖any constant |
| `ldr x0, [x1, #8]` | x1+8'den okur‖reads from x1+8 |
| `ldr x0, [x1], #8` | okur, sonra x1 += 8‖reads, then x1 += 8 |
| `ldr x0, [x1, x2, lsl #3]` | x1 + x2×8 |
| `ldrb w0, [x1]` | 1 bayt; ldrh 2, ldrsw işaretli 4‖1 byte; ldrh 2, ldrsw signed 4 |
| `stp x29, x30, [sp, #-16]!` | ikisini saklar‖saves both |
| `ldp x29, x30, [sp], #16` | geri alır‖restores them |
| `sdiv x0, x1, x2` | bölme; sıfıra bölme 0 verir‖divide; by zero gives 0 |
| `msub x0, x3, x2, x1` | x1 − x3×x2: kalan‖x1 − x3×x2: remainder |
| `csel x0, x1, x2, lt` | koşula göre seçer‖picks by the condition |
| `cset w0, eq` | koşulu 0/1 yazar‖writes the condition as 0/1 |

# Dallanma‖Branches
| komut‖instruction | ne zaman atlar‖when it jumps |
|---|---|
| `b.eq .` | = |
| `b.ne .` | ≠ |
| `b.lt .` | < işaretli; le gt ge‖< signed; le gt ge |
| `b.lo .` | < işaretsiz; ls hi hs‖< unsigned; ls hi hs |
| `cbz x0, .` | x0 = 0 |
| `cbnz x0, .` | x0 ≠ 0 |
| `tbz x0, #3, .` | 3. bit 0 ise‖if bit 3 is 0 |
| `bl .` | çağırır, dönüş x30'da‖calls, return address in x30 |
| `ret` | x30'a döner‖returns to x30 |
Bayrakları yalnızca `cmp`, `tst` ve sonu `s` olanlar değiştirir‖Only `cmp`, `tst` and forms ending in `s` change the flags

# Linux çağrıları: `svc #0`‖Linux calls: `svc #0`
Numara `x8`, argümanlar `x0–x5`, sonuç `x0`‖Number `x8`, arguments `x0–x5`, result `x0`
| no | çağrı‖call | x0 | x1 | x2 |
|---|---|---|---|---|
| 63 | read | fd | adres‖address | uzunluk‖length |
| 64 | write | fd | adres‖address | uzunluk‖length |
| 93 | exit | kod‖code | | |
| 214 | brk | adres‖address | | |
| 222 | mmap | adres‖address | uzunluk‖length | koruma‖protection |
