---
format: qa-scenarios/2
source: intent
change: "add-stale-key-hint"
specs: 44bd8db784c479cd06d5707ecb4ece4c2773bec2
review: null
scenarios:
  - id: 1
    name: "A rotated key gets the restart hint"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "A 401 points at a different key in ~/.env"
        implied: true
  - id: 2
    name: "The same or a revoked key gets no hint"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "A 401 points at a different key in ~/.env"
        implied: true
  - id: 3
    name: "Another status gets no hint"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "A 401 points at a different key in ~/.env"
        implied: true
---

# QA: add-stale-key-hint

Run with the verify-goodflows-cli skill against its isolated server and disposable key; `cr open --title "Add login"` first, so the branch has change request 1.

## Scenarios

### 1. A rotated key gets the restart hint (Must)

1. Run `$C key rotate --stale`, so the run's `HOME/.env` holds a new key and the CLI still sends the revoked one.
2. Run `$C cli stale-json cr status --json`.
   - Expect: exit 1; the error event's `code` is `runtime`, its `message` starts with `cr status failed: unauthorized (HTTP 401)` and holds no hint text, and its `hint` names `GOODFLOWS_API_KEY`, `amp orb restart-processes` and `source ~/.env`.
3. Run `$C cli stale-text cr status`.
   - Expect: exit 1; stderr has the error line, then a `Hint:` line with the same hint.
4. Search the stdout and stderr captures of both commands for `sk_`.
   - Expect: neither holds either key.

### 2. The same or a revoked key gets no hint (Must)

1. After scenario 1, run `$C key refresh`, then `$C key revoke`, so the CLI sends a revoked key that `HOME/.env` also holds.
2. Run `$C cli revoked-json cr status --json`.
   - Expect: exit 1 with the `unauthorized (HTTP 401)` message and no `hint` field.

### 3. Another status gets no hint (Must)

1. Run `$C key rotate`, then `$C key rotate --stale`, so the CLI sends a revoked key while `HOME/.env` holds a different one.
2. Run `$C key refresh`, then `$C cli missing cr status -n 99 --json`.
   - Expect: exit 1 with the `not found (HTTP 404)` message and no `hint` field.
