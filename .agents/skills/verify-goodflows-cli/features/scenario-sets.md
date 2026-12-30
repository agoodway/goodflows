---
paths:
  - "cli/src/cr.blood"
  - "cli/src/cr_markdown.blood"
  - "cli/src/cr_sync.blood"
  - "cli/src/cr_upload.blood"
  - "cli/src/cr_validate.blood"
  - "cli/src/cr_view.blood"
  - "cli/src/schema.blood"
  - "cli/schema_rules.json"
---

# Scenario sets

An agent uploads the `qa-scenarios/2` intent set for a change request before code, a person approves or rejects it, the agent uploads a new version after an edit and compares versions by scenario ID, and later uploads a diff set for the branch. The CLI never reformats a set: the server stores the bytes it was given, and the set digest and per-scenario section digests are computed from them.

## Sub-features

- `scenarios-upload-intent` uploads an intent set exactly as written.
- `scenarios-approve` approves the current intent version by digest.
- `scenarios-reject` rejects a version by file, with a note.
- `scenarios-diff` compares two intent versions by scenario ID.
- `scenarios-upload-diff` uploads a diff set and refuses a `+dirty` `revision` before sending. The verdict grades it only when `revision` names the change request's head.
- `scenarios-validate` checks a set offline, the way `cr scenarios upload` reads it, and warns on a `+dirty` revision.
- `scenarios-upload-old-server` sends an intent upload once more without `approval` when a server refuses it with `400` or `422`, reports `change_approval` `{"recorded": false, "reason": "server_unsupported"}`, and fails on any other refusal or a refused retry.

## How to get to it (user POV)

- `goodflows cr scenarios upload <file>`, `goodflows cr scenarios approve [<file>|--digest <sha256>]`, `goodflows cr scenarios reject [<file>|--digest <sha256>] --note <why>`, `goodflows cr scenarios diff [--source intent|diff] [--from N] [--to N]`, each with `--json` and `-n <number>`, from the branch's checkout. `goodflows cr validate <file>…` checks a set without a server.

## Driving it with control-goodflows-cli

Preconditions: builds on [Change request lifecycle](./change-request-lifecycle.md) through **Update after a commit** (change request 1 is linked to `add-login` and its `head` is the current HEAD). Without a head, the diff set steps show `not graded` and a `diff_set_revision` reason instead.

- **Write the intent set.** Write `$GF_CHECKOUT/goodflows/changes/add-login/qa-scenarios.md`:

  ```markdown
  ---
  format: qa-scenarios/2
  source: intent
  change: "add-login"
  specs: "uncommitted"
  review: "1"
  scenarios:
    - id: 1
      name: "User logs in"
      priority: must
      covers:
        - {capability: "login", requirement: "Sign in", implied: true}
    - id: 2
      name: "Wrong password is refused"
      priority: should
      covers:
        - {capability: "login", requirement: "Sign in", implied: true}
  ---

  # QA: add-login

  ## Scenarios

  ### 1. User logs in (Must)

  Why: Nobody can use the app without it.

  1. Open /login and sign in.
     - Expect: The dashboard shows.

  ### 2. Wrong password is refused (Should)

  Why: A guessed password must not get in.

  1. Sign in with a wrong password.
     - Expect: "Invalid email or password".

  ## Regression checks

  - None.
  ```

- **Validate.** Run `$C cli scen-validate cr validate goodflows/changes/add-login/qa-scenarios.md`. Exit `0`, with an `ok … (scenario_set)` line; nothing is sent to the server.
- **Upload.** Run `$C cli scen-up cr scenarios upload goodflows/changes/add-login/qa-scenarios.md --json`. Exit `0`; `.source` `intent`, `.version` `1`, `.duplicate` false, and `.digest` equal to `sha256sum` of the file. Second view: `$C api sets GET /api/v1/projects/{project}/change-requests/1/scenario-sets` lists intent version 1 with that digest, and `$C api set-1 GET /api/v1/projects/{project}/change-requests/1/scenario-sets/intent/versions/1` has `content` equal to the file byte for byte and two `sections`, ids `1` and `2`. Check a section digest independently: the SHA-256 of the file's bytes from `### 1.` up to (not including) `### 2.`.
- **Upload the same bytes again.** `$C cli scen-up-again cr scenarios upload goodflows/changes/add-login/qa-scenarios.md --json` exits `0`, still reports version `1`, and `.duplicate` is true.
- **Approve.** `$C cli scen-approve cr scenarios approve --json`. Exit `0`; the decision is `approve` for the version-1 digest. Second view: `$C api set-1-approved GET /api/v1/projects/{project}/change-requests/1/scenario-sets/intent/versions/1` has a `.data.decisions` entry whose `decision` is `approve`. Under the default policy (`scenarios.require_approved_intent = false`) the server leaves `approved` out of the verdict and the set list, so do not look for it there.
- **Edit and compare.** Change scenario 2's priority to `must` in both the front matter and the heading, upload it as `scen-up-v2` (version `2`), then run `$C cli scen-diff cr scenarios diff` and `$C cli scen-diff-json cr scenarios diff --json`. The text reads `version 2 against 1` and `~ 2  changed  should -> must`; scenario `1` is not listed. The verdict's set line now names `intent set v2`; it carries an `approved` or `not approved` label only when the policy sets `require_approved_intent = true`.
- **Reject.** `$C cli scen-reject cr scenarios reject goodflows/changes/add-login/qa-scenarios.md --note Two-musts-is-too-strict`. Exit `0`; the decision is `reject` with that note. Then approve it with `$C cli scen-approve-v2 cr scenarios approve goodflows/changes/add-login/qa-scenarios.md` so later recipes see an approved intent set.
- **Refuse a dirty diff set.** Write `$GF_CHECKOUT/qa-diff.md` as a diff set (`source: diff`, `branch: "feat/verify"`, `base: "main"`, `revision: "<first 7 of HEAD>+dirty"`, `review: "1"`, `regressions: []`, the same two scenarios without `covers`, and the same body). `$C cli scen-dirty cr scenarios upload qa-diff.md` exits non-zero with a message naming `+dirty`, and `$C api sets …` lists no diff version.
- **Upload a diff set.** Set `revision` to the first 7 characters of HEAD and run `$C cli scen-diff-up cr scenarios upload qa-diff.md --json`. Exit `0`; `.source` `diff`, `.version` `1`. The verdict now has a `diff set v1` line (diff sets are never approved, so it shows no approval) and a `scenario_results_missing  [diff]` reason.

### Older server refuses approval

Preconditions: a launch and the intent set above in the scratch checkout; nothing else. The stub stands in for the server, so these steps touch no server state. Clear the log before each step with `: > $GF_RUN_DIR/old-server.log`, and read it after.

- **Retry after 422.** `$C old-server uploads 422 201`, then `$C old-cli old-up cr scenarios upload goodflows/changes/add-login/qa-scenarios.md --json`. Exit `0`; `.number` `1`, `.change_approval` `{"recorded": false, "reason": "server_unsupported"}`, `.version` `1`, the version the stub answered. Second view: `old-server.log` has two `POST …/change-requests/1/scenario-sets` lines, `422 approval=yes` then `201 approval=no`, with the same `content_sha256` (equal to `sha256sum` of the file) and the same `sections_sha256`.
- **Retry after 400, text.** `$C old-server uploads 400 201`, then the same upload without `--json` as `old-up-text`. Exit `0` after two uploads in the log; the second line of stdout reads `change approval not recorded (server_unsupported)` and says the set still needs approval with `goodflows cr scenarios approve`.
- **Another refusal.** `$C old-server uploads 403 201`, then the upload as `old-up-403`. Exit `1`; the error names `forbidden (HTTP 403)` and the stub's `approval` refusal; the log has one upload only.
- **A refused retry.** `$C old-server uploads 422 422`, then the upload with `--json` as `old-up-422`. Exit `1`; the error event names `HTTP 422` and the stub's `content` refusal, the one it sends to the upload without `approval`; neither stream contains `server_unsupported`; the log has exactly two uploads.
- `$C old-server uploads off` afterwards, so later old-server recipes see the empty list.

## Gotchas

- Any byte change is a new version with a new digest, and needs a new approval. Do not let an editor rewrite line endings or add a trailing newline between upload and approve.
- Section digests cover only `###`/`####` headings of the form `<id>. ` between `## Scenarios` and the next level 1 or 2 heading; each section runs to the next heading at its level or higher. The CLI refuses a set before upload when a front matter `id` has no such heading or has two. A heading whose number is not a front matter id is not a section.
- Change request 1 links the stored change `add-login`, so an intent upload also asks the server to record the change's approval. The response's `change_approval` reads `recorded` false with `reason` `content_differs`, because this file is not the stored version's `qa-scenarios.md`; the upload still succeeds, and the approve and reject steps decide the set.
- The default policy's `scenarios.approver` is `any`, so the key that opened the change request may approve. Under `other_member` the same key gets a `403`; that is the policy working, not a CLI failure.
- `covers` items take `{capability, requirement, scenario}` or `{capability, requirement, implied: true}`. goodstack's templates also write `{proposal: true}`, which goodflows_web still refuses (checked at `1b0b5bd`) with a `422` on `content.scenarios`; `goodflows schema show qa-scenarios/2` never writes it. Until the server accepts it, record that as a contract gap, not a CLI failure.
- A set whose front matter has a top-level `run` key, or `result`, `failed_step`, `evidence` or `reason` on a scenario entry, is refused with a `422` on `content`: results go in a verify run. `coverage` rows may carry `reason`.
