---
title: Assembly ARM 32
for: [arm, cortex-m]
source: Arm ARM (ARMv7) · AAPCS32
link: https://developer.arm.com/documentation/ddi0406/latest/
---
# Yazmaçlar‖Registers
| ad‖name | öteki adı‖other name | görevi‖role | çağrıda korunur‖kept over a call |
|---|---|---|---|
| r0–r3 | a1–a4 | argüman, r0 dönüş değeri‖argument, r0 return value | hayır‖no |
| r4–r11 | v1–v8 | serbest‖free | evet‖yes |
| r11 | fp | çerçeve (ARM kipi)‖frame (ARM mode) | evet‖yes |
| r7 | | çerçeve (Thumb), çağrı no‖frame (Thumb), call number | evet‖yes |
| r12 | ip | bağlayıcı kullanır‖used by the linker | hayır‖no |
| r13 | sp | yığın‖stack | evet‖yes |
| r14 | lr | dönüş adresi‖return address | hayır‖no |
| r15 | pc | sıradaki komut‖next instruction | – |
| s0–s15 | d0–d7 | ondalık argüman‖float argument | hayır‖no |
| s16–s31 | d8–d15 | ondalık‖float | evet‖yes |
`sp` çağrılarda 8'in katı olmalı‖`sp` must be a multiple of 8 at calls

# Koşullar‖Conditions
| ek‖suffix | anlamı‖meaning | bayrak‖flags |
|---|---|---|
| eq | = | Z=1 |
| ne | ≠ | Z=0 |
| lt | < işaretli‖< signed | N≠V |
| le | ≤ işaretli‖≤ signed | Z=1 ya da N≠V‖Z=1 or N≠V |
| gt | > işaretli‖> signed | Z=0 ve N=V‖Z=0 and N=V |
| ge | ≥ işaretli‖≥ signed | N=V |
| lo cc | < işaretsiz‖< unsigned | C=0 |
| ls | ≤ işaretsiz‖≤ unsigned | C=0 ya da Z=1‖C=0 or Z=1 |
| hi | > işaretsiz‖> unsigned | C=1 ve Z=0‖C=1 and Z=0 |
| hs cs | ≥ işaretsiz‖≥ unsigned | C=1 |
| mi | negatif‖negative | N=1 |
| pl | pozitif ya da 0‖positive or 0 | N=0 |
Bayrakları yalnızca `cmp`, `tst` ve sonu `s` olanlar değiştirir‖Only `cmp`, `tst` and forms ending in `s` change the flags

# Komutlar‖Instructions
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `ldr r0, =0x12345678` | her sabiti yükler‖loads any constant |
| `ldr r0, [r1, #4]` | r1+4'ten okur‖reads from r1+4 |
| `ldr r0, [r1], #4` | okur, sonra r1 += 4‖reads, then r1 += 4 |
| `ldr r0, [r1, r2, lsl #2]` | r1 + r2×4 |
| `strb r0, [r1]` | 1 bayt yazar; strh 2‖writes 1 byte; strh 2 |
| `add r0, r1, r2, lsl #1` | r1 + r2×2 |
| `rsb r0, r1, #0` | 0 − r1 |
| `mul r0, r1, r2` | çarpar‖multiplies |
| `push {r4, lr}` | saklar‖saves |
| `pop {r4, pc}` | geri alır ve döner‖restores and returns |
| `bl .` | çağırır, dönüş lr'de‖calls, return address in lr |
| `bx lr` | döner‖returns |
| `cmp r0, #10` | karşılaştırır‖compares |
| `bne .` | eşit değilse atlar‖jumps if not equal |

# Linux ve Cortex-M‖Linux and Cortex-M
## Linux: `svc #0`
Numara `r7`, argümanlar `r0–r6`, sonuç `r0`‖Number `r7`, arguments `r0–r6`, result `r0`
| no | çağrı‖call | r0 | r1 | r2 |
|---|---|---|---|---|
| 1 | exit | kod‖code | | |
| 3 | read | fd | adres‖address | uzunluk‖length |
| 4 | write | fd | adres‖address | uzunluk‖length |
| 5 | open | yol‖path | bayrak‖flags | izin‖mode |
## Cortex-M
Yalnızca Thumb. Adres 0: ilk `sp`, adres 4: `Reset_Handler`‖Thumb only. Address 0: initial `sp`, address 4: `Reset_Handler`
Vektördeki adresler `.thumb_func` ile tek sayı olur‖`.thumb_func` makes the vector addresses odd
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `cpsid i` | kesmeleri kapatır‖turns interrupts off |
| `cpsie i` | açar‖turns them on |
| `wfi` | kesme gelene kadar uyur‖sleeps until an interrupt |
