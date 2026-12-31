---
title: Minecraft
for: [fabric, neoforge, forge]
versions: minecraft
source: docs.neoforged.net · docs.fabricmc.net · NeoForge primers
link: https://docs.neoforged.net/
---
# Dünya, blok, eşya‖World, blocks, items
| kod‖code | ne yapar‖what it does |
|---|---|
| `level.isClientSide()` | istemcide true; mantık sunucudadır‖true on the client; logic is not there |
| `level.getBlockState(pos)` | bloğun durumu; `.is(Blocks.DIRT)`‖the block's state; `.is(Blocks.DIRT)` |
| `level.setBlock(pos, state, 3);` | 3: komşulara ve istemciye bildirir‖3: tells neighbours and clients |
| `level.setBlockAndUpdate(pos, state);` | aynısı, 3 ile‖the same with 3 |
| `state.getValue(FACING)` | özellik; `setValue` yeni durum verir‖property; `setValue` gives a new state |
| `level.getBlockEntity(pos)` | yoksa null‖null when there is none |
| `be.setChanged();` | kaydedilmesi gerektiğini söyler‖marks it for saving |
| `new ItemStack(Items.APPLE, 3)` | boşluk için `isEmpty()`‖use `isEmpty()` for none |
| `stack.shrink(1);` | bir eksiltir; `grow(1)` artırır‖one less; `grow(1)` adds |
| `player.getItemInHand(hand)` | eldeki eşya‖the held item |
| `entity.hurt(level.damageSources().generic(), 2f)` | 2 = bir kalp‖2 = one heart |
| `level.addFreshEntity(entity);` | varlığı dünyaya koyar‖puts an entity in the world |
| `player.displayClientMessage(text, true);` | true: alttaki çubukta‖true: in the action bar |
| `Component.translatable("item.mod.x")` | `lang/en_us.json`'dan‖from `lang/en_us.json` |
20 tik = 1 saniye · konum `BlockPos`, tam nokta `Vec3`‖20 ticks = 1 second · `BlockPos` is a block, `Vec3` a point
Yarn adları başkadır: `World`, `Item.Settings`, `Text.literal`‖Yarn uses other names: `World`, `Item.Settings`, `Text.literal`

# Kaynak dosyaları‖Resource files
| yer‖path | ne‖what |
|---|---|
| `assets/<mod>/lang/en_us.json` | adlar: `"item.<mod>.x": "X"`‖names: `"item.<mod>.x": "X"` |
| `assets/<mod>/textures/item/x.png` | 16×16 görsel‖16×16 image |
| `assets/<mod>/models/item/x.json` | eşya modeli‖item model |
| `assets/<mod>/items/x.json` | hangi model; yoksa eşya mor-siyah‖which model; purple without it @1.21.4 |
| `assets/<mod>/blockstates/x.json` | durum → blok modeli‖state → block model |
| `data/<mod>/recipe/x.json` | tarif; eskisi `recipes`‖recipe; was `recipes` @1.21 |
| `data/<mod>/loot_table/blocks/x.json` | yoksa blok düşmez‖without it nothing drops @1.21 |
| `data/minecraft/tags/block/mineable/pickaxe.json` | kazmayla‖by pickaxe @1.21 |
Mor-siyah kare: model ya da görsel bulunamadı; `latest.log`'a bak‖Purple and black: model or image not found; read `latest.log`

# Oyunda dene‖Try it in game
| komut‖command | ne yapar‖what it does |
|---|---|
| `/give @s mod:x` | eşyayı verir‖gives the item |
| `/reload` | `data/` dosyalarını yeniler‖reloads `data/` files |
| `F3+T` | `assets/` dosyalarını yeniler‖reloads `assets/` files |
| `F3+H` | eşya kimliklerini gösterir‖shows item ids |
| `F3+B` | çarpışma kutularını gösterir‖shows hitboxes |
| `/tp @s 0 100 0` | ışınlar‖teleports |
| `/setblock ~ ~ ~ mod:x` | durduğun yere blok‖block where you stand |
| `/data get entity @s` | varlığın verisi‖data of an entity |
Kodu `Ctrl+F5` ile başlat, değiştirip kaydet: oyun kapanmadan işler‖Start with `Ctrl+F5`, edit and save: it applies while the game runs
Yeni yöntem ya da alan eklersen oyunu yeniden başlatman gerekir‖Adding a method or field needs a restart

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `new ResourceLocation("mod", "x")` | kurucusu sonra gizlendi‖the constructor was hidden later @<1.21 |
| `stack.getOrCreateTag()` | yerine veri bileşenleri‖replaced by data components @<1.20.5 |
| `stack.set(TYPE, value);` | `get`, `has`, `update` da‖also `get`, `has`, `update` @1.20.5 |
| `ResourceLocation.fromNamespaceAndPath("mod", "x")` | kimlik‖id @1.21 |
| `BuiltInRegistries.ITEM.getValue(id)` | eskisi `get`‖was `get` @1.21.2 |
| `new Item.Properties().setId(key)` | yazılmazsa çöker‖crashes without it @1.21.2 |
| `InteractionResult.SUCCESS` | `ItemInteractionResult` kalktı‖`ItemInteractionResult` is gone @1.21.2 |
| `new Item.Properties().sword(m, 3f, -2.4f)` | `SwordItem` yerine‖replaces `SwordItem` @1.21.5 |
| `loadAdditional(ValueInput in)` | `CompoundTag` yerine‖replaces `CompoundTag` @1.21.6 |
| `level.isClientSide` | alan gizlendi, yöntemi kullan‖field is private now @<1.21.9 |
| `Identifier.fromNamespaceAndPath("mod", "x")` | yeni ad‖new name @1.21.11 |
| `GuiGraphicsExtractor` | eskisi `GuiGraphics`‖was `GuiGraphics` @26.1 |
