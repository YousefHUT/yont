---
title: Git
for: [gitignore, gitattributes, gitconfig]
source: git-scm.com/docs
link: https://git-scm.com/docs
---
# Her gün‖Every day
| komut‖command | ne yapar‖what it does |
|---|---|
| `git status -sb` | kısa durum ve dal‖short status and branch |
| `git add -p` | parça parça hazırlar‖stages piece by piece |
| `git diff --staged` | hazırlanmışların farkı‖difference of what is staged |
| `git commit -m "ileti"`‖`git commit -m "message"` | kaydeder‖records |
| `git log --oneline --graph --all` | bütün dallar‖all branches |
| `git log -p -- dosya`‖`git log -p -- file` | dosyanın geçmişi‖history of a file |
| `git blame dosya`‖`git blame file` | satırı kim değiştirdi‖who changed each line |
| `git switch -c yeni`‖`git switch -c new` | dal açar ve geçer‖creates a branch and moves there |
| `git switch -` | önceki dal‖previous branch |
| `git pull --rebase` | alır, seninkileri üste koyar‖gets, puts yours on top |
| `git push -u origin HEAD` | yeni dalı gönderir‖sends a new branch |
| `git stash -u` | değişiklikleri kenara koyar‖puts changes aside |
| `git stash pop` | geri alır‖brings them back |

# Geri alma‖Undoing
| durum‖situation | komut‖command |
|---|---|
| Kaydedilmemiş değişikliği at (geri gelmez)‖Drop an unsaved change (for good) | `git restore a` |
| Hazırlıktan çıkar‖Unstage | `git restore --staged a` |
| Son commit'i düzelt‖Fix the last commit | `git commit --amend` |
| Son commit'i aç, dosyalar kalsın‖Undo the last commit, keep files | `git reset --soft HEAD~1` |
| Gönderilmiş commit'i tersle‖Reverse a pushed commit | `git revert <commit>` |
| Eski hâlinden dosya al‖Get a file from the past | `git restore -s <commit> a` |
| Kaybolanı bul‖Find something lost | `git reflog` |
| Birleştirmeden vazgeç‖Give up a merge | `git merge --abort` |
| Yalnız bir commit'i al‖Take a single commit | `git cherry-pick <commit>` |
| Hatayı getiren commit'i ara‖Find the commit with the bug | `git bisect start` |
Gönderilmiş commit'te `amend`, `reset`, `rebase` yapma‖Do not `amend`, `reset` or `rebase` pushed commits

# .gitignore
| satır‖line | anlamı‖meaning |
|---|---|
| `*.log` | her yerdeki .log‖every .log |
| `build/` | adı build olan her klasör‖every folder named build |
| `/build` | yalnızca kökteki‖only at the root |
| `a/**/b` | aradaki her derinlik‖any depth in between |
| `!onemli.log`‖`!keep.log` | bunu yok sayma‖do not ignore this one |
| `# not`‖`# note` | açıklama‖comment |
Klasör yok sayıldıysa içindeki `!` ile geri gelmez‖Nothing inside an ignored folder comes back with `!`
Zaten izlenen dosya: `git rm --cached a`‖A file already tracked: `git rm --cached a`
