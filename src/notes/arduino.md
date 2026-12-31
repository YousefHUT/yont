---
title: Arduino
for: [ino, pde, cpp, h]
library: [arduino]
source: docs.arduino.cc
link: https://docs.arduino.cc/language-reference/
---
# Bacaklar ve zaman‖Pins and time
| kod‖code | ne yapar‖what it does |
|---|---|
| `pinMode(13, OUTPUT);` | çıkış; `INPUT`, `INPUT_PULLUP`‖output; `INPUT`, `INPUT_PULLUP` |
| `digitalWrite(13, HIGH);` | 5 V ya da 3.3 V; `LOW` 0‖5 V or 3.3 V; `LOW` 0 |
| `digitalRead(2)` | HIGH / LOW |
| `analogRead(A0)` | 0–1023 (Uno); ESP32 0–4095 |
| `analogWrite(9, 128);` | PWM 0–255; Uno: 3 5 6 9 10 11 |
| `attachInterrupt(digitalPinToInterrupt(2), f, FALLING);` | Uno: 2 3 |
| `delay(100);` | ms bekler, her şey durur‖waits ms, everything stops |
| `millis()` | açılıştan beri ms‖ms since power-on |
| `tone(8, 440);` | ses; `noTone(8)`‖sound; `noTone(8)` |
| `map(x, 0, 1023, 0, 255)` | aralık değiştirir (tam sayı)‖changes the range (integers) |
| `constrain(x, 0, 255)` | sınırlar‖keeps within limits |
`INPUT_PULLUP` ile basılı düğme `LOW` okur‖With `INPUT_PULLUP` a pressed button reads `LOW`
Beklemeden: `if (millis() - son >= 500) { son = millis(); }`‖Without waiting: `if (millis() - last >= 500) { last = millis(); }`
Süreler `unsigned long`; kesmenin değiştirdiği değişken `volatile`‖Times are `unsigned long`; variables changed by an interrupt `volatile`

# Seri, I2C, SPI‖Serial, I2C, SPI
| kod‖code | ne yapar‖what it does |
|---|---|
| `Serial.begin(115200);` | monitörle aynı hız‖same speed as the monitor |
| `Serial.println(x, 2);` | 2 ondalık; `HEX`, `BIN`‖2 decimals; `HEX`, `BIN` |
| `Serial.available()` | bekleyen bayt‖bytes waiting |
| `Serial.readStringUntil('\n')` | satır okur‖reads a line |
| `Wire.beginTransmission(0x3C);` | I2C; `write`, `endTransmission` 0 ise tamam‖I2C; `write`, `endTransmission` 0 means fine |
| `Wire.requestFrom(0x3C, 2);` | 2 bayt ister; `Wire.read()`‖asks for 2 bytes; `Wire.read()` |
| `SPI.transfer(0xFF);` | gönderir ve alır‖sends and receives |
| `EEPROM.update(0, x);` | değiştiyse yazar‖writes if changed |
| `Serial.print(F("uzun"));`‖`Serial.print(F("long"));` | metni flash'ta tutar‖keeps the text in flash |
| kart‖board | SDA SCL | MOSI MISO SCK | seri‖serial |
|---|---|---|---|
| Uno | A4 A5 | 11 12 13 | 0 RX, 1 TX |
| Mega | 20 21 | 51 50 52 | 0 1, 19 18, 17 16, 15 14 |
| ESP32 | 21 22 | 23 19 18 | 3 RX, 1 TX |
