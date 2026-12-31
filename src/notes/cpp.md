---
title: C++
for: [cpp, cc, cxx, hpp, hh, hxx]
versions: c++
source: ISO C++ · cppreference.com
link: https://en.cppreference.com/w/cpp
---
# Kaplar‖Containers
| kap‖container | ne zaman‖when |
|---|---|
| `std::vector<int> v;` | varsayılan seçim‖the default choice |
| `std::array<int, 4> a;` | boyu derlemede belli‖size known at compile time |
| `std::string s;` | metin; bakmak için `string_view`‖text; `string_view` to look at it |
| `std::map<int, int> m;` | sıralı; `unordered_map` daha hızlı‖ordered; `unordered_map` is faster |
| `std::set<int> k;` | tekrarsız‖no duplicates |
| `std::deque<int> d;` | iki uçtan ekleme‖adding at both ends |
| `std::optional<int> o;` | var ya da yok‖present or absent @C++17 |
| `std::variant<int, char> w;` | türlerden biri‖one of the types @C++17 |
| `std::span<int> p;` | dizi parçası, sahibi değil‖a view of an array @C++20 |
## İş‖Task
| `v.push_back(1);` | sona ekler; `emplace_back` yerinde kurar‖adds; `emplace_back` builds in place |
| `m.contains(1);` | anahtar var mı‖is the key there @C++20 |
| `std::erase_if(v, f);` | uyanları siler‖removes the matches @C++20 |
| `std::sort(v.begin(), v.end());` | sıralar‖sorts |
| `std::ranges::sort(v);` | aynısı, kısası‖the same, shorter @C++20 |
| `for (auto& [k, x] : m) {}` | anahtar ve değer‖key and value @C++17 |

# Sahiplik ve sınıflar‖Ownership and classes
| kod‖code | ne‖what |
|---|---|
| `auto p = std::make_unique<int>(5);` | tek sahip, kendi siler‖one owner, deletes it @C++14 |
| `auto p = std::make_shared<int>(5);` | sayaçlı ortak sahip‖shared, counted @C++11 |
| `auto q = std::move(p);` | sahipliği taşır‖moves the ownership @C++11 |
| `const std::string& s` | kopyalamadan oku‖read without copying |
| `std::string&& s` | taşınabilecek geçici‖a temporary to move from @C++11 |
| `virtual void f() = 0;` | alt sınıf yazmalı‖the subclass must write it |
| `void f() override;` | üst sınıftakini değiştirir‖replaces the parent's @C++11 |
| `A(const A&) = delete;` | kopyalamayı kapatır‖turns copying off @C++11 |
| `explicit A(int x);` | gizli dönüşümü engeller‖no hidden conversion |
| `[&](int x) { return x + y; }` | yereli başvuruyla alır; `[=]` kopya‖captures by reference; `[=]` copies @C++11 |
| `static_cast<int>(x)` | açık tür dönüşümü‖explicit conversion |
| `dynamic_cast<B*>(a)` | olmazsa `nullptr`‖`nullptr` if it fails |
Üst sınıfın yıkıcısı `virtual` olmalı‖A base class needs a `virtual` destructor
Beşli kural: yıkıcı, 2 kopya, 2 taşıma; biri varsa hepsi‖Rule of five: destructor, 2 copies, 2 moves; one means all

# Sürüm sürüm: C++11–17‖Version by version: C++11–17
| kod‖code | ne‖what |
|---|---|
| `auto x = f();` | türü bulur‖works out the type @C++11 |
| `for (int x : v) {}` | öğe öğe‖item by item @C++11 |
| `enum class Renk { Al };` | kapsamlı enum‖scoped enum @C++11 |
| `constexpr int k(int x) { return x * x; }` | derlemede hesap‖at compile time @C++11 |
| `[](auto x) { return x; }` | genel lambda‖generic lambda @C++14 |
| `int n = 1'000'000;` | basamak ayracı‖digit separator @C++14 |
| `auto [a, b] = cift;` | parçalara ayırma‖structured binding @C++17 |
| `if (auto it = m.find(1); it != m.end()) {}` | koşulda tanım‖declaration in `if` @C++17 |
| `if constexpr (sizeof(int) == 4) {}` | derlemede dal‖branch at compile time @C++17 |
| `namespace a::b {}` | iç içe ad alanı‖nested namespace @C++17 |
| `std::filesystem::path yol;` | dosya yolları‖file paths @C++17 |

# Sürüm sürüm: C++20–23‖Version by version: C++20–23
| kod‖code | ne‖what |
|---|---|
| `template <std::integral T> T f(T x);` | concept: tür koşulu‖concept: type condition @C++20 |
| `auto operator<=>(const A&) const = default;` | < > == hepsi‖all of < > == @C++20 |
| `std::format("{:.2f}", x)` | biçimli metin‖formatted text @C++20 |
| `v \| std::views::filter(f)` | tembel zincir‖lazy pipeline @C++20 |
| `A a{.x = 1};` | adıyla ilk değer‖initializing by name @C++20 |
| `co_await` | eşyordam‖coroutine @C++20 |
| `import std;` | modül‖module @C++23 |
| `std::println("{}", x);` | biçimli yazma‖formatted printing @C++23 |
| `std::expected<int, Hata> r;`‖`std::expected<int, Err> r;` | değer ya da hata‖value or error @C++23 |
| `x.and_then(f)` | optional zinciri‖chaining optionals @C++23 |
| `void f(this auto& self);` | açık `this`‖explicit `this` @C++23 |
