---
title: C
for: [c, h]
versions: c
source: ISO C · cppreference.com
link: https://en.cppreference.com/w/c
---
# Türler ve sınırlar‖Types and limits
| tür‖type | bayt‖bytes | printf | aralık‖range |
|---|---|---|---|
| `char` | 1 | %c %d | işareti sisteme bağlı‖sign depends on the system |
| `short` | 2 | %hd | ±32 767 |
| `int` | 4 | %d %u | ±2 147 483 647 |
| `long` | 8 (Windows 4) | %ld %lu | |
| `long long` | 8 | %lld %llu | ±9.2×10¹⁸ @C99 |
| `size_t` | 8 | %zu | boyut ve sıra, işaretsiz‖sizes, unsigned |
| `float` | 4 | %f %g | 7 basamak‖7 digits |
| `double` | 8 | %f %g | 15 basamak‖15 digits |
| `int32_t` | 4 | PRId32 | tam 32 bit; `stdint.h`‖exactly 32 bits; `stdint.h` @C99 |
| `bool` | 1 | %d | `stdbool.h`; C23'te gömülü‖`stdbool.h`; built in since C23 @C99 |
| `void *` | 8 | %p | her adres‖any address |
İşaretsiz ile işaretli karşılaştırılırsa işaretli işaretsize döner‖Comparing signed with unsigned turns the signed one unsigned

# İşaretçiler ve bellek‖Pointers and memory
| kod‖code | ne‖what |
|---|---|
| `int *p = &x;` | x'in adresi; `*p` değeri‖address of x; `*p` its value |
| `p[i]` | `*(p + i)` ile aynı‖same as `*(p + i)` |
| `s->a` | `(*s).a` ile aynı‖same as `(*s).a` |
| `const int *p` | değer değişmez‖the value is constant |
| `int *const p` | işaretçi değişmez‖the pointer is constant |
| `int (*f)(int)` | fonksiyon işaretçisi‖pointer to a function |
| `int *v = malloc(n * sizeof *v);` | yer ayırır; `NULL` olabilir‖allocates; may be `NULL` |
| `calloc(n, sizeof *v)` | sıfırlanmış yer‖zeroed memory |
| `realloc(v, m)` | başarısızsa eskisi durur‖on failure the old one stays |
| `free(v)` | bir kez; sonra kullanma‖once; do not use it after |
| `sizeof a / sizeof a[0]` | öğe sayısı; parametrede olmaz‖item count; not for parameters |
Metnin sonunda `\0` vardır; yeri `strlen(s) + 1`‖Text ends with `\0`; it needs `strlen(s) + 1`
Taşan işaretli sayı ve sınır dışı erişim: tanımsız davranış‖Signed overflow and access out of bounds: undefined behavior

# İşleç önceliği‖Operator precedence
Yukarıdaki önce işlenir‖The upper ones bind first
| işleç‖operator | yön‖direction |
|---|---|
| `() [] -> . x++ x--` | → |
| `! ~ ++x --x -x *p &x (tür) sizeof`‖`! ~ ++x --x -x *p &x (type) sizeof` | ← |
| `* / %` | → |
| `+ -` | → |
| `<< >>` | → |
| `< <= > >=` | → |
| `== !=` | → |
| `&` | → |
| `^` | → |
| `\|` | → |
| `&&` | → |
| `\|\|` | → |
| `?: = += -=` | ← |
`a & b == c` aslında `a & (b == c)`; parantez koy‖`a & b == c` means `a & (b == c)`; add parentheses

# Sürüm sürüm‖Version by version
| kod‖code | ne‖what |
|---|---|
| `struct A a = {.x = 1};` | adıyla ilk değer‖initializing by name @C99 |
| `(int[]){1, 2}` | adsız dizi‖unnamed array @C99 |
| `for (int i = 0; i < n; i++) {}` | döngüde tanım‖declaration in the loop @C99 |
| `_Static_assert(sizeof(int) == 4, "");` | derlemede denetim‖checked while compiling @C11 |
| `_Generic(x, int: 1, default: 0)` | türe göre seçim‖choice by type @C11 |
| `_Atomic int n;` | bölünmez değişken‖atomic variable @C11 |
| `int *p = nullptr;` | tür güvenli boş adres‖typed null pointer @C23 |
| `auto x = 5;` | türü bulur‖works out the type @C23 |
| `constexpr int N = 5;` | derleme sabiti‖compile-time constant @C23 |
| `int b = 0b1010;` | ikili sayı‖binary number @C23 |
| `[[nodiscard]] int f(void);` | sonucu atma uyarısı‖warns if the result is dropped @C23 |
| `int v[3] = {};` | boş ilk değer: hepsi 0‖empty initializer: all 0 @C23 |
`-std=c23` ile seçilir; GCC 15'ten beri varsayılan C23‖Chosen with `-std=c23`; C23 is the default since GCC 15
