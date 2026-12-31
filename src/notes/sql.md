---
title: SQL
for: [sql]
source: PostgreSQL 18 · SQLite · MySQL 8.4
link: https://www.postgresql.org/docs/current/sql.html
---
# Sorgu‖Query
Yazılış sırası; işlenişi FROM WHERE GROUP HAVING SELECT ORDER‖The order you write; it runs FROM WHERE GROUP HAVING SELECT ORDER
| parça‖part | ne yapar‖what it does |
|---|---|
| `SELECT a, count(*) AS n` | sütunlar‖columns |
| `FROM t JOIN u ON u.id = t.u_id` | yalnızca eşleşenler‖only the matches |
| `LEFT JOIN u ON u.id = t.u_id` | soldakiler hep, eşi yoksa NULL‖all from the left, NULL if no match |
| `WHERE a > 5 AND b IS NOT NULL` | satır süzer‖filters rows |
| `GROUP BY a` | gruplar‖groups |
| `HAVING count(*) > 1` | grup süzer‖filters groups |
| `ORDER BY n DESC, a` | sıralar‖sorts |
| `LIMIT 10 OFFSET 20` | 21–30. satırlar‖rows 21–30 |
## Koşullar‖Conditions
| `a IN (1, 2)` | biri; `BETWEEN 1 AND 5` uçlar dahil‖one of; `BETWEEN 1 AND 5` with both ends |
| `a LIKE 'x%'` | `%` her şey, `_` tek harf‖`%` anything, `_` one character |
| `EXISTS (SELECT 1 FROM u)` | en az bir satır‖at least one row |
| `coalesce(a, 0)` | NULL ise 0‖0 if NULL |
`a = NULL` hiç doğru olmaz; `a IS NULL` yaz‖`a = NULL` is never true; write `a IS NULL`

# Değiştirme ve ileri sorgu‖Changes and advanced queries
| kod‖code | ne yapar‖what it does |
|---|---|
| `INSERT INTO t (a, b) VALUES (1, 'x');` | ekler‖adds |
| `UPDATE t SET a = 2 WHERE id = 1;` | `WHERE` yoksa hepsi!‖everything without `WHERE`! |
| `DELETE FROM t WHERE id = 1;` | `WHERE` yoksa hepsi!‖everything without `WHERE`! |
| `BEGIN; COMMIT;` | birlikte uygular; `ROLLBACK` geri alır‖applies together; `ROLLBACK` undoes |
| `CREATE INDEX t_a ON t (a);` | a ile aramayı hızlandırır‖speeds up searches by a |
| `ALTER TABLE t ADD COLUMN c INTEGER;` | sütun ekler‖adds a column |
| `WITH x AS (SELECT a FROM t) SELECT * FROM x;` | adlı ara sorgu‖named subquery |
| `SELECT a, row_number() OVER (ORDER BY a) FROM t;` | sıra numarası‖row number |
| `SELECT sum(a) OVER (PARTITION BY b) FROM t;` | grup toplamı‖sum per group |
| `SELECT a FROM t UNION ALL SELECT a FROM u;` | `UNION` tekrarı atar‖`UNION` drops repeats |
## Varsa güncelle (MySQL: `ON DUPLICATE KEY UPDATE`)‖Update if present (MySQL: `ON DUPLICATE KEY UPDATE`)
`INSERT INTO t (id, a) VALUES (1,2) ON CONFLICT (id) DO UPDATE SET a = 2;`
Değeri metne ekleme; parametre kullan: `?` ya da `$1`‖Never paste values into the text; use parameters: `?` or `$1`
