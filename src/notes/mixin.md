---
title: Mixin
library: [spongepowered]
source: docs.fabricmc.net/develop/mixins · SpongePowered Mixin
link: https://docs.fabricmc.net/develop/mixins/accessors
---
# Araya girme‖Injecting
```
@Mixin(Player.class)
abstract class PlayerMixin {
  @Inject(method = "tick", at = @At("HEAD"))
  private void mod$tick(CallbackInfo ci) {
    Player self = (Player) (Object) this;
  }
}
```
| kod‖code | ne yapar‖what it does |
|---|---|
| `@At("HEAD")` | en başta; `"TAIL"` sonda‖at the start; `"TAIL"` at the end |
| `@At("RETURN")` | her `return`'den önce‖before every `return` |
| `@At(value = "INVOKE", target = "La/B;f(I)V")` | bu çağrıdan önce‖before this call |
| `cancellable = true` | sonra `ci.cancel()` yöntemi bitirir‖then `ci.cancel()` ends the method |
| `CallbackInfoReturnable<Boolean> cir` | değer dönen yöntemde‖when it returns a value |
| `cir.setReturnValue(true);` | dönen değeri belirler ve bitirir‖sets the result and ends |

# Öteki yollar‖Other ways
| kod‖code | ne yapar‖what it does |
|---|---|
| `@Shadow private int hp;` | hedefin alanı ya da yöntemi‖the target's field or method |
| `@Unique private int mod$n;` | eklediğin üye; adına önek koy‖your own member; prefix it |
| `@Accessor("hp") int mod$getHp();` | gizli alanı okur; `interface` içinde‖reads a hidden field; in an `interface` |
| `@Invoker("f") void mod$f(int a);` | gizli yöntemi çağırır‖calls a hidden method |
| `((HpAccessor) player).mod$getHp()` | kullanımı‖how to use it |
| `@ModifyArg` | çağrının bir argümanını değiştirir‖changes one argument of a call |
| `@ModifyVariable` | yerel değişkeni değiştirir‖changes a local variable |
| `@Redirect` | çağrının yerine geçer; iki mod çakışır‖replaces a call; two mods clash |
| `@Overwrite` | yöntemi bütünüyle değiştirir; son çare‖replaces the method; last resort |
MixinExtras: `@WrapOperation` birden çok modla birlikte çalışır‖MixinExtras: `@WrapOperation` works with many mods at once

# Liste ve hatalar‖The list and errors
| yer‖where | ne‖what |
|---|---|
| `"package": "a.b.mixin"` | bu pakette başka sınıf kullanılamaz‖no other class may be used from it |
| `"mixins": ["PlayerMixin"]` | iki tarafta‖both sides |
| `"client": ["HudMixin"]` | yalnızca istemci; yoksa sunucu çöker‖client only; else servers crash |
| `"required": true` | uygulanamazsa oyun durur‖the game stops if it fails |
| `-Dmixin.debug.export=true` | sonucu `.mixin.out` klasörüne yazar‖writes the result to `.mixin.out` |
`InvalidInjectionException`: yöntem adı ya da `@At` hedefi bulunamadı‖`InvalidInjectionException`: the method or `@At` target was not found
Listede yazmayan mixin hiç uygulanmaz; yont başlatırken söyler‖A mixin missing from the list never applies; yont warns at start
