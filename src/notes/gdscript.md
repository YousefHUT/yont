---
title: GDScript
for: [gd]
versions: godot
source: docs.godotengine.org
link: https://docs.godotengine.org/en/stable/tutorials/scripting/gdscript/gdscript_basics.html
---
# Dil‖Language
| kod‖code | ne‖what |
|---|---|
| `var can := 5` | türü değerden‖type from the value |
| `var can: int = 5` | açık tür‖explicit type |
| `const HIZ = 200.0` | sabit‖constant |
| `@export var hiz := 200.0` | düzenleyicide görünür‖shown in the editor |
| `@export_range(0, 10) var x := 1` | sürgüyle‖with a slider |
| `@onready var ses = $Ses` | sahne hazır olunca‖when the scene is ready |
| `signal vuruldu(hasar: int)` | sinyal‖signal |
| `vuruldu.emit(5)` | yayar‖sends it |
| `vuruldu.connect(_on_vuruldu)` | bağlar‖connects |
| `await vuruldu` | sinyali bekler‖waits for the signal |
| `enum Hal { DUR, KOS }` | 0, 1 |
| `for i in range(3): pass` | 0 1 2 |
| `match x:` | desene göre; `_:` kalanı‖by pattern; `_:` the rest |
| `var f = func(a): return a * 2` | lambda; `f.call(3)` |
| `x if kosul else y` | koşullu değer‖conditional value |
| `super()` | üst sınıfın aynı fonksiyonu‖the parent's same function |

# Koleksiyon, metin, sayı‖Collections, text, numbers
| kod‖code | ne yapar‖what it does |
|---|---|
| `var v: Array[int] = [1, 2]` | türlü dizi‖typed array |
| `v.append(3)` | ekler; `erase` değeri siler‖adds; `erase` removes a value |
| `v.filter(func(x): return x > 1)` | süzer; `map`, `reduce`‖filters; `map`, `reduce` |
| `v.pick_random()` | rastgele öğe‖random item |
| `d.get("a", 0)` | yoksa 0‖0 when missing |
| `for k in d: pass` | anahtarlar‖keys |
| `"%d / %.1f" % [3, 2.5]` | biçimler‖formats |
| `str(x)` | metne çevirir; `int(s)`‖to text; `int(s)` |
| `randi_range(1, 6)` | uçlar dahil; `randf_range`‖both ends included; `randf_range` |
| `clampf(x, 0, 1)` | sınırlar‖keeps within limits |
| `lerpf(a, b, 0.1)` | arasında; `move_toward` sabit adım‖between; `move_toward` fixed step |
| `7 / 2` | 3: tam sayı bölmesi; `7 / 2.0`‖3: integer division; `7 / 2.0` |

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `static var n := 0` | sınıfın ortak değişkeni‖variable shared by the class @4.1 |
| `for x: int in v: pass` | döngüde tür‖type in a loop @4.2 |
| `var d: Dictionary[String, int]` | türlü sözlük‖typed dictionary @4.4 |
| `@export_tool_button("Yap") var b = f` | düzenleyicide düğme‖button in the editor @4.4 |
| `@abstract class A:` | türetilmesi gereken sınıf‖class that must be extended @4.5 |
| `func f(...args: Array): pass` | değişken sayıda argüman‖any number of arguments @4.5 |
## Godot 3'ten 4'e‖From Godot 3 to 4
| 3 | 4 |
|---|---|
| `export var x` | `@export var x` |
| `onready var x` | `@onready var x` |
| `yield(x, "bitti")` | `await x.bitti` |
| `emit_signal("a", 1)` | `a.emit(1)` |
| `KinematicBody2D` | `CharacterBody2D` |
| `move_and_slide(hiz)` | `velocity = hiz`, `move_and_slide()` |
| `instance()` | `instantiate()` |
| `Tween` düğümü‖`Tween` node | `create_tween()` |
