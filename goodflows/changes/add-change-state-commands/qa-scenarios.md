---
format: qa-scenarios/2
source: intent
change: "add-change-state-commands"
specs: fca9720
review: null
scenarios:
  - id: 1
    name: "Move a change to Ready for human and approve the synced version"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change move makes a person's moves"
        implied: true
      - capability: "stored-changes"
        requirement: "The approving move names the synced version"
        implied: true
      - capability: "stored-changes"
        requirement: "Commands the server checks against the specs upload them first"
        implied: true
      - capability: "stored-changes"
        requirement: "Stored change commands follow the change request conventions"
        implied: true
  - id: 2
    name: "Refused moves name the reason and the next step"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change move makes a person's moves"
        implied: true
      - capability: "stored-changes"
        requirement: "The approving move names the synced version"
        implied: true
  - id: 3
    name: "Edit work fields and tags, then filter the list"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change set edits a change's work fields in one request"
        implied: true
      - capability: "stored-changes"
        requirement: "change tags manages the project's tags"
        implied: true
      - capability: "stored-changes"
        requirement: "change list shows every stored change"
        implied: true
  - id: 4
    name: "Read a change's moves"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change moves lists a change's recorded moves"
        implied: true
  - id: 5
    name: "The specs snapshot comes from the default branch"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change specs push uploads the default branch's specs"
        implied: true
      - capability: "stored-changes"
        requirement: "Commands the server checks against the specs upload them first"
        implied: true
  - id: 6
    name: "Validate asks the server, and --local works offline"
    priority: must
    covers:
      - capability: "change-validation"
        requirement: "change validate asks the server unless --local is given"
        implied: true
      - capability: "change-requests"
        requirement: "Commands use the reporting project, URL and key"
        implied: true
      - capability: "stored-changes"
        requirement: "change push reads one change directory"
        implied: true
      - capability: "change-validation"
        requirement: "change validate checks artifact citations"
        implied: true
  - id: 7
    name: "An approved change approves its intent set"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload sends the set file byte for byte"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
      - capability: "change-requests"
        requirement: "Known 409 conflicts are rewritten into next steps"
        implied: true
  - id: 8
    name: "The agents guide describes the board"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "The agents guide documents the board and its commands"
        implied: true
  - id: 9
    name: "Validating 50 changes stays under 15 seconds"
    priority: must
    covers:
      - capability: "change-validation"
        requirement: "change validate asks the server unless --local is given"
        implied: true
  - id: 10
    name: "Archive validates through the server"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive needs the server's state"
        implied: true
---

# QA: add-change-state-commands

Run these with the verify-goodflows-cli skill against a goodflows_web checkout where add-change-states, add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests are built, with the run's disposable `sk_` key, in the run's project and scratch checkout, whose default branch on the server is `main` and holds `goodflows/specs/auth/spec.md`. The project's `scenarios.approver` is `any` unless a step sets it. Writes made with `api` to set up a state are setup, never proof.

## Scenarios

### 1. Move a change to Ready for human and approve the synced version (Must)

1. Run `change new add-login --title "Sign in"`, fill it with a valid delta at `specs/auth/spec.md`, and push it (version 1). Run `change move add-login ready_for_human --json`.
   - Expect: exit 0 with one `change_move` event, `schema_version` 2, `state` `ready_for_human`; the server log shows one `PUT .../specs` with `main`'s tip commit before the move.
2. Run `change move add-login ready_for_agent --note "Looks right" --json`.
   - Expect: exit 0, `state` `ready_for_agent`, `approved_version` 1; the move request carried `version` 1 and the note; the server log shows no second `PUT .../specs`.
3. Run `change move add-login in_progress`.
   - Expect: exit 0; the server's state is `in_progress` and `approved_version` is still 1.

### 2. Refused moves name the reason and the next step (Must)

1. Create `pics` with a valid version 1 and move it to `ready_for_human`. Edit `change.md` locally without pushing and run `change move pics ready_for_agent`.
   - Expect: exit 1 naming the sync state `ahead`; the server log shows no move request.
2. Undo the edit, delete `.goodflows/changes/pics.json`, and run the same move.
   - Expect: exit 1 saying the copy is not synced; nothing is sent. Run it with `--version 1`: exit 0, `approved_version` 1.
3. Run `change move pics in_progress`, then `change move pics backlog`.
   - Expect: the second exits 1 naming `transition_not_allowed` with `in_progress` and `backlog`; the state stays `in_progress`. Run `change move pics abandoned` to clear it and create `pics2` the same way for step 5.
4. Create `broken` whose `qa-scenarios.md` covers a requirement its delta lacks, push it, and run `change move broken ready_for_human`.
   - Expect: exit 1 naming `change_invalid` and listing the error with its file; the state stays `backlog`.
5. Set the project's approver to `other_member` through `api`, run `change pull pics2`, edit it, push version 2 with the run's key, and run `change move pics2 ready_for_agent`.
   - Expect: exit 1 naming `approver_forbidden`; `approved_version` is cleared and the state stays `ready_for_human`. Set the approver back to `any`.
6. Run `change move pics2 shipped`, `change move pics2 in_review` and `change move pics2 backlog --note` with a 4,001-character note.
   - Expect: all three exit 2 and send nothing.

### 3. Edit work fields and tags, then filter the list (Must)

1. Run `change tags create ui --color blue`, `change tags create backend`, then `change tags create UI`.
   - Expect: the first two exit 0; the third exits 1 naming the existing tag `ui`.
2. Run `change set add-login --title "Sign in with a link" --assignee <the run member's email> --priority high --tags ui,backend --json`.
   - Expect: exit 0 with `change_set` carrying the new title, the assignee, `high` and both tags; the server log shows exactly one PATCH; the change's latest version number is unchanged.
3. Run `change set pics --before add-login`, then `change list --sort rank --json`.
   - Expect: `pics` is listed directly before `add-login`.
4. Run `change set add-login --tags nope` and `change set add-login --before pics --after pics`.
   - Expect: the first exits 1 naming `nope`, the second exits 2 and sends nothing.
5. Run `change list --tag ui --priority high,urgent` and `change list --assignee none`.
   - Expect: the first lists only `add-login`, with its assignee, priority and tags shown; the second omits `add-login`.
6. Run `change tags edit ui --name frontend --color teal`, `change tags list --json`, `change tags delete backend`, then `change tags delete backend --yes`.
   - Expect: the list shows `frontend` in teal and `add-login` reads `frontend`; the first delete exits 2 and sends nothing; the second exits 0 and `add-login` no longer has `backend`.

### 4. Read a change's moves (Must)

1. Run `change moves add-login --json`.
   - Expect: exit 0 with one `change_moves` event listing, newest first, the start move, the approving move with version 1 and note `Looks right`, the move to `ready_for_human`, and the creation move from null to `backlog`, each with cause `person`, the member and the time.

### 5. The specs snapshot comes from the default branch (Must)

1. On `main`, add `goodflows/changes/archive/2026-01-01-old-one/` holding a change and a stray `goodflows/changes/archive/notes.txt`, and commit. On a feature branch, add `goodflows/specs/billing/spec.md` and commit it. Run `change specs push --json`.
   - Expect: exit 0 with `change_specs_push` naming `main`'s tip commit; `GET .../specs` through `api` lists `auth` and no `billing`, and `archived` is exactly `["old-one"]`.
2. Run it again.
   - Expect: exit 0 with `unchanged` true.
3. Run `git remote set-url origin /nonexistent`, then `change validate add-login`.
   - Expect: exit 1 with the fetch error and no validation request.
4. Run `change specs push --no-fetch --json`, then restore `origin`.
   - Expect: exit 0 naming `main`'s local tip.

### 6. Validate asks the server, and --local works offline (Must)

1. Run `change validate add-login broken --json`.
   - Expect: exit 1 with one `change_validation` event; `add-login` has no errors and `broken` has the server's error with its file; the server log shows two validation requests.
2. Point the CLI at a loopback port nothing listens on and run `change validate add-login`.
   - Expect: exit 1 saying the server could not validate and naming `--local`; no offline result is printed.
3. Remove the config's `[reporting]` block and run `change validate add-login --local --json`, then `change validate add-login`.
   - Expect: the first exits 0 with a `change_validation` event, `schema_version` 2, and no request; the second exits 1 naming the missing setting and `--local`. Restore the config.
4. Add `status: proposed` to `broken`'s `change.md` and run `change validate broken`.
   - Expect: exit 1 saying to drop `status` and set `format: goodflows-change/2`; the server log shows no validation request for `broken`. Remove the line.
5. Run `change push broken`.
   - Expect: exit 0 although `broken` has a validation error; the stored version's validation is invalid.
6. Add `artifacts/a.png` to `broken`, cite it in `qa-scenarios.md` with a wrong SHA-256, and run `change validate broken --local`, then `change validate broken --json`.
   - Expect: both exit 1 with an error on `qa-scenarios.md`; the `--local` output prints the citation with the file's current SHA-256, and the `--json` event carries the server's error as `{path, message}`.

### 7. An approved change approves its intent set (Must)

1. Create `draft-only` and run `cr open --change draft-only --title Draft`.
   - Expect: exit 1 naming `draft-only` and its state `backlog` and saying to approve the change first; no change request exists.
2. Set the project policy's `scenarios.require_approved_intent` to true through `api` as setup. On a branch for `add-login`, run `cr open --change add-login --title "Sign in"`, then `cr scenarios upload goodflows/changes/add-login/qa-scenarios.md --json`.
   - Expect: the upload request carried `approval` `"change"`; exit 0 with `change_approval.recorded` true; `cr scenarios list` marks the version approved.
3. Edit a scenario step in the file and upload it again.
   - Expect: exit 0 with `change_approval.recorded` false and `reason` `content_differs`, which the text output names.
4. Upload a diff set to the same change request.
   - Expect: the request carried no `approval`.
5. Run `cr open --change ghost --title Ghost`.
   - Expect: exit 1 naming `ghost`; no change request exists.

### 8. The agents guide describes the board (Must)

1. Run `goodflows agents`.
   - Expect: the change section lists the seven states, says the change request drives `in_review` and `done`, says moving to `ready_for_agent` is the approval under `scenarios.approver`, and describes `change move`, `set`, `tags`, `moves`, `specs push` and `validate --local`.

### 9. Validating 50 changes stays under 15 seconds (Must)

1. In a fresh scratch checkout, write 50 small valid changes under `goodflows/changes/` and time `change validate` with no id five times.
   - Expect: exit 0 each time, the median under 15 seconds, and results in id order.

### 10. Archive validates through the server (Must)

1. With `add-login` in `in_progress` from scenario 1, run `change verified add-login`, then `change archive add-login`.
   - Expect: exit 0; the server log shows a validation request for `add-login` before the directory moves to `goodflows/changes/archive/`.
2. Remove the config's `[reporting]` block, then write a valid change `offline` by hand, run `change verified offline`, and run `change archive offline --local`.
   - Expect: exit 0 with no request in the server log. Restore the config.
