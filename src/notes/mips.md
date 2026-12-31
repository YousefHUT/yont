---
title: Assembly MIPS
for: [mips, mipsel, mips64]
source: MIPS32 Architecture · System V MIPS ABI (o32)
---
# Yazmaçlar (o32)‖Registers (o32)
| ad‖name | no | görevi‖role | çağrıda korunur‖kept over a call |
|---|---|---|---|
| $zero | 0 | hep 0‖always 0 | – |
| $at | 1 | çeviricinin‖for the assembler | hayır‖no |
| $v0 $v1 | 2–3 | dönüş değeri‖return value | hayır‖no |
| $a0–$a3 | 4–7 | argüman‖argument | hayır‖no |
| $t0–$t7 | 8–15 | geçici‖temporary | hayır‖no |
| $s0–$s7 | 16–23 | saklanan‖saved | evet‖yes |
| $t8 $t9 | 24–25 | geçici‖temporary | hayır‖no |
| $k0 $k1 | 26–27 | çekirdeğin‖for the kernel | – |
| $gp | 28 | genel veri‖global data | evet‖yes |
| $sp | 29 | yığın‖stack | evet‖yes |
| $fp | 30 | çerçeve‖frame | evet‖yes |
| $ra | 31 | dönüş adresi‖return address | hayır‖no |
5. argüman ve sonrası yığında, `16($sp)`'den başlar‖Argument 5 and later are on the stack from `16($sp)`

# Komutlar‖Instructions
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `li $t0, 100000` | sabit‖constant |
| `la $t0, .` | adres‖address |
| `move $t0, $t1` | kopyalar‖copies |
| `addiu $t0, $t1, 5` | sabit ekler (taşma hatasız)‖adds a constant (no overflow trap) |
| `subu $t0, $t1, $t2` | çıkarır‖subtracts |
| `mult $t0, $t1` | sonuç hi:lo‖result in hi:lo |
| `mflo $t2` | alt yarı; bölmede bölüm‖low half; the quotient |
| `mfhi $t2` | üst yarı; bölmede kalan‖high half; the remainder |
| `sll $t0, $t1, 2` | sola kaydırır; srl, sra işaretli‖shifts left; srl, sra signed |
| `slt $t0, $t1, $t2` | t1 < t2 ise 1‖1 if t1 < t2 |
| `lw $t0, 4($sp)` | 4 bayt okur; lb lh‖reads 4 bytes; lb lh |
| `sw $t0, 4($sp)` | 4 bayt yazar; sb sh‖writes 4 bytes; sb sh |
| `beq $t0, $t1, .` | eşitse atlar; bne‖jumps if equal; bne |
| `jal .` | çağırır; `jr $ra` döner‖calls; `jr $ra` returns |
Atlamadan sonraki komut da çalışır (`.set noreorder` ile)‖The instruction after a jump also runs (with `.set noreorder`)

# Linux çağrıları (o32)‖Linux calls (o32)
Numara `$v0`, argümanlar `$a0–$a3`, sonuç `$v0`, hata `$a3`=1‖Number `$v0`, arguments `$a0–$a3`, result `$v0`, error `$a3`=1
| no | çağrı‖call | $a0 | $a1 | $a2 |
|---|---|---|---|---|
| 4001 | exit | kod‖code | | |
| 4003 | read | fd | adres‖address | uzunluk‖length |
| 4004 | write | fd | adres‖address | uzunluk‖length |
| 4005 | open | yol‖path | bayrak‖flags | izin‖mode |
64 bit (n64): 5000 read, 5001 write, 5058 exit; argümanlar `$a0–$a7`‖64-bit (n64): 5000 read, 5001 write, 5058 exit; arguments `$a0–$a7`
