---
format: qa-scenarios/2
source: intent
change: "archive-changes-to-summary"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Archive pushes the archived version and leaves a summary"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive pushes the archived version before it changes the checkout"
        implied: true
      - capability: "stored-changes"
        requirement: "change archive leaves a summary file"
        implied: true
      - capability: "file-schemas"
        requirement: "The change summary format is documented and checked"
        implied: true
      - capability: "stored-changes"
        requirement: "change status reports each change's sync state"
        implied: true
  - id: 2
    name: "A refused archive push changes nothing"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive pushes the archived version before it changes the checkout"
        implied: true
  - id: 3
    name: "A rerun finishes an archive the server already stored"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "A rerun finishes an archive the server already stored"
        implied: true
      - capability: "stored-changes"
        requirement: "change archive needs the server's state"
        implied: true
  - id: 4
    name: "An id already archived is refused everywhere"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive refuses an id already archived in the checkout"
        implied: true
      - capability: "stored-changes"
        requirement: "change pull writes a version into the change directory"
        implied: true
      - capability: "stored-changes"
        requirement: "change new creates a change and its draft"
        implied: true
      - capability: "stored-changes"
        requirement: "change delete needs --yes and names the change requests that block it"
        implied: true
  - id: 5
    name: "Local archive keeps the full directory"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive needs the server's state"
        implied: true
  - id: 6
    name: "Dependencies archived as summaries are left out"
    priority: must
    covers:
      - capability: "change-requests"
        requirement: "Change request dependencies leave out changes archived as summaries"
        implied: true
      - capability: "change-validation"
        requirement: "change validate --local counts dependencies archived as summaries"
        implied: true
  - id: 7
    name: "Summary files are documented and validated"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "schema list names every format"
        implied: true
      - capability: "file-schemas"
        requirement: "The change summary format is documented and checked"
        implied: true
      - capability: "change-requests"
        requirement: "cr validate finds the checkout's files"
        implied: true
      - capability: "change-requests"
        requirement: "cr validate checks files without a server or config"
        implied: true
  - id: 8
    name: "The agents guide describes archived changes"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "The agents guide documents archived changes"
        implied: true
---

# QA: archive-changes-to-summary

Run these with the verify-goodflows-cli skill against a goodflows_web checkout where add-change-states, add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests are built, with the run's disposable `sk_` key, in the run's project and scratch checkout. Each change below is made with `change new`, filled with a valid delta at `specs/auth/spec.md` that ADDs one requirement named after the change's id, and an artifact `artifacts/shot.png`, pushed, moved to `ready_for_human`, approved and started with `change move`, then verified with `change verified`. Writes made with `api` to set up a state are setup, never proof.

## Scenarios

### 1. Archive pushes the archived version and leaves a summary (Must)

1. Prepare `add-login` as the preamble says, add a line to its `verification.md` body, and run `change archive add-login --json`.
   - Expect: exit 0 with one `change_archive` event carrying `id` `add-login`, the new `version` and `path` `goodflows/changes/archive/<date>-add-login.md`, `<date>` being the archived version's `pushed_at` date in UTC, and no `archived_to`; the server's latest version of `add-login` is archived, holds the edited `verification.md` and `artifacts/shot.png`, and its push named the version before it as its base.
2. Look at the checkout.
   - Expect: `goodflows/changes/add-login/` and `.goodflows/changes/add-login.json` are gone; `goodflows/specs/auth/spec.md` holds the merged requirements; the summary's front matter has `format: goodflows-change-summary/1`, the id, title, project, `version` equal to the archived version, `archived_at` and `capabilities: [auth]`, and its body names `goodflows change show add-login --version <that version>`. `change status add-login --json` reports `sync` `archived` with `local_version` null.
3. Run `cr validate goodflows/changes/archive/<date>-add-login.md` and `change show add-login --version <that version> --file change.md`.
   - Expect: the first exits 0; the second prints the archived `change.md`.

### 2. A refused archive push changes nothing (Must)

1. Prepare `edit-me`, change a step in its `qa-scenarios.md` so it differs from the approved version's, run `change verified edit-me`, then `change archive edit-me`.
   - Expect: exit 1 naming the `qa-scenarios.md` refusal; `goodflows/changes/edit-me/` and `goodflows/specs/` are unchanged, no summary exists, and the server has no archived version of `edit-me`.

### 3. A rerun finishes an archive the server already stored (Must)

1. Prepare `half-done` and send its archive push through `api` with its files as on disk and `archive: true`, so the server holds the archived version while the checkout still has the directory. Run `change archive half-done`.
   - Expect: exit 0; the server log shows no new push and the server still has one archived version; the directory is gone, the specs are merged and the summary names that version.
2. Prepare `drifted`, archive-push it through `api` the same way, then change a decision's answer in its `change.md` locally, run `change verified drifted` and `change archive drifted`.
   - Expect: exit 0; the server holds a second archived version with the local `change.md`, and the summary names that version.
3. Prepare `dropped`, archive-push it through `api`, run `change move dropped abandoned`, then `change archive dropped`.
   - Expect: exit 1 naming the state `abandoned`; the directory, `goodflows/specs/` and the server are unchanged, and no summary exists.

### 4. An id already archived is refused everywhere (Must)

1. After scenario 1, run `change archive add-login`, `change pull add-login --force`, `change pull add-login --version 1`, `change new add-login --title Again` and `change delete add-login --yes`.
   - Expect: all five exit 1 naming `goodflows/changes/archive/<date>-add-login.md`; the server log shows no request from the archive, the new or the delete, the server still has `add-login`, and nothing is written.
2. Create `goodflows/changes/add-login/` by hand with a valid change that differs from the archived version, and run `change archive add-login` and `change archive add-login --local`.
   - Expect: both exit 1 naming the summary; the hand-made directory and the summary are unchanged.

### 5. Local archive keeps the full directory (Must)

1. Write a valid, verified change `offline` by hand, remove the config's `[reporting]` block, and run `change archive offline --local --json`.
   - Expect: exit 0 with `version` null and `path` `goodflows/changes/archive/<today>-offline`; that directory holds the change's files, no summary file exists for `offline`, and the server log shows no request. Restore the config.

### 6. Dependencies archived as summaries are left out (Must)

1. After scenario 1, commit its summary. Prepare `add-session` as the preamble says up to its push, then prepare `add-logout` with `depends_on: [add-login, add-session]` up to its start move, commit it, and run `cr open --change add-logout --title "Sign out"`.
   - Expect: the change request's stored dependencies are exactly `["add-session"]`.
2. Run `change validate add-logout --local`.
   - Expect: exit 0, with no error naming `add-login`.

### 7. Summary files are documented and validated (Must)

1. Run `goodflows schema list` and `goodflows schema show goodflows-change-summary/1`.
   - Expect: both exit 0; the list names `goodflows-change-summary/1` with `goodflows cr validate`; show prints a template and field rules naming every front matter key.
2. Fill the printed template into `goodflows/changes/archive/2026-01-02-filled.md` with `id: filled` and `archived_at` on 2026-01-02, add `goodflows/changes/archive/2026-01-03-bad.md` with `id: bad` and `version: 0`, and a copy of `filled` named `2026-01-04-filled.md`. Run `cr validate --json` with no paths.
   - Expect: exit 1; among its entries, `filled` and the scenario 1 summary pass with `kind` `change_summary`, `bad` fails naming `version`, and `2026-01-04-filled.md` fails naming its file name.

### 8. The agents guide describes archived changes (Must)

1. Run `goodflows agents`.
   - Expect: the change section names the summary file and the full directory from `--local`, lists the summary's fields, and names `change show <id> --version <N>`.
