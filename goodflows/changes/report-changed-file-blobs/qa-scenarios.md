---
format: qa-scenarios/2
source: intent
change: "report-changed-file-blobs"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Every live file entry names its content at the head"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts file entries"
        implied: true
  - id: 2
    name: "Deleted files and submodules carry no blob"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts file entries"
        implied: true
  - id: 3
    name: "Each commit's entries name the content at that commit"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts file entries"
        implied: true
  - id: 4
    name: "A server without blob still accepts the report"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Older servers that refuse blob"
        implied: true
  - id: 5
    name: "Other refusals are not retried"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Older servers that refuse blob"
        implied: true
  - id: 6
    name: "Old git warns that only identical-diff carry is lost"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts describe HEAD against the target"
        scenario: "Git too old for the fingerprint"
  - id: 7
    name: "A rename that keeps the content keeps the blob"
    priority: should
    covers:
      - capability: "change-requests"
        requirement: "Git facts file entries"
        implied: true
  - id: 8
    name: "A SHA-256 repository reports 64-character blobs"
    priority: could
    covers:
      - capability: "change-requests"
        requirement: "Git facts file entries"
        implied: true
---

# QA: report-changed-file-blobs

Run these with a goodflows build from the branch, in a scratch git checkout with a bare `origin` and a `goodflows.toml` whose project points at an isolated GoodFlows Web server. Read each posted git facts body from a recording proxy between the CLI and the server, or from a local stub server that records requests. Scenarios 1 to 3 and 7 need a server that accepts `blob`; scenario 4 needs one that does not, such as today's goodflows_web main.

## Scenarios

### 1. Every live file entry names its content at the head (Must)

1. On a branch off `main`, add `src/a.rs`, modify `README.md`, add a binary `img.png`, add a symlink `link` to `src/a.rs`, and rename `old.txt` to `docs/new.txt` with an edit, in one commit. Run `goodflows cr claims --json`.
   - Expect: exit 0, and in the posted body each of these five `diff.files` entries has a `blob` of 40 lowercase hex characters.
2. Compare each `blob` with `git rev-parse HEAD:<path>`.
   - Expect: each matches, including `docs/new.txt`, whose blob is its content at the head, not `old.txt`'s.
3. Set `core.abbrev = 12` in the global git config and run `goodflows cr claims --json` again.
   - Expect: every `blob` is still the full 40-character id.

### 2. Deleted files and submodules carry no blob (Must)

1. On a branch, delete `gone.txt` and add a submodule `vendor/lib`, commit, and run `goodflows cr claims --json`.
   - Expect: exit 0; the `gone.txt` entry has status `deleted` and no `blob` key, the `vendor/lib` entry has no `blob` key, and `.gitmodules` has a `blob`.
2. Look at the commit's `changed_files` in the same body.
   - Expect: the same entries have and lack `blob` the same way.

### 3. Each commit's entries name the content at that commit (Must)

1. Commit a new `a.txt` with `one`, then a second commit changing it to `two`. Run `goodflows cr claims --json`.
   - Expect: the first commit's `changed_files` entry for `a.txt` has the blob of `git rev-parse <first commit>:a.txt`, the second commit's has `git rev-parse <second commit>:a.txt`, and `diff.files` has the second.

### 4. A server without blob still accepts the report (Must)

1. Against a server that refuses unknown keys in file entries but accepts `diff.patch_id`, run `goodflows cr claims --json` on a branch with one changed file.
   - Expect: exit 0; the proxy shows two git-facts requests, the first with `blob` and the second with no `blob` anywhere and with `diff.patch_id`; stderr says nothing about blob.
2. Against a server that refuses both unknown keys in file entries and `diff.patch_id`, run the same command.
   - Expect: exit 0; at most three git-facts requests; the last has neither `blob` nor `diff.patch_id`, and `git_facts.status` is `reported`.

### 5. Other refusals are not retried (Must)

1. With a stub server that answers 409 with the different-merge-base conflict, run `goodflows cr claims`.
   - Expect: exit 1 with the existing different-merge-base error, and the stub records exactly one git-facts request.
2. With a stub server that answers 422 with `has an unknown field` on `head` only, run `goodflows cr claims`.
   - Expect: exit 1 and exactly one git-facts request.

### 6. Old git warns that only identical-diff carry is lost (Must)

1. Put a git older than 2.41 (or a wrapper that refuses `--attr-source`) first on PATH and run `goodflows cr claims --json`.
   - Expect: exit 0, the posted body has no `diff.patch_id` but still has `blob` on live entries, and stderr has the warning once, and it says answers do not carry on an identical diff, not that no answers carry.

### 7. A rename that keeps the content keeps the blob (Should)

1. Commit `priv/migrations/001_add.exs`, push it, then rename it to `priv/migrations/002_add.exs` without editing it and run `goodflows cr claims --json`.
   - Expect: the renamed entry's `blob` equals the blob `001_add.exs` had before the rename.

### 8. A SHA-256 repository reports 64-character blobs (Could)

1. In a repository made with `git init --object-format=sha256`, change two files on a branch and run `goodflows cr claims --json` against a stub server.
   - Expect: exit 0 and each live entry's `blob` is 64 lowercase hex characters.
