---
title: NeoForge
for: [neoforge]
versions: minecraft
source: docs.neoforged.net/docs
link: https://docs.neoforged.net/docs/gettingstarted/
---
# Kayıt ve başlangıç‖Registering and startup
| kod‖code | ne yapar‖what it does |
|---|---|
| `@Mod("id") class M { M(IEventBus bus, ModContainer c) {} }` | giriş‖entry |
| `@Mod(value = "id", dist = Dist.CLIENT)` | yalnızca istemci‖client only |
| `DeferredRegister.createItems("id")` | `createBlocks` da‖also `createBlocks` |
| `DeferredRegister.create(BuiltInRegistries.X, "id")` | öteki kayıtlar‖other registries |
| `ITEMS.register(bus);` | unutulursa hiçbir şey eklenmez‖forget it and nothing is added |
| `ITEMS.registerSimpleItem("x")` | düz eşya‖plain item |
| `ITEMS.registerItem("x", MyItem::new)` | kendi sınıfınla‖with your own class |
| `ITEMS.registerSimpleBlockItem(BLOCK)` | bloğun eşyası‖item of a block |
| `BLOCK.get()` | kayıt bitmeden çağrılırsa hata‖fails before registering is done |

# Olaylar‖Events
| kod‖code | ne yapar‖what it does |
|---|---|
| `@EventBusSubscriber(modid = "id") class E {}` | sınıfı bağlar‖hooks it up |
| `@SubscribeEvent static void f(LivingDeathEvent e) {}` | static olmalı‖must be static |
| `NeoForge.EVENT_BUS.addListener(M::f);` | oyun olayları‖game events |
| `bus.addListener(M::f);` | kayıt ve kurulum olayları‖registering and setup events |
| `e.setCanceled(true);` | `ICancellableEvent` ise durdurur‖stops an `ICancellableEvent` |
| `BuildCreativeModeTabContentsEvent` | yaratıcı sekmeye ekleme‖adding to creative tabs |
Yanlış veriyoluna bağlanan dinleyici açılışta hata verir‖A listener on the wrong bus fails at startup

# Veri ve ağ‖Data and networking
| kod‖code | ne yapar‖what it does |
|---|---|
| `AttachmentType.builder(() -> 0).serialize(Codec.INT).build()` | ek veri‖extra data |
| `player.getData(MANA)` | `setData`, `hasData` da‖also `setData`, `hasData` |
| `event.registrar("1")` | `RegisterPayloadHandlersEvent` içinde‖in `RegisterPayloadHandlersEvent` |
| `registrar.playToServer(P.TYPE, P.CODEC, M::f);` | tersi `playToClient`‖reverse `playToClient` |
| `PacketDistributor.sendToPlayer(player, new P(1));` | istemciye‖to a client |
| `context.enqueueWork(() -> {});` | ağdan oyun iş parçacığına‖from network to game thread |
| `new ModConfigSpec.Builder()` | ayar dosyası‖settings file |
| `ModList.get().isLoaded("x")` | mod yüklü mü‖is a mod loaded |

# Erişim açma‖Access transformers
```
public net.minecraft.a.B
public net.minecraft.a.B n
public net.minecraft.a.B f(I)V
public-f net.minecraft.a.B
```
Dosya: `META-INF/accesstransformer.cfg` · `-f` `final`'ı kaldırır‖File: `META-INF/accesstransformer.cfg` · `-f` drops `final`
Yöntem, imzasıyla yazılır: `(ILjava/lang/String;)V`‖Methods need their descriptor: `(ILjava/lang/String;)V`

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `bus = EventBusSubscriber.Bus.MOD` | sonra kendisi seçer‖chosen by itself later @<1.21.6 |
| `ITEMS.registerSimpleItem("x", new Item.Properties())` | @<1.21.11 |
| `ITEMS.registerSimpleItem("x", p -> p.stacksTo(1))` | @1.21.11 |
| `new DirectionalPayloadHandler<>(client, server)` | iki yön‖both ways @<1.21.8 |
| `RegisterClientPayloadHandlersEvent` | istemci tarafı ayrı‖client side apart @1.21.8 |
| `PacketDistributor.sendToServer(p);` | sunucuya‖to the server @<1.21.8 |
| `ClientPacketDistributor.sendToServer(p);` | sunucuya‖to the server @1.21.8 |
| `GatherDataEvent` | veri üretimi; `runData`‖data generation; `runData` @<1.21.4 |
| `GatherDataEvent.Client` | `runClientData` @1.21.4 |
