---
paths:
  - "cli/src/change_store.blood"
  - "cli/src/change_tree.blood"
  - "cli/src/change_read.blood"
  - "cli/src/change_sync.blood"
  - "cli/src/change_merge.blood"
  - "cli/src/change_local*.blood"
  - "cli/src/change_archive.blood"
  - "cli/src/cr_markdown.blood"
  - "cli/src/links.blood"
  - "cli/src/history.blood"
  - "cli/src/main.blood"
---

# Stored changes

An agent shares a planned goodflows change before anyone opens a branch for it: `change new` creates the change on the server, `change push` mirrors `goodflows/changes/<id>/` to the server as a new version with where it came from, `change list|show|versions` read the stored changes, `change pull` writes a version back into a checkout all or nothing, and `change delete` removes a change no change request links.

## Sub-features

- `change-push` refuses a stray file, a change.md that is not `goodflows-change/2`, and a change the server has not created (run `change new`), each before sending; other validation errors do not stop it. It reads only `goodflows/changes/<id>/`, never `goodflows/changes/archive/`, sends commit, branch and dirty, keeps an identical push as `unchanged`, and names the `replaced_version`.
- `change-list` follows every page past the server's 200-row page, filters with `--state`, `--assignee`, `--tag` and `--priority`, sorts with `--sort`, and shows each row's state, title, assignee, priority, tags, latest version and linked change request numbers, `-` when the row has none.
- `change-show` prints the state, the approval, the latest version, `--version N`, one `--file`, and the linked change requests.
- `change-versions` lists the history newest first and marks the latest.
- `change-pull` writes a version into a fresh directory, refuses over local edits when the version is not newer, replaces them with `--force`, takes `--version`, refuses a change archived in the checkout, and leaves the directory as it was when the write fails.
- `change-delete` needs `--yes` (exit 2), is refused naming the linking change requests, and deletes an unlinked change (204).
- `change-links` refuses a bad `links` entry before sending, naming `links.tickets[N]` or `links.threads[N]` without echoing the value, and `show` prints a version's `Tickets:` and `Threads:` lines.
- `change-old-server` says a server without `/changes` routes does not store changes yet, and keeps the plain 404 for a missing project.

## How to get to it (user POV)

- `goodflows change new <id> --title <text>`, `goodflows change push|show|pull|versions|delete <id>` and `goodflows change list [--state <a,b>] [--assignee <email>|none] [--tag <a,b>] [--priority <a,b>] [--sort updated|rank|priority]`, each with `--json`, from inside the checkout; `show` takes `--version N` and `--file <path>`, `pull` takes `--version N` and `--force`, `delete` takes `--yes`. `change.md` may carry an optional `links:` mapping with `tickets` and `threads`, 1 to 32 strings each, which `push` stores and `show` prints.

## Driving it with control-goodflows-cli

Preconditions: the baseline, on a goodflows_web that has the stored-changes and change-state routes: `$C api openapi GET /api/v1/openapi` lists `/api/v1/projects/{project}/changes` and `/api/v1/projects/{project}/changes/{change_id}/state` under `.paths` (goodflows_web main c8a39a7 or later). Let `A=$GF_CHECKOUT/goodflows/changes/add-login` and `snap() { (cd $A && find . -type f | sort | xargs sha256sum); }`.

- **Write the change.** Write `$A/change.md`, `$A/specs/auth/spec.md` and `$A/qa-scenarios.md` below, then `$C git add goodflows && $C git commit -qm 'plan add-login'`. `$C cli validate change validate add-login --local` exits `0`.

  ```markdown
  ---
  format: goodflows-change/2
  id: add-login
  size: small
  door: two_way
  capabilities: [auth]
  depends_on: []
  goals: [{id: G1, text: Sign in}]
  non_goals: []
  anti_goals: []
  decisions: []
  left_to_builder: [The form]
  ---

  ## Why

  People sign in.
  ```

  `specs/auth/spec.md` is `## ADDED Requirements`, a blank line, `### Requirement: Sign in`, `Refs: G1`, `People SHALL sign in.`. `qa-scenarios.md` is a `qa-scenarios/2` intent set for `change: add-login` with `specs: uncommitted` and one `must` scenario `1. Sign in` covering `{capability: auth, requirement: Sign in, implied: true}`, with `- Expect: signed in.`.
- **Push refusals.** `echo x > $A/notes.txt`; `$C cli push-stray change push add-login` exits `1` naming `notes.txt`; `rm $A/notes.txt`. `sed -i 's/^format: goodflows-change\/2$/format: goodflows-change\/1/' $A/change.md`; `$C cli push-format change push add-login` exits `1` saying nothing was sent and `format must be goodflows-change/2`; `$C git checkout -- goodflows`. `$C cli push-unknown change push add-login` exits `1` saying the server has no change `add-login` and naming `change new`. Second view: `$C api none GET /api/v1/projects/{project}/changes` has `data` `[]`.
- **Create and push.** `$C cli new change new add-login --title "Sign in"` exits `0` and keeps the committed files (`$C git status --porcelain` is empty). `$C cli push change push add-login --json`. Exit `0`; `.status` `created`, `.version` `1`, `.replaced_version` null, `.change.state` `backlog`, `.change.archived` false, `.source` `{commit: $HEAD, branch: "feat/verify", dirty: false}`. Second view: `$C api v1 GET /api/v1/projects/{project}/changes/add-login` has `version` `1` and each file byte for byte (`jq -j '.data.files[]|select(.path=="change.md").text' $GF_RUN_DIR/api/v1.json | cmp - $A/change.md`).
- **Unchanged push.** `$C cli push-again change push add-login --json` exits `0` with `.status` `unchanged`, `.version` `1` and `.replaced_version` `1`.
- **Replaced version, dirty.** `echo Edited. >> $A/change.md`; `$C cli push-dirty change push add-login` exits `0` printing `Pushed change add-login as version 2; replaced version 1 (state backlog, no approval stands)` and a `from commit … branch feat/verify  dirty` line. Second view: `$C api v2 GET /api/v1/projects/{project}/changes/add-login/versions/2` has `source.dirty` true. Then `$C git commit -qam 'edit add-login'`, so HEAD holds version 2.
- **Archive is not pushed.** `$C cli new-old change new old-login --title "Old login"`; `O=$GF_CHECKOUT/goodflows/changes/archive/2026-11-20-old-login`; `rm -rf $GF_CHECKOUT/goodflows/changes/old-login`; `mkdir -p $O/specs/auth`; copy the three files of `$A` with `sed 's/add-login/old-login/'`. `$C cli push-archived change push old-login --json` exits `1` saying `goodflows/changes/old-login/` does not exist and push never reads `goodflows/changes/archive/`.
- **Link a change request.** `cr open --change` needs an approved change: `$C cli approve change move add-login ready_for_agent --json` exits `0` with `.approved_version` `2`. `$C cli cr-open cr open --change add-login --title "Add login" --json` exits `0` with number `1`. Second view: `$C api addlogin-state GET /api/v1/projects/{project}/changes/add-login` has `state` `in_progress`, since the draft needs an agent.
- **List paging and --state.** Push 200 more changes, so the list spans two pages: for `i` in `$(seq -w 1 200)`, run `$C cli bulk-new change new bulk-$i --title "Bulk $i"`, copy `$A` over `goodflows/changes/bulk-$i` with `sed "s/add-login/bulk-$i/"`, run `$C cli bulk change push bulk-$i --json >/dev/null`, stop unless `cli/bulk-new.exit` and `cli/bulk.exit` are `0`, and remove the directory. Then `$C cli rfh-bulk change move bulk-001 ready_for_human`. `$C cli list change list --json` exits `0` with 202 `.changes` (`old-login` has no version). Second view: `$C api page1 GET '/api/v1/projects/{project}/changes?limit=200'` has 200 rows and a non-null `next_cursor`. `$C cli list-text change list` prints 202 lines `<id>  <state>  <title>  <assignee>  <priority>  <tags>  v<N>  <pushed_at>  <links>`; the `add-login` line reads `add-login  in_progress  Sign in  unassigned  none  no tags  v2  …  #1`, rows without links end `-`, and `old-login` shows `no version`. `$C cli list-rfh change list --state ready_for_human --json` lists only `bulk-001`; `$C cli list-ip change list --state in_progress --json` lists only `add-login`; `$C cli list-bad change list --state shipped` exits `1` with the server's `422` naming the seven states.
- **Show.** `$C cli show change show add-login` prints `add-login  Sign in  state in_progress`, `Approved: version 2 approved`, `Version 2 (latest): approved, not archived, valid`, the commit with `branch feat/verify  dirty`, `Change requests: #1` and the three files. `$C cli show-v1 change show add-login --version 1 --json` has `.version` `1` and `.change_requests` naming number `1`. `$C cli show-file change show add-login --file qa-scenarios.md` prints the file byte for byte (`cmp $GF_RUN_DIR/cli/show-file.stdout $A/qa-scenarios.md`). Second view: `$C api cr-1 GET /api/v1/projects/{project}/change-requests/1` has `change_id` `add-login`.
- **Versions.** `$C cli versions change versions add-login` prints `v2 … latest` then `v1`, each with commit, branch, dirty and validity. `$C cli versions-json change versions add-login --json` has `[.versions[].version]` `[2,1]` and only the first `latest`. Second view: `$C api versions GET /api/v1/projects/{project}/changes/add-login/versions` has versions `[2,1]`.
- **Pull fresh.** `rm -rf $A`; `$C cli pull change pull add-login`. Exit `0`, `Wrote version 2 of add-login to goodflows/changes/add-login (3 files)`. Second view: `{ snap; echo "status: [$($C git status --porcelain -- goodflows/changes/add-login)]"; } > $GF_RUN_DIR/pull-fresh.txt` lists the three files and `status: []`, so they equal HEAD's and nothing was staged.
- **Pull over local edits.** `echo local >> $A/change.md`; `mkdir -p $A/specs/login && echo x > $A/specs/login/spec.md`; `snap > $GF_RUN_DIR/pull-before.txt`. `$C cli pull-local change pull add-login` exits `1` naming the local edits `change.md, specs/login/spec.md`, saying version 2 is not newer and nothing was written; `snap > $GF_RUN_DIR/pull-after-local.txt` equals `pull-before.txt` (`cmp`).
- **Pull write failure.** `chmod a-w $GF_CHECKOUT/goodflows/changes`; `$C cli pull-fail change pull add-login --force` exits `1` saying nothing was written; `chmod u+w $GF_CHECKOUT/goodflows/changes`. `{ snap; ls -A $GF_CHECKOUT/goodflows $GF_CHECKOUT/goodflows/changes; } > $GF_RUN_DIR/pull-after-fail.txt` holds the same hashes as `pull-before.txt` and no leftover `.pull-*` entry.
- **Pull --force, --version.** `$C cli pull-force change pull add-login --force` exits `0` with `Deleted: specs/login/spec.md`; `$C git status --porcelain -- goodflows/changes/add-login` is empty and `specs/login` is gone. `$C cli pull-v1 change pull add-login --version 1 --force --json` exits `0` with `.version` `1`; `$C git diff > $GF_RUN_DIR/pull-v1.diff` shows only the `Edited.` line removed from `change.md`. `$C git checkout -- goodflows`.
- **Pull archived.** With `$O` from **Archive is not pushed** still in place, `$C cli pull-archived change pull old-login --force` exits `1` saying `goodflows/changes/archive/2026-11-20-old-login` is the archived change `old-login` and nothing was written; `$GF_CHECKOUT/goodflows/changes/old-login` does not exist.
- **Delete.** `$C cli delete-noyes change delete add-login` exits `2` asking for `--yes`. `$C cli delete-linked change delete add-login --yes` exits `1` naming `#1 (draft)`; `$C api still GET /api/v1/projects/{project}/changes/add-login` is `200`. `$C cli delete change delete bulk-200 --yes --json` exits `0` with `.deleted` true; `$C api gone GET /api/v1/projects/{project}/changes/bulk-200` is `404`.
- **Links.** Needs goodflows_web `97535d5` (add-stored-change-links) or later. `add-login` is `in_progress` and takes no ordinary push, so use a new change: `L=$GF_CHECKOUT/goodflows/changes/linked`; `$C cli new-linked change new linked --title Linked`; copy the three files of `$A` over `$L` with `sed 's/add-login/linked/'`; `$C cli push-linked change push linked --json` exits `0` with `.version` `1`. Add `links: {tickets: ["GOO 1"], threads: ["https://ampcode.com/threads/T-x?token=s3cret"]}` as a front matter line of `$L/change.md`; `$C cli links-bad change push linked` exits `1`, stderr names `links.threads[0]` (the thread entry is not an Amp thread URL; a ticket may contain a space), neither stream contains `s3cret`, and `$C api lb GET /api/v1/projects/{project}/changes/linked` still has version `1`. Replace the line with `links: {tickets: ["GOO-291"], threads: ["https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b"]}`, run `$C cli links-push change push linked --json` (exit `0`, `.version` `2`), then `$C cli links-show change show linked`, which prints `Tickets: GOO-291` and `Threads: https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b` (the full URL). `$C cli links-show-v1 change show linked --version 1 --json` has `.links` null. Second view: `$C api lv2 GET /api/v1/projects/{project}/changes/linked/versions/2` has `.data.links.tickets` `["GOO-291"]`. Set `tickets: [99999999999999999999999]` and run `$C cli links-big change validate linked --local`: exit `1` with `links.tickets[0] holds a number too large to read at line`. Remove the `links:` line.
- **Older server.** `$C old-server` starts a stub of a released server. `$C old-cli old-push change push add-login` and `$C old-cli old-list change list` exit `1` with `the GoodFlows server does not store changes yet`. `mkdir -p $GF_CHECKOUT/.goodflows && sed 's/^project = .*/project = "no-such-project"/' $GF_CHECKOUT/goodflows.toml > $GF_CHECKOUT/.goodflows/other.toml` (a config needs its jobs too); `$C old-cli old-noproject --config .goodflows/other.toml change list` exits `1` with `not found (HTTP 404)`. Second view: `$GF_RUN_DIR/old-server.log` shows each command's `/changes` 404s followed by exactly one `GET …/change-requests?limit=1` probe, `200` for the run's project and `404` for `no-such-project`.

## Gotchas

- goodflows_web servers older than `fb7fe25` (add-stored-changes) have no `/changes` routes; check the precondition before driving, or every step but the older-server one fails with that message. The older-server step uses `$C old-server`, a stub that answers like a released server (same JSON 404 for an unknown route and an unknown project), not a released build.
- `change.md` is `goodflows-change/2` with no `status` key; the server holds the state. `change validate --local` and `change push` refuse `goodflows-change/1` and `status` with `drop status and set format: goodflows-change/2`.
- `change push` needs `change new` first; on an existing directory `change new` keeps the files. Push, pull and new keep `.goodflows/changes/<id>.json`; do not edit it.
- After **Link a change request**, `add-login` is `in_progress`, and the server refuses an ordinary push to it (`change_locked`). That is why **Links** uses its own change.
- The server's archived refusal for pull (a `done` change, or one with an archived version) needs a change archived through a merged change request; `tests/stored_changes.rs` (`pull_refuses_a_change_whose_latest_version_is_archived`) covers it, not this recipe. **Pull archived** drives the checkout's own archive check, which runs first.
- List rows carry `change_requests` (`[]` when unlinked), so `add-login`'s line ends `#1`.
- A pull from a server answering `../`, absolute or non-change paths needs a server that misbehaves; `tests/stored_changes.rs` (`pull_refuses_a_version_with_a_path_outside_the_change_files`) covers it, not this recipe.
- The write-failure step relies on `chmod a-w`; as root it does not fail, so drive it as an ordinary user.
- Never `$C api` an unknown route: the dev server's 404 page echoes the request, key included. Drop such a capture.
