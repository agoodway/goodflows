## MODIFIED Requirements

### Requirement: Git facts describe HEAD against the target
Refs: G2, D4, D7
The CLI SHALL report a `git-facts/1` document to `POST .../change-requests/<N>/git-facts` with `head`, `target` (`branch`, `merge_base`), `commits` from the merge base to HEAD oldest first (`sha`, `parents`, `changed_files` against the first parent) and `diff.files` from the merge base to HEAD. The target commit SHALL be `origin/<target>`, else the local `<target>`. `diff.patch_id` SHALL be the first field `git patch-id --verbatim` prints for `git diff --binary <merge base> <head>`, run with attributes read from the head (`--attr-source=<head>`, `core.attributesFile=/dev/null`), `core.quotePath=true`, `diff.suppressBlankEmpty=false`, `--no-color`, `--no-ext-diff`, `--no-textconv`, `--no-renames`, `--diff-algorithm=myers`, `--indent-heuristic`, `--unified=3`, `--inter-hunk-context=0`, `--src-prefix=a/`, `--dst-prefix=b/`, `--no-relative`, `--submodule=short` and `--ignore-submodules=none`, so the user's git config and worktree attributes cannot change it. The CLI SHALL leave `diff.patch_id` out when the diff has no patch text. When git cannot compute it, such as git older than 2.41, the CLI SHALL leave it out and print one warning on stderr, starting `goodflows: warning: could not fingerprint the diff (git 2.41 or later computes it); reporting git facts without diff.patch_id` and saying that this head's answers do not carry on an identical diff, not that no answers carry, and still report. When the server answers `422` with `has an unknown field` on `diff` to a document with `diff.patch_id`, the CLI SHALL send the same document once more without it; any other failure SHALL NOT be retried, except as "Older servers that refuse blob" allows.

#### Scenario: Two commits with a rename
- **WHEN** `feat/login` adds `lib/login.ex` (2 lines) in one commit and renames `old.txt` to `docs/new.txt` in the next
- **THEN** `diff.files` is `docs/new.txt` `renamed` with `old_path` `old.txt` and 0/0 counts, then `lib/login.ex` `added` with `additions` 2, and `commits` lists both commits with their parents

#### Scenario: Fingerprint under a hostile git config
- **WHEN** the global git config sets `diff.noprefix`, `diff.algorithm=patience`, `diff.context=1`, `diff.renames=copies`, `diff.external`, `diff.suppressBlankEmpty`, `core.quotePath=false` and a `core.attributesFile`, and the worktree has a `.gitattributes` marking files binary
- **THEN** `diff.patch_id` equals `git patch-id --verbatim` of `git diff --binary --no-renames <merge base> HEAD` under git's default config

#### Scenario: Git too old for the fingerprint
- **WHEN** `cr claims` runs with a git that refuses `--attr-source`
- **THEN** the posted document has no `diff.patch_id`, stderr has the warning once, and the command exits 0

### Requirement: Git facts file entries
Refs: G1, A2, D1, D2, D8
Each file entry SHALL have `path`, `status` (`added`, `modified`, `deleted`, `renamed`, `copied` or `type_changed`), `additions` and `deletions`, and `old_path` for renames and copies, from `git diff -M` without external diff or textconv. A binary file SHALL count 0 additions and 0 deletions. Each entry other than a `deleted` one or a submodule SHALL have `blob`, the full object id, in lowercase hex, of `path` at the diff's later commit: the head for `diff.files`, and the commit itself for that commit's `changed_files`. A `deleted` entry, and an entry whose `path` is a submodule (gitlink) at the diff's later commit, SHALL NOT have `blob`. When git prints an object id that is not a full lowercase hex id, or a line it cannot read, the CLI SHALL fail before sending anything, with an error that names the git output it could not read and says to report it as a goodflows bug with the output of `git --version`.

#### Scenario: Binary image
- **WHEN** a commit adds `img.png`
- **THEN** its entry is `{"path": "img.png", "status": "added", "additions": 0, "deletions": 0, "blob": "<id>"}`, where `<id>` is `git rev-parse <commit>:img.png`

## ADDED Requirements

### Requirement: Older servers that refuse blob
Refs: A1, D3, D5, D6, D9
When the server answers `422` and every error in `errors` is `has an unknown field` on a file entry key, which the server writes as `diff.files[<i>]` or `commits[<i>].changed_files[<j>]` with decimal indexes, or on `diff` while the document has `diff.patch_id`, and at least one is on a file entry key, the CLI SHALL remove `blob` from every file entry, and `diff.patch_id` when `diff` was named, and send the same body once more with nothing else changed, printing nothing about `blob`. The `diff.patch_id` fallback SHALL still apply to the next answer, so one report SHALL send at most three requests to the git-facts route. A `422` whose `errors` hold any error other than these SHALL NOT get this retry; the `diff.patch_id` fallback still applies to it as "Git facts describe HEAD against the target" says. A `413` SHALL NOT be retried.
