---
format: qa-scenarios/2
source: intent
change: "sync-changes-with-server"
specs: 316c258
review: null
scenarios:
  - id: 1
    name: "Create a change and push its first version"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change new creates a change and its draft"
        implied: true
      - capability: "stored-changes"
        requirement: "A sync record names the version a local copy came from"
        implied: true
      - capability: "stored-changes"
        requirement: "change push reads one change directory"
        implied: true
      - capability: "stored-changes"
        requirement: "change push sends the files and where they came from in one request"
        implied: true
      - capability: "stored-changes"
        requirement: "change push reports the version it created or kept"
        implied: true
      - capability: "change-validation"
        requirement: "change validate accepts only goodflows-change/2"
        implied: true
      - capability: "stored-changes"
        requirement: "push and list name a server without stored changes"
        implied: true
  - id: 2
    name: "A concurrent edit merges cleanly and is pushed after review"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "push merges with the latest version on a conflict"
        implied: true
      - capability: "stored-changes"
        requirement: "change status reports each change's sync state"
        implied: true
  - id: 3
    name: "Conflicting edits leave markers that push refuses"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "push merges with the latest version on a conflict"
        implied: true
      - capability: "stored-changes"
        requirement: "push refuses files with conflict markers"
        implied: true
      - capability: "change-requests"
        requirement: "JSON output is one event"
        implied: true
  - id: 4
    name: "Pull merges local edits and force takes the server's copy"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "pull merges local edits"
        implied: true
      - capability: "stored-changes"
        requirement: "change pull writes a version into the change directory"
        implied: true
      - capability: "stored-changes"
        requirement: "A merge needs its base and writes everything or nothing"
        implied: true
  - id: 5
    name: "Reads show state, title and approval"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change list shows every stored change"
        implied: true
      - capability: "stored-changes"
        requirement: "change show prints one version or one of its files"
        implied: true
      - capability: "stored-changes"
        requirement: "change versions lists a change's history"
        implied: true
      - capability: "stored-changes"
        requirement: "change status reports each change's sync state"
        implied: true
      - capability: "stored-changes"
        requirement: "Stored change commands follow the change request conventions"
        implied: true
      - capability: "goodflows-changes"
        requirement: "The agents guide documents links"
        implied: true
      - capability: "change-requests"
        requirement: "Commands use the reporting project, URL and key"
        implied: true
      - capability: "change-requests"
        requirement: "JSON output is one event"
        implied: true
  - id: 6
    name: "Archive asks the server, delete removes the record"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive needs the server's state"
        implied: true
      - capability: "stored-changes"
        requirement: "change delete needs --yes and names the change requests that block it"
        implied: true
      - capability: "stored-changes"
        requirement: "change push reports the version it created or kept"
        implied: true
  - id: 7
    name: "Artifact conflicts keep the local file"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "push merges with the latest version on a conflict"
        implied: true
      - capability: "stored-changes"
        requirement: "change push uploads the artifacts the server asks for, then commits"
        implied: true
      - capability: "stored-changes"
        requirement: "change pull downloads and checks each artifact"
        implied: true
  - id: 8
    name: "status stays fast over 50 changes"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change status reports each change's sync state"
        implied: true
  - id: 9
    name: "An interrupted merge changes nothing"
    priority: should
    covers:
      - capability: "stored-changes"
        requirement: "A merge needs its base and writes everything or nothing"
        implied: true
---

# QA: sync-changes-with-server

Run these with the verify-goodflows-cli skill against a goodflows_web checkout where add-change-states, add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests are built, with the run's disposable key, in the run's project and scratch checkout. "The other writer" pushes through `POST /api/v1/projects/<project>/changes/<id>/versions` with the run's key and the `base_version` the step gives, as the dashboard editor or another checkout would; these `api` writes are setup, never proof.

## Scenarios

### 1. Create a change and push its first version (Must)

1. Run `goodflows change new add-login --title "Sign in"`.
   - Expect: exit 0; the server has `add-login` in `backlog` with no version; `goodflows/changes/add-login/` holds a `change.md` with `format: goodflows-change/2`, `id: add-login` and no `status`, and a `qa-scenarios.md` for it; `.goodflows/changes/add-login.json` names version 0.
2. Run `change new add-login --title Again`.
   - Expect: exit 1 naming `change_exists`; the files are unchanged.
3. Add `status: proposed` to `change.md` and run `change validate add-login`, then `change push add-login`.
   - Expect: both exit 1 naming the `status` key; the server has no version.
4. Remove the line, fill the files so they validate, including a valid delta at `specs/auth/spec.md`, and push.
   - Expect: exit 0, `status` `created`, version 1; the server's push request carried `base_version` 0; the sync record names version 1.
5. Push again unchanged.
   - Expect: exit 0, `status` `unchanged`, version 1.
6. Create `goodflows/changes/archive/2026-01-01-old-one/` holding a valid change `old-one` and run `change push old-one`.
   - Expect: exit 1 saying the directory does not exist; nothing is sent.
7. Write a valid change `legacy` into `goodflows/changes/legacy/` by hand, with no sync record, and run `change push legacy`.
   - Expect: exit 1 naming `legacy` and saying to run `change new`; the server has no `legacy`.
8. Run `change new legacy --title Legacy --json`, then `change push legacy`.
   - Expect: the first exits 0 with a `change_new` event carrying `id`, `title`, `state` `backlog` and `dir`, leaves every file as it was and writes a record at version 0; the push exits 0 with `status` `created`, version 1.

### 2. A concurrent edit merges cleanly and is pushed after review (Must)

1. The other writer pushes version 2 of `add-login` with base 1, changing only the goals. Locally, change only a decision's answer in `change.md`.
2. Run `change status add-login --json`.
   - Expect: exit 0; state `diverged`, with the server's state, title and `approved_version`.
3. Run `change push add-login --json`.
   - Expect: exit 1, `status` `merged`, no conflicted files; `change.md` has both the new goals and the local answer and no markers; the sync record names version 2; the server still has only version 2.
4. Run `change push add-login`.
   - Expect: exit 0, version 3 holding both edits.

### 3. Conflicting edits leave markers that push refuses (Must)

1. The other writer pushes version 4 with base 3, changing the title line of a goal; locally change the same line differently. Run `change push add-login --json`.
   - Expect: exit 1 with one `change_push` event, `schema_version` 2, not an `error` event, whose `status` is `conflicted` and whose `conflicted` names `change.md`; the file has `<<<<<<< `, `=======` and `>>>>>>> ` lines.
2. Push again without editing.
   - Expect: exit 1 naming `change.md` as holding conflict markers; the server's latest stays version 4.
3. Resolve the lines and push.
   - Expect: exit 0, version 5.
4. The other writer pushes version 6 with base 5, deleting `specs/auth/spec.md`; locally edit that file and push.
   - Expect: exit 1, `conflicted`, naming `specs/auth/spec.md`; the edited file is still on disk.

### 4. Pull merges local edits and force takes the server's copy (Must)

1. Resolve scenario 3 and push (version 7), then have the other writer push version 8 with base 7, changing `qa-scenarios.md`. Locally edit `change.md` and run `change pull add-login`.
   - Expect: exit 0 with `status` `merged`; `qa-scenarios.md` has the server's text and `change.md` keeps the local edit; the record names version 8.
2. Have the other writer push version 9 with base 8, changing the same `change.md` line, then pull.
   - Expect: exit 1 naming `change.md` as conflicted, with markers.
3. Run `change pull add-login --force`.
   - Expect: exit 0; the directory equals the server's latest version byte for byte.
4. Edit `.goodflows/changes/add-login.json` so it names version 99, make a local edit, then run `change pull add-login` and `change push add-login`.
   - Expect: both exit 1 saying to run `change pull --force`; nothing on disk changes.
5. Run `change pull add-login --force`, delete `.goodflows/changes/add-login.json`, and run `change push add-login`.
   - Expect: the pull exits 0 with the record at version 9; the push finds version 9 equal to the local copy, exits 0 with `status` `unchanged` and writes the record again.
6. Run `change pull add-login --version 8` with a local edit.
   - Expect: exit 1 listing the edited file; nothing on disk changes.
7. Undo the edit, commit the copy of version 9 on branch `old`, and switch back to the scenario's branch. Have the other writer push version 10 with base 9 changing the goals, run `change pull add-login`, then switch to `old` and run `change push add-login`.
   - Expect: the push on `old` sends `base_version` 9 although the record names 10, gets `version_conflict` and exits 1 with `status` `merged`; `change.md` on `old` has version 10's goals; the server's latest stays version 10.
8. Switch back to the scenario's branch and run `change pull add-login`.
   - Expect: exit 0; the sync record names version 10 and was written on the scenario's branch.

### 5. Reads show state, title and approval (Must)

1. Undo scenario 4's local edit. Upload the project's specs snapshot, move `add-login` to `ready_for_human` and approve its latest version through the API. Run `change list --json`, `change list --state ready_for_agent` and `change list --state nope`.
   - Expect: the first lists `add-login` with `title` `Sign in`, `state` `ready_for_agent` and `schema_version` 2, and no `status`; the second lists only it; the third exits 1 with the server's 422. `change list --status approved` exits 2.
2. Run `change show add-login` and `change versions add-login --json`.
   - Expect: show names the state, the title, the approved version and that version's validity; versions marks that version `approved` true and the others false.
3. Create `goodflows/changes/local-only/` by hand and run `change status --json` with no id.
   - Expect: exit 0; `add-login` and `legacy` are `synced`, each entry with `id`, `sync`, `state`, `title`, `assignee`, `valid`, `approved_version`, `local_version` and `latest_version`; `local-only` is `not_on_server`.
4. Run `goodflows agents`.
   - Expect: the change section describes `goodflows-change/2`, says it has no `status`, and keeps the `links` rules.
5. Unset `GOODFLOWS_API_KEY` and run `change status --json`.
   - Expect: exit 1 with one `error` event, `schema_version` 1, naming the missing key; the server log shows no request.

### 6. Archive asks the server, delete removes the record (Must)

1. With `add-login` in `ready_for_agent` and verified, run `change archive add-login`.
   - Expect: exit 1 naming the state; nothing moves.
2. Start it through the API, change a decision's answer in `change.md` locally, and push.
   - Expect: exit 1 naming `change_locked` and `in_progress`; the server's latest version is unchanged.
3. Keep the edit and archive.
   - Expect: exit 0 although the copy is `ahead`; the deltas are in `goodflows/specs/`, the directory is under `goodflows/changes/archive/` and its `change.md` has no `status` line.
4. Run `change pull add-login`.
   - Expect: exit 1 naming the archived directory; nothing is written.
5. Unset `GOODFLOWS_API_KEY`, write a valid, verified change `offline` by hand, and run `change archive offline --local`.
   - Expect: exit 0 with no request in the server log; the directory is under `goodflows/changes/archive/`. Set the key again.
6. Run `change new drop-me --title Drop` and `change delete drop-me --yes`.
   - Expect: exit 0; `.goodflows/changes/drop-me.json` is gone.

### 7. Artifact conflicts keep the local file (Must)

1. Create `pics`, add `artifacts/a.png` and `artifacts/b.png`, and push version 1. The other writer pushes version 2 replacing `a.png` and `b.png`; locally replace `b.png` with different bytes. Push.
   - Expect: exit 1, `conflicted`, naming only `artifacts/b.png`; `a.png` on disk is the other writer's bytes and `b.png` is the local bytes.
2. Keep the local `b.png` and push.
   - Expect: exit 0, version 3; `artifacts.uploaded` is 1; `change show pics --file artifacts/b.png` writes the local bytes.
3. The other writer pushes version 4 with base 3, replacing `a.png`. Run `change pull pics`.
   - Expect: exit 0; `a.png` has the new bytes, whose size and SHA-256 match version 4's listing, and `b.png` is untouched.

### 8. status stays fast over 50 changes (Must)

1. Remove `goodflows/changes/local-only/` and `goodflows/changes/drop-me/`, the directories from scenarios 5 and 6 that the server does not list. Create and push 50 changes with `change new` and `change push`, then time `change status` with no id five times.
   - Expect: the median is under 2 seconds, and the server log shows one list request and no read of a single change per run.

### 9. An interrupted merge changes nothing (Should)

A person times the signal between the fetch and the write, so this is driven by hand; an automated test covers it.

1. Make a conflicting edit, start `change pull add-login`, and send SIGINT after it fetched the version.
   - Expect: exit 130; the directory and the sync record are exactly as before.
