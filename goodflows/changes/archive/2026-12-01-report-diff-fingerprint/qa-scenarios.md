---
format: qa-scenarios/2
source: intent
change: "report-diff-fingerprint"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "The fingerprint ignores the user's git config"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts describe HEAD against the target"
        scenario: "Fingerprint under a hostile git config"
      - capability: "change-requests"
        requirement: "Git facts report reported or unchanged"
        implied: true
  - id: 2
    name: "Old git reports without the fingerprint and warns once"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts describe HEAD against the target"
        scenario: "Git too old for the fingerprint"
  - id: 3
    name: "A server that does not know the field gets the report again without it"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Git facts describe HEAD against the target"
        implied: true
  - id: 4
    name: "cr review shows where a carried answer came from"
    priority: must
    covers:
      - capability: "change-request-review"
        requirement: "Each item to answer gets its own section"
        scenario: "A carried answer"
---

# QA: report-diff-fingerprint

Run the CLI against a mock GoodFlows server that records request bodies, in a scratch git repository with a branch two commits ahead of `main` and change request `7`.

## Scenarios

### 1. The fingerprint ignores the user's git config (Must)

1. Compute `git diff --binary --no-renames <merge base> HEAD | git patch-id --verbatim` with `GIT_CONFIG_GLOBAL=/dev/null`.
   - Expect: a 40-character hex id.
2. Set `GIT_CONFIG_GLOBAL` to a file with `diff.noprefix`, `diff.algorithm=patience`, `diff.context=1`, `diff.renames=copies`, `diff.external` and `core.quotePath=false`, add a `.gitattributes` marking `*.txt` binary, and run `goodflows cr claims --json`.
   - Expect: the posted `diff.patch_id` and the event's `git_facts.patch_id` both equal the id from step 1.

### 2. Old git reports without the fingerprint and warns once (Must)

1. Put a `git` first on `PATH` that exits 129 on `--attr-source` and runs the real git otherwise, then run `goodflows cr claims --json`.
   - Expect: exit code 0, the posted document has no `diff.patch_id`, and stderr has the `could not fingerprint the diff` warning exactly once.

### 3. A server that does not know the field gets the report again without it (Must)

1. Make the mock answer a report with `diff.patch_id` `422` `{"errors": {"diff": ["has an unknown field"]}}`, and run `goodflows cr claims --json`.
   - Expect: two git facts posts, the first with `diff.patch_id` and the second without it, exit code 0, and `git_facts.patch_id` null in the event.

### 4. cr review shows where a carried answer came from (Must)

1. Make the review packet hold an item whose answer has `carried_from` with a head and `answered_at`, and run `goodflows cr review`.
   - Expect: the item's `- answered:` line names the 12-character head and the original `answered_at`.
