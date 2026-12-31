---
title: Godot
for: [gd]
library: [node, node2d, node3d, characterbody2d, characterbody3d, control, area2d, area3d, rigidbody2d, rigidbody3d, sprite2d]
versions: godot
source: docs.godotengine.org
link: https://docs.godotengine.org/en/stable/classes/
---
# Yaşam döngüsü ve düğümler‖Life cycle and nodes
| kod‖code | ne zaman, ne‖when, what |
|---|---|
| `func _ready(): pass` | çocukları hazır olunca bir kez‖once, when its children are ready |
| `func _process(delta): pass` | her karede‖every frame |
| `func _physics_process(delta): pass` | saniyede 60; hareket burada‖60 per second; move here |
| `func _unhandled_input(e): pass` | arayüzün kullanmadığı girdi‖input the interface did not use |
| `func _exit_tree(): pass` | ağaçtan çıkarken‖when leaving the tree |
| `$Kol/El` | çocuk düğüm; `%Ad` benzersiz adla‖child node; `%Name` by unique name |
| `get_node_or_null("El")` | yoksa null‖null when missing |
| `add_child(n)` | ekler‖adds |
| `queue_free()` | karenin sonunda siler‖deletes at the end of the frame |
| `preload("res://a.tscn").instantiate()` | sahne kopyası‖copy of a scene |
| `get_tree().change_scene_to_file("res://a.tscn")` | sahne değiştirir‖changes the scene |
| `get_tree().get_nodes_in_group("d")` | gruptakiler‖nodes in a group |
| `add_to_group("d")` | gruba katar‖joins a group |

# Hareket, girdi, zaman‖Movement, input, time
| kod‖code | ne yapar‖what it does |
|---|---|
| `Input.is_action_pressed("a")` | basılı; `just_pressed` ilk kare‖held; `just_pressed` first frame |
| `Input.get_axis("sol", "sag")`‖`Input.get_axis("left", "right")` | −1..1 |
| `Input.get_vector("l", "r", "u", "d")` | yön, boyu en çok 1‖direction, length at most 1 |
| `velocity.x = yon * HIZ`‖`velocity.x = dir * SPEED` | `delta` ile çarpma‖do not multiply by `delta` |
| `velocity += get_gravity() * delta` | yer çekimi; `delta` ile‖gravity; with `delta` @4.3 |
| `move_and_slide()` | hareket eder; `is_on_floor()` sonra‖moves; `is_on_floor()` after it |
| `position += v * delta` | çarpışmasız hareket‖movement without collisions |
| `look_at(hedef)`‖`look_at(target)` | yönünü çevirir‖turns towards |
| `global_position` | dünyadaki; `position` üste göre‖in the world; `position` from the parent |
| `await get_tree().create_timer(1.0).timeout` | 1 saniye bekler‖waits 1 second |
| `create_tween().tween_property(self, "scale", v, 0.3)` | yumuşak değişim‖smooth change |
2B'de y aşağı artar; 3B'de ileri −Z'dir‖In 2D y grows downwards; in 3D forward is −Z
Katman: neyim; maske: neye çarparım‖Layer: what I am; mask: what I hit

# Hangi düğüm‖Which node
| düğüm‖node | iş‖use |
|---|---|
| `CharacterBody2D` | kodla yürüyen karakter‖character moved by code |
| `RigidBody2D` | fiziğin yürüttüğü‖moved by physics |
| `StaticBody2D` | duvar, zemin‖wall, floor |
| `Area2D` | giren çıkanı fark eder: `body_entered`‖notices entering: `body_entered` |
| `CollisionShape2D` | şekli; yukarıdakiler ister‖the shape; those above need it |
| `AnimatedSprite2D` | kare kare animasyon‖frame animation |
| `AnimationPlayer` | her özelliği canlandırır‖animates any property |
| `TileMapLayer` | karo haritası; eskisi `TileMap`‖tile map; formerly `TileMap` @4.3 |
| `Camera2D` | izleyen kamera‖following camera |
| `CanvasLayer` | arayüz, kameradan bağımsız‖interface, free of the camera |
| `Timer` | `timeout` sinyali‖`timeout` signal |
| `NavigationAgent2D` | yol bulma‖path finding |
| `MultiplayerSpawner` | ağda kopya oluşturur‖creates copies over the network |
3B karşılıkları sonu 3D ile biter‖The 3D versions end in 3D
