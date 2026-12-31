---
title: NumPy
for: [py, pyi]
library: [numpy]
source: numpy.org/doc
link: https://numpy.org/doc/stable/reference/
---
# Kurma ve biçim‖Creating and shape
| kod‖code | ne‖what |
|---|---|
| `np.array([[1, 2], [3, 4]])` | listeden‖from a list |
| `np.zeros((2, 3))` | sıfırlar; `ones`, `full(b, 7)`‖zeros; `ones`, `full(s, 7)` |
| `np.arange(0, 10, 2)` | 0 2 4 6 8 |
| `np.linspace(0, 1, 5)` | uçlar dahil 5 sayı‖5 numbers with both ends |
| `np.random.default_rng(0).random(3)` | rastgele 0–1‖random 0–1 |
| `a.shape` | (satır, sütun)‖(rows, columns) |
| `a.reshape(-1, 2)` | −1'i kendisi bulur‖works out the −1 |
| `a.T` | satır sütun değişir‖swaps rows and columns |
| `a[:, None]` | yeni eksen‖new axis |
| `a.ravel()` | tek boyut‖one dimension |
| `np.concatenate([a, a], axis=0)` | alt alta; `axis=1` yan yana‖below; `axis=1` side by side |
| `np.stack([a, a])` | yeni eksende‖along a new axis |
| `a.astype(np.float32)` | türü değiştirir‖changes the type |

# Seçme ve hesap‖Selecting and computing
| kod‖code | ne‖what |
|---|---|
| `a[0]` | ilk satır; `a[:, 0]` ilk sütun‖first row; `a[:, 0]` first column |
| `a[a > 2]` | koşula uyanlar‖the ones that match |
| `np.where(a > 2, a, 0)` | uymayan 0‖0 for the rest |
| `a.sum(axis=0)` | sütun toplamları; `axis=1` satır‖column sums; `axis=1` rows |
| `a.mean()` | ortalama; `std`, `min`, `max`‖mean; `std`, `min`, `max` |
| `a.argmax()` | en büyüğün sırası‖index of the largest |
| `np.sort(a, axis=1)` | kopyayı sıralar; `argsort` sıra‖sorts a copy; `argsort` the order |
| `np.unique(a, return_counts=True)` | farklılar ve sayıları‖distinct values and counts |
| `a @ a` | matris çarpımı; `*` öğe öğe‖matrix product; `*` item by item |
| `np.linalg.solve(a, b)` | a x = b |
| `np.allclose(a, a)` | ondalıkta eşitlik‖equality for floats |
Dilim (`a[1:]`) aynı belleği gösterir; kopya için `.copy()`‖A slice (`a[1:]`) shares memory; use `.copy()` for a copy
Yayma: sondan başa boylar eşit ya da 1 olmalı‖Broadcasting: from the last axis, sizes equal or 1
NumPy 2: `np.float_`, `np.Inf`, `np.NaN` yok; `float64`, `inf`, `nan`‖NumPy 2: no `np.float_`, `np.Inf`, `np.NaN`; `float64`, `inf`, `nan`
