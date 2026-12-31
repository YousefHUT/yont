---
title: Zig
for: [zig, zon]
versions: zig
source: ziglang.org/documentation · release notes
link: https://ziglang.org/documentation/master/
---
# Türler ve bellek‖Types and memory
| kod‖code | ne yapar‖what it does |
|---|---|
| `const x: u32 = 5;` | değişmez; `var` değişir‖fixed; `var` can change |
| `var b: [256]u8 = undefined;` | içi boş dizi‖array left unset |
| `const a = [_]u8{ 1, 2, 3 };` | boyu sayılır‖length is counted |
| `const s: []const u8 = "abc";` | metin bayt dilimidir‖text is a slice of bytes |
| `const d = a[1..3];` | dilim: adres ve boy‖slice: address and length |
| `const p: *u32 = &x;` | işaretçi; değeri `p.*`‖pointer; its value is `p.*` |
| `const o: ?u8 = null;` | boş olabilir‖may be null |
| `const n: usize = @intCast(x);` | sığmazsa hata ayıklamada durur‖stops in debug if too big |
| `const t: u8 = @truncate(x);` | alt bitleri alır‖keeps the low bits |
| `const f: f32 = @floatFromInt(x);` | tersi `@trunc`‖reverse `@trunc` |
| `const y = a +% b;` | taşınca döner; `+\|` sınırda kalır‖wraps; `+\|` stays at the limit |
| `const e = std.mem.eql(u8, a, b);` | metin karşılaştırma‖compares text |
| `const p = try gpa.alloc(u8, 10);` | hemen altına `defer`‖`defer` right below |
| `defer gpa.free(p);` | tek nesne: `create`, `destroy`‖one object: `create`, `destroy` |
Taşma ve sınır dışı erişim hata ayıklama derlemesinde durdurur‖Overflow and out of range access stop a debug build

# Hata ve akış‖Errors and flow
| kod‖code | ne yapar‖what it does |
|---|---|
| `fn f() !u8 { return error.Bad; }` | değer ya da hata‖a value or an error |
| `const x = try f();` | hatayı yukarı verir‖passes the error up |
| `const x = f() catch 0;` | hatada bu değer‖this value on an error |
| `f() catch \|e\| return e;` | hatayı adlandırır‖names the error |
| `const x = o orelse return;` | null ise‖when null |
| `if (o) \|x\| { _ = x; }` | null değilse x‖x when not null |
| `while (it.next()) \|x\| { _ = x; }` | null olana kadar‖until null |
| `for (v, 0..) \|x, i\| { _ = x; _ = i; }` | öğe ve sıra‖item and index |
| `for (v) \|*x\| x.* += 1;` | yerinde değiştirir‖changes in place |
| `const s = switch (x) { 0...9 => 1, else => 2 };` | `...` sonu içerir‖`...` includes the end |
| `const y = b: { break :b 5; };` | bloktan değer‖value out of a block |
| `defer f();` | bloktan çıkarken, tersten‖when leaving, in reverse |
| `errdefer f();` | yalnızca hatayla çıkarken‖only when leaving with an error |

# Yapı ve derleme zamanı‖Structs and comptime
| kod‖code | ne yapar‖what it does |
|---|---|
| `const T = struct { a: u32 = 1 };` | varsayılan değer‖default value |
| `const t: T = .{ .a = 2 };` | türü soldan alır‖takes the type from the left |
| `const R = enum { red, blue };` | değeri `.red`; adı `{t}`‖value `.red`; name `{t}` |
| `const U = union(enum) { n: i64, s: []const u8 };` | biri dolu‖one is set |
| `switch (u) { .n => \|n\| f(n), .s => {} }` | içindekini alır‖takes what is inside |
| `fn f(comptime T: type, a: T) T { return a; }` | genel‖generic |
| `fn L(comptime T: type) type { return []T; }` | tür üretir‖makes a type |
| `fn f(x: anytype) void { _ = x; }` | her tür‖any type |
| `test "ad" { try f(); }`‖`test "name" { try f(); }` | `zig test a.zig` |
| `try std.testing.expectEqual(4, x);` | beklenen önce‖expected first |
İlk parametresi kendi türü olan fonksiyon `t.f()` ile çağrılır‖A function whose first parameter is its own type is called as `t.f()`

# Yazdırma ve biçim‖Printing and formats
| biçim‖format | yazar‖prints | biçim‖format | yazar‖prints |
|---|---|---|---|
| `{d}` | sayı‖number | `{s}` | metin‖text |
| `{x}` | onaltılık‖hexadecimal | `{q}` | tırnaklı metin‖quoted text |
| `{b}` | ikilik‖binary | `{c}` | harf‖character |
| `{d:.2}` | iki ondalık‖two decimals | `{t}` | enum ya da hata adı‖enum or error name |
| `{d:0>5}` | `00042` | `{any}` | her tür‖any type |
| `{s:<5}` | sola yaslı‖left-aligned | `{?}` | boş olabilen‖optional |
`std.debug.print("{d}\n", .{x})` hata akışına yazar‖`std.debug.print("{d}\n", .{x})` writes to stderr

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `for (a, b) \|x, y\| {}` | ikisi birlikte‖both together @0.11 |
| `const x, const y = f();` | parçalara ayırır‖takes apart @0.12 |
| `var v: std.ArrayList(u8) = .empty;` | `v.append(gpa, 1)` @0.15 |
| `w.interface.flush()` | yazmayı bitirir‖finishes writing @0.15 |
| `pub fn main(init: std.process.Init) !void {}` | `init.gpa`, `init.io` @0.16 |
| `std.Io.File.stdout().writer(io, &buf)` | çıktı `io` ister‖output needs `io` @0.16 |
| `const z: [9]u8 = @splat(0);` | `**` kalktı‖`**` was removed @0.17 |
| `@backingInt(e)` | `@intFromEnum`'un yeni adı‖new name of `@intFromEnum` @0.17 |
| `gpa.print("{d}", .{x})` | `fmt.allocPrint` yerine‖replaces `fmt.allocPrint` @0.17 |
| `const c = @cImport({});` | C başlığı; sonra `build.zig`‖C header; then `build.zig` @<0.17 |
Zig 1.0 olmadı: her ara sürüm eski kodu bozabilir‖Zig is not 1.0 yet: any minor version can break old code
