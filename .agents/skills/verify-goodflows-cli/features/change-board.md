---
paths:
  - "src/change_requests/board.rs"
  - "src/change_requests/stored.rs"
  - "src/change_requests/changes.rs"
  - "src/change_requests/git.rs"
  - "src/output/change_requests.rs"
---

# Change board

A person or agent manages a stored change as a work item from the terminal: moves it across the board and approves it, edits its title, assignee, priority, tags and board position, manages the project's tags, reads its recorded moves, and uploads the default branch's specs the server validates changes against.

## Sub-features

- `change-move`: moves a change to `backlog`, `ready_for_human`, `ready_for_agent`, `in_progress` or `abandoned`; the move to `ready_for_agent` approves the version the sync record names when the copy is synced, or `--version N`; refusals name the reason, the states and a next step.
- `change-set`: edits work fields in one `PATCH`, naming an unknown assignee, tag or neighbor.
- `change-tags`: lists, creates, renames, recolors and deletes tags (`delete` needs `--yes`).
- `change-moves`: lists every recorded move newest first.
- `change-specs-push`: uploads `goodflows/specs/` at `origin/<default_branch>`'s tip with the archived change ids; the gated moves and `change archive` do it first unless the server already has that commit.
- `change-validate-server`: `change validate` without `--local` uploads the specs first, runs push's own checks, sends each change to `POST …/changes/validate` (at most 4 at once, reported in id order), and reports the server's `{path, message}` errors and warnings; `--local` checks offline with no config or key.
- `change-archive-server`: `change archive` without `--local` validates through the server and still refuses a delta that does not merge here or an unarchived `depends_on`.

## How to get to it (user POV)

- `goodflows change move <id> <state> [--note <text>] [--version N] [--no-fetch]`, `change set <id> [--title] [--assignee <email>|none] [--priority <p>] [--tags a,b] [--before|--after <id>]`, `change tags list|create|edit|delete`, `change moves <id>`, `change specs push [--no-fetch]`, `change list [--assignee] [--tag] [--priority] [--sort updated|rank|priority]`, `change validate [<id>...] [--no-fetch|--local]` and `change archive <id> [--no-fetch]`, each with `--json`.

## Driving it with control-goodflows-cli

Preconditions:

- The baseline, on a goodflows_web with add-change-states, add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests built: `$C api openapi GET /api/v1/openapi` lists `/api/v1/projects/{project}/changes/{change_id}/state` and `/api/v1/projects/{project}/specs`. The scratch checkout's `origin` has `main`, the project's `default_branch`, holding `goodflows/specs/auth/spec.md`. Let `A=$GF_CHECKOUT/goodflows/changes/add-login`.

- **Create and push.** `$C cli new change new add-login --title "Sign in"`, fill `$A` with a valid delta at `specs/auth/spec.md`, then `$C cli push change push add-login`. Exit `0`, version `1`.
- **Move to ready_for_human.** `$C cli rfh change move add-login ready_for_human --json` exits `0` with `.type` `change_move`, `.schema_version` `2`, `.state` `ready_for_human`. Second view: `$C api specs GET /api/v1/projects/{project}/specs` has `.data.commit` equal to `git rev-parse origin/main`.
- **Approve.** `$C cli approve change move add-login ready_for_agent --note "Looks right" --json` exits `0` with `.approved_version` `1`. Second view: the server log shows no second `PUT …/specs`.
- **Refused moves.** `$C cli start change move add-login in_progress` exits `0`; `$C cli back change move add-login backlog` exits `1` naming `transition_not_allowed`, `in_progress` and `backlog`. `$C cli bad change move add-login shipped` exits `2` and sends nothing.
- **Fields and tags.** `$C cli tag change tags create ui --color blue` exits `0`; `$C cli set change set add-login --priority high --tags ui --json` exits `0` with `.change.priority` `high`; `$C cli list change list --tag ui --priority high --json` lists only `add-login`; `$C cli del-noyes change tags delete ui` exits `2`.
- **Moves.** `$C cli moves change moves add-login --json` exits `0` with `.moves` newest first: the start, the approval with `version` `1` and note `Looks right`, the move to `ready_for_human`, and the creation from null to `backlog`.
- **Specs push.** `$C cli specs change specs push --json` exits `0` with `.unchanged` true. `git remote set-url origin /nonexistent`; `$C cli specs-fail change specs push` exits `1` naming the fetch and `--no-fetch`; restore `origin`.
- **Validate through the server.** `$C cli validate change validate add-login --json` exits `0` with `.type` `change_validation`, `.schema_version` `2` and `.files[0].errors` `[]`; the server log shows one `POST …/changes/validate`. `$C cli validate-local change validate add-login --local --json` exits `0` with no request in the server log.
- **Archive through the server.** The launch's scratch checkout has no `origin/HEAD`, which `change verified` takes as its default `--base`, so run `$C git remote set-head origin main` first. Then `$C cli verified change verified add-login`, then `$C cli archive change archive add-login` exits `0`; the server log shows `POST …/changes/validate` before the directory moves to `goodflows/changes/archive/`.

## Gotchas

- Production goodflows_web does not serve `/changes/{id}/state` or `/specs` yet; drive this against a goodflows_web main checkout (c8a39a7 or later).
- Moves to `ready_for_human` and `ready_for_agent` and `change archive` fetch `origin/<default_branch>` first; a checkout without `origin` fails them unless `--no-fetch` is given.
- The approving move needs a synced copy; after editing `$A` without pushing it exits `1` naming `ahead`.
