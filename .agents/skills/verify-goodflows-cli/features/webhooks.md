---
paths:
  - "src/change_requests/mod.rs"
  - "src/change_requests/api.rs"
  - "src/output/change_requests.rs"
  - ".amp/plugins/goodflows.ts"
---

# Change request webhooks

An agent asks GoodFlows to POST a change request's events to a webhook URL, such as an Amp thread's, so a person's answer on the dashboard wakes it. `cr webhooks add` reads the URL from stdin, never from argv, and registers it for the branch's change request, `--number N`, or every change request with `--all`, with optional `--type` filters. `cr webhooks list` shows each webhook's id, change request, types, URL host, state, disabled reason and last delivery, and `cr webhooks delete <id>` removes one. No output, text or JSON, ever shows the URL. On a new registration the server returns a one-time `signing_secret`; `--json` passes it through as `.webhook.signing_secret`, and text output does not show it.

## Sub-features

- `webhooks-add` registers the URL piped on stdin for the branch's change request, `-n N` or `--all`, with the `--type` values in order (none means every type); adding the same URL for the same change request again replaces its types (HTTP 200, same id, no `signing_secret`, and any `auth_token` cleared).
- `webhooks-add-refused` exits `2` and sends nothing for empty stdin, two non-empty lines, or `--all` with `--number`, and shows the server's `422` for an unknown type with any echoed URL replaced by `<webhook URL>`.
- `webhooks-list` lists one change request's webhooks, or the project's with `--all`, without any `url`.
- `webhooks-delete` deletes a webhook by id (`204`) without looking up a change request.

## How to get to it (user POV)

- `printf '%s\n' "$URL" | goodflows cr webhooks add [-n N | --all] [--type T]... [--json]`, `goodflows cr webhooks list [-n N | --all] [--json]`, `goodflows cr webhooks delete <id> [--json]`.
- The Amp plugin's `goodflows_watch_change_request` tool runs `cr webhooks add --json` with its thread's URL; this recipe drives only the CLI.

## Driving it with control-goodflows-cli

Preconditions: a goodflows_web revision with the add-project-event-webhooks and add-webhook-auth-and-signing changes (`POST|GET /api/v1/projects/<project>/webhooks`, `DELETE …/webhooks/<id>`). Builds on [Change request lifecycle](./change-request-lifecycle.md) through **Push** (change request 1 is the draft or open change request of `feat/verify`). Use `U=https://hooks.example.test/verify/$RUN_ID-secret` as the URL; it must not appear in any saved stdout or stderr.

- **Add.** `printf '%s\n' "$U" | $C cli webhooks-add cr webhooks add --type answer_recorded --type verdict_changed --json`. Exit `0`; `.type` is `webhook`, `.action` `add`, `.webhook.change_request` `1`, `.webhook.types` `["answer_recorded","verdict_changed"]`, `.webhook.url_host` `hooks.example.test`, `.webhook.signing_secret` starts with `whsec_`, and `.webhook` has no `url`. `$C api webhooks-1 GET '/api/v1/projects/{project}/webhooks?change_request=1'` holds that one webhook, whose `url_sha256` is `printf '%s' "$U" | sha256sum`.
- **Replace types.** `printf '%s\n' "$U" | $C cli webhooks-add-again cr webhooks add -n 1 --type task_created`. Exit `0`, printing the same id with `task_created`; the `api` list still holds one webhook for change request 1. With `--json` (`webhooks-add-again-json`), `.webhook` has no `signing_secret`.
- **Project-wide.** `printf '%s\n' "$U" | $C cli webhooks-add-all cr webhooks add --all --json`. Exit `0`; `.webhook.change_request` is `null`, `.webhook.types` `[]`, and `.webhook.signing_secret` is set, since this is a new registration.
- **Refused before sending.** `printf '' | $C cli webhooks-add-empty cr webhooks add -n 1`, `printf 'https://a.example.test\nhttps://b.example.test\n' | $C cli webhooks-add-two cr webhooks add -n 1` and `printf '%s\n' "$U" | $C cli webhooks-add-both cr webhooks add -n 1 --all` each exit `2`, and the `api` list is unchanged.
- **Server refusal.** `printf '%s\n' "$U" | $C cli webhooks-add-422 cr webhooks add -n 1 --type no_such_type`. Exit `1` with `cr webhooks add failed: request rejected (HTTP 422)` naming `types`; neither stream contains `$U` (`grep -F "$U" $GF_RUN_DIR/cli/webhooks-add-422.*` finds nothing).
- **List.** `$C cli webhooks-list cr webhooks list` prints one line per webhook of change request 1 with its id, `#1`, its types, `hooks.example.test` and `active`. `$C cli webhooks-list-all cr webhooks list --all --json` holds both webhooks, the project-wide one with `change_request` `null`, and no object has a `url` or `signing_secret` field. `$C cli webhooks-list-both cr webhooks list --all -n 1` exits `2`.
- **Delete.** Take the project-wide webhook's id and run `$C cli webhooks-delete cr webhooks delete <id> --json`. Exit `0`; `.action` is `delete` and `.webhook` is `{"id": "<id>"}`. The `api` list `GET /api/v1/projects/{project}/webhooks` no longer holds it.
- **No URL anywhere.** `grep -rF "$U" $GF_RUN_DIR/cli/` finds nothing.

## Gotchas

- `$C cli` inherits stdin, so pipe the URL into `$C cli`, never into `goodflows` directly, or the run loses its saved output.
- A terminal stdin is refused before anything is read (exit `2`); always pipe, even for a refusal case.
- The server owns the URL rules: it refuses with a `422` keyed `url` anything not `https` (except `http` to a loopback host in dev and test), a URL with `user@`, a URL over 2048 bytes, and an IP-literal host in a loopback, private, link-local or other refused range. Use an `https` host name.
- A project holds at most 100 webhooks, active or disabled; that limit is a `422` on `detail`, not `url`.
- `$C cli` echoes stdout, so `cr webhooks add --json` on a new webhook shows its `whsec_` signing secret in the transcript and saves it in `$GF_RUN_DIR/cli/*.stdout`. It dies with the run's database; do not paste it into `run.md` or a reply. The CLI has no command for the server's `rotate_secret` route.
- Deliveries are not driven here: they need a reachable receiver and belong to goodflows_web's verification.
