## MODIFIED Requirements

### Requirement: Git facts describe HEAD against the target
Refs: G1, A1, A2, D1, D2, D3
The CLI SHALL report a `git-facts/1` document to `POST .../change-requests/<N>/git-facts` with `head`, `target` (`branch`, `merge_base`), `commits` from the merge base to HEAD oldest first (`sha`, `parents`, `changed_files` against the first parent) and `diff.files` from the merge base to HEAD. The target commit SHALL be `origin/<target>`, else the local `<target>`. `diff.patch_id` SHALL be the first field `git patch-id --verbatim` prints for `git diff --binary <merge base> <head>`, run with attributes read from the head (`--attr-source=<head>`, `core.attributesFile=/dev/null`), `core.quotePath=true`, `diff.suppressBlankEmpty=false`, `--no-color`, `--no-ext-diff`, `--no-textconv`, `--no-renames`, `--diff-algorithm=myers`, `--indent-heuristic`, `--unified=3`, `--inter-hunk-context=0`, `--src-prefix=a/`, `--dst-prefix=b/`, `--no-relative`, `--submodule=short` and `--ignore-submodules=none`, so the user's git config and worktree attributes cannot change it. The CLI SHALL leave `diff.patch_id` out when the diff has no patch text. When git cannot compute it, such as git older than 2.41, the CLI SHALL leave it out and print one warning on stderr, `goodflows: warning: could not fingerprint the diff (git 2.41 or later computes it); reporting git facts without diff.patch_id, so no review answers carry to or from this head`, and still report. When the server answers `422` with `has an unknown field` on `diff` to a document with `diff.patch_id`, the CLI SHALL send the same document once more without it; any other failure SHALL NOT be retried.

#### Scenario: Two commits with a rename
- **WHEN** `feat/login` adds `lib/login.ex` (2 lines) in one commit and renames `old.txt` to `docs/new.txt` in the next
- **THEN** `diff.files` is `docs/new.txt` `renamed` with `old_path` `old.txt` and 0/0 counts, then `lib/login.ex` `added` with `additions` 2, and `commits` lists both commits with their parents

#### Scenario: Fingerprint under a hostile git config
- **WHEN** the global git config sets `diff.noprefix`, `diff.algorithm=patience`, `diff.context=1`, `diff.renames=copies`, `diff.external`, `diff.suppressBlankEmpty`, `core.quotePath=false` and a `core.attributesFile`, and the worktree has a `.gitattributes` marking files binary
- **THEN** `diff.patch_id` equals `git patch-id --verbatim` of `git diff --binary --no-renames <merge base> HEAD` under git's default config

#### Scenario: Git too old for the fingerprint
- **WHEN** `cr claims` runs with a git that refuses `--attr-source`
- **THEN** the posted document has no `diff.patch_id`, stderr has the warning once, and the command exits 0

### Requirement: Git facts report reported or unchanged
Refs: G1, D3
A Git facts report SHALL be summarized as `git_facts` with `head`, `target`, the number of `commits` and `files`, `patch_id` (the `diff.patch_id` the server accepted, else null), and `status` `reported` when the server answered `201` or `unchanged` otherwise. Text output SHALL print `Git facts: <status> for <12-char head> (<n> commits, <n> files against <target>)`.

#### Scenario: Reported again
- **WHEN** `cr open` reports facts the server already has and it answers `200`
- **THEN** `git_facts.status` is `unchanged` and the text line starts `Git facts: unchanged`
