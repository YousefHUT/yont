---
title: Assembly AVR (Arduino)
for: [avr]
source: AVR Instruction Set Manual · ATmega328P · avr-gcc ABI
link: https://ww1.microchip.com/downloads/en/DeviceDoc/AVR-InstructionSet-Manual-DS40002198.pdf
---
# Yazmaçlar‖Registers
| ad‖name | görevi‖role | çağrıda korunur‖kept over a call |
|---|---|---|
| r0 | geçici, `mul` sonucu‖temporary, `mul` result | hayır‖no |
| r1 | C kodunda hep 0 olmalı‖must be 0 for C code | 0 bırak‖leave 0 |
| r2–r17 | serbest‖free | evet‖yes |
| r18–r27 | serbest‖free | hayır‖no |
| r26 r27 | X adresi‖X address | hayır‖no |
| r28 r29 | Y adresi‖Y address | evet‖yes |
| r30 r31 | Z adresi, flash okur‖Z address, reads flash | hayır‖no |
| SREG | bayraklar‖flags: C Z N V S H T I | – |
`ldi`, `subi`, `cpi`, `andi`, `ori` yalnızca `r16–r31` ile çalışır‖`ldi`, `subi`, `cpi`, `andi`, `ori` only work with `r16–r31`
1. argüman `r24` (16 bit: `r25:r24`), 2. argüman `r22`, dönüş `r24`‖Argument 1 `r24` (16 bits: `r25:r24`), argument 2 `r22`, returns `r24`

# Komutlar‖Instructions
| komut‖instruction | ne yapar‖what it does |
|---|---|
| `ldi r16, 0xFF` | sabit‖constant |
| `mov r16, r17` | kopyalar; movw çift‖copies; movw a pair |
| `lds r16, 0x0100` | RAM'den okur; sts yazar‖reads RAM; sts writes |
| `ld r16, X+` | X'ten okur, X artar‖reads at X, then X goes up |
| `lpm r16, Z` | flash'tan okur‖reads flash |
| `in r16, 0x05` | G/Ç okur; out yazar‖reads I/O; out writes |
| `sbi 0x05, 5` | biti 1 yapar; cbi 0‖sets a bit; cbi clears it |
| `sbis 0x03, 2` | bit 1 ise sonrakini atlar‖skips the next if the bit is 1 |
| `subi r16, -7` | sabit ekler (`addi` yok)‖adds a constant (no `addi`) |
| `cpi r16, 10` | karşılaştırır‖compares |
| `brne .` | ≠ ise; breq =, brlo < işaretsiz, brlt < işaretli‖if ≠; breq =, brlo < unsigned, brlt < signed |
| `rcall .` | çağırır; `ret` döner‖calls; `ret` returns |
| `reti` | kesmeden döner‖returns from an interrupt |
| `sei` | kesmeleri açar; `cli` kapatır‖turns interrupts on; `cli` off |

# Uno'nun bacakları‖Pins of the Uno
| bacak‖pin | port | yön‖direction | yaz‖write | oku‖read |
|---|---|---|---|---|
| 0–7 | PD0–PD7 | DDRD 0x0A | PORTD 0x0B | PIND 0x09 |
| 8–13 | PB0–PB5 | DDRB 0x04 | PORTB 0x05 | PINB 0x03 |
| A0–A5 | PC0–PC5 | DDRC 0x07 | PORTC 0x08 | PINC 0x06 |
Kart üstündeki ışık: 13 = `PB5`‖Light on the board: 13 = `PB5`
Giriş iken PORT biti 1 ise iç direnç açılır‖As an input, PORT bit 1 turns the pull-up on
`in/out` 0x00–0x3F; `lds/sts` ile aynı yer +0x20'dir‖`in/out` 0x00–0x3F; with `lds/sts` the same place is +0x20
## Işığı yak‖Turn the light on
`sbi 0x04, 5`
`sbi 0x05, 5`
