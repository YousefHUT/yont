---
title: Assembly RISC-V
for: [riscv32, riscv64]
source: RISC-V ISA Manual · RISC-V psABI
link: https://docs.riscv.org/reference/isa/
---
# Yazmaçlar‖Registers
| ad‖name | no | görevi‖role | çağrıda korunur‖kept over a call |
|---|---|---|---|
| zero | x0 | hep 0‖always 0 | – |
| ra | x1 | dönüş adresi‖return address | hayır‖no |
| sp | x2 | yığın‖stack | evet‖yes |
| gp | x3 | genel veri‖global data | – |
| tp | x4 | iş parçacığı‖thread | – |
| t0–t2 | x5–x7 | geçici‖temporary | hayır‖no |
| s0 fp | x8 | saklanan, çerçeve‖saved, frame | evet‖yes |
| s1 | x9 | saklanan‖saved | evet‖yes |
| a0 a1 | x10–x11 | argüman, dönüş değeri‖argument, return value | hayır‖no |
| a2–a7 | x12–x17 | argüman‖argument | hayır‖no |
| s2–s11 | x18–x27 | saklanan‖saved | evet‖yes |
| t3–t6 | x28–x31 | geçici‖temporary | hayır‖no |
| fa0–fa7 | f10–f17 | ondalık argüman‖float argument | hayır‖no |
| fs0–fs11 | f8 f9 f18–f27 | ondalık, saklanan‖float, saved | evet‖yes |
`sp` çağrılarda 16'nın katı olmalı‖`sp` must be a multiple of 16 at calls

# Komutlar‖Instructions
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `addi a0, a1, 5` | sabit −2048..2047‖constant −2048..2047 |
| `sub a0, a1, a2` | a1 − a2; `subi` yoktur‖a1 − a2; there is no `subi` |
| `mul a0, a1, a2` | çarpma (M eki)‖multiply (M extension) |
| `div a0, a1, a2` | bölme; sıfıra bölme −1 verir‖divide; by zero gives −1 |
| `rem a0, a1, a2` | kalan‖remainder |
| `slli a0, a1, 3` | sola kaydırır‖shifts left |
| `srai a0, a1, 1` | işaretli sağa kaydırır‖signed shift right |
| `slt a0, a1, a2` | a1 < a2 ise 1‖1 if a1 < a2 |
| `lw a0, 8(sp)` | 4 bayt okur; lb lh, işaretsiz lbu lhu‖reads 4 bytes; lb lh, unsigned lbu lhu |
| `sw a0, 8(sp)` | 4 bayt yazar; sb sh‖writes 4 bytes; sb sh |
| `lui a0, 0x12345` | üst 20 bit‖upper 20 bits |
| `beq a0, a1, .` | eşitse atlar; bne blt bge bltu bgeu‖jumps if equal; bne blt bge bltu bgeu |
| `jal ra, .` | atlar, dönüşü ra'ya yazar‖jumps, return address in ra |
| `ecall` | sistem çağrısı‖system call |
RV64: `ld sd` 8 bayt, `addw subw` 32 bit işler‖RV64: `ld sd` 8 bytes, `addw subw` work on 32 bits

# Kısa yazımlar‖Pseudo-instructions
| yazılan‖you write | olan‖what happens |
|---|---|
| `li a0, 100000` | sabiti yükler‖loads a constant |
| `la a0, .` | adresi yükler‖loads an address |
| `mv a0, a1` | addi a0, a1, 0 |
| `not a0, a1` | xori a0, a1, -1 |
| `neg a0, a1` | sub a0, zero, a1 |
| `seqz a0, a1` | a1 = 0 ise 1‖1 if a1 = 0 |
| `beqz a0, .` | beq a0, zero |
| `bgt a0, a1, .` | blt a1, a0 |
| `j .` | jal zero |
| `call f` | uzak çağrı, ra değişir‖far call, changes ra |
| `ret` | jalr zero, 0(ra) |
| `nop` | addi zero, zero, 0 |

# Linux çağrıları ve çerçeve‖Linux calls and frame
Numara `a7`, argümanlar `a0–a5`, sonuç `a0`‖Number `a7`, arguments `a0–a5`, result `a0`
| no | çağrı‖call | a0 | a1 | a2 |
|---|---|---|---|---|
| 63 | read | fd | adres‖address | uzunluk‖length |
| 64 | write | fd | adres‖address | uzunluk‖length |
| 93 | exit | kod‖code | | |
| 214 | brk | adres‖address | | |
| 222 | mmap | adres‖address | uzunluk‖length | koruma‖protection |
## Başka fonksiyon çağıran fonksiyon‖A function that calls others
`addi sp, sp, -16`
`sw ra, 12(sp)`
gövde, sonra tersi:‖the body, then the reverse:
`lw ra, 12(sp)`
`addi sp, sp, 16`
`ret`
