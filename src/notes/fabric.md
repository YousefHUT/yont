---
title: Fabric
for: [fabric]
versions: minecraft
source: docs.fabricmc.net/develop
link: https://docs.fabricmc.net/develop/
---
# Kayıt ve başlangıç‖Registering and startup
| kod‖code | ne yapar‖what it does |
|---|---|
| `class M implements ModInitializer {}` | giriş; `onInitialize()` yaz‖entry; write `onInitialize()` |
| `class C implements ClientModInitializer {}` | yalnızca istemci‖client only |
| `Registry.register(BuiltInRegistries.ITEM, id, item)` | kaydeder‖registers |
| `new BlockItem(block, new Item.Properties())` | bloğun eşyası‖item of a block |
| `ResourceKey.create(Registries.ITEM, id)` | kayıt anahtarı‖registry key |
| `FabricLoader.getInstance().isModLoaded("x")` | mod yüklü mü‖is a mod loaded |
`onInitialize` içinde `ModItems.initialize()` çağır ki sınıf yüklensin‖Call `ModItems.initialize()` in `onInitialize` so the class loads

## `fabric.mod.json`
| alan‖field | ne‖what |
|---|---|
| `"entrypoints": {"main": ["a.M"]}` | `client`, `server` da‖also `client`, `server` |
| `"mixins": ["x.mixins.json"]` | mixin listeleri‖mixin lists |
| `"accessWidener": "x.accesswidener"` | erişim açma‖access widening |
| `"environment": "*"` | `client` ya da `server`‖`client` or `server` |

# Olaylar‖Events
| kod‖code | ne zaman‖when |
|---|---|
| `AttackBlockCallback.EVENT.register(f)` | bloğa vurunca‖a block is hit |
| `UseBlockCallback.EVENT.register(f)` | bloğa sağ tıklayınca‖a block is right-clicked |
| `ServerTickEvents.END_SERVER_TICK.register(s -> {});` | her tik‖every tick |
| `CommandRegistrationCallback.EVENT.register(f)` | komut eklemek için‖to add commands |
| `LootTableEvents.MODIFY.register(f)` | ganimet değiştirmek için‖to change loot |
`PASS`: sıradaki dinleyiciye geç · `SUCCESS` ve `FAIL`: burada bitir‖`PASS`: go on to the next listener · `SUCCESS` and `FAIL`: stop here

# Ağ‖Networking
| kod‖code | ne yapar‖what it does |
|---|---|
| `record P(int id) implements CustomPacketPayload {}` | taşınan veri‖the data sent |
| `new CustomPacketPayload.Type<>(id)` | kimliği‖its id |
| `StreamCodec.composite(ByteBufCodecs.VAR_INT, P::id, P::new)` | yazma/okuma‖codec |
| `ServerPlayNetworking.send(player, new P(1));` | istemciye‖to the client |
| `ClientPlayNetworking.send(new P(1));` | sunucuya‖to the server |
| `ServerPlayNetworking.registerGlobalReceiver(P.TYPE, f);` | alır‖receives |
Tür iki tarafta da kaydedilir; gelen veriyi sunucuda denetle‖Register the type on both sides; check incoming data on the server

# Erişim açma‖Access widening
```
accessWidener v2 named
accessible class net/minecraft/a/B
accessible method net/minecraft/a/B f (I)V
extendable class net/minecraft/a/B
mutable field net/minecraft/a/B n I
```
`accessible` açar · `extendable` miras aldırır · `mutable` `final`'ı kaldırır‖`accessible` opens · `extendable` allows subclasses · `mutable` drops `final`
`build.gradle` içinde `loom { accessWidenerPath = … }` ile gösterilir‖Point to it with `loom { accessWidenerPath = … }` in `build.gradle`

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `ItemGroupEvents.modifyEntriesEvent(tab)` | yaratıcı sekme‖creative tab @<26.1 |
| `CreativeModeTabEvents.modifyOutputEvent(tab)` | yeni adı‖its new name @26.1 |
| `HudRenderCallback.EVENT.register(f)` | ekran üstü çizim‖HUD drawing @<1.21.6 |
| `HudElementRegistry.addLast(id, element);` | yerine gelen‖what replaced it @1.21.6 |
| `PayloadTypeRegistry.playS2C()` | tersi `playC2S`‖reverse `playC2S` @<26.1 |
| `PayloadTypeRegistry.clientboundPlay()` | tersi `serverboundPlay`‖reverse `serverboundPlay` @26.1 |
| `KeyBindingHelper.registerKeyBinding(k)` | tuş ekler‖adds a key @<26.1 |
| `KeyMappingHelper.registerKeyMapping(k)` | yeni adı‖its new name @26.1 |
