---
paths:
  - "cli/src/layers.blood"
  - "cli/src/config_show.blood"
  - "cli/src/catalog.blood"
  - "cli/src/schema.blood"
  - "cli/schema_rules.json"
  - "cli/src/cr_validate.blood"
  - "cli/src/*code_review*.blood"
  - "cli/src/cr.blood"
  - "cli/src/history_client.blood"
---

# Code reviews

A reviewer can validate preferences and evidence offline, publish the exact review they prepared and check whether it still covers the change request's head. These records are separate from human review answers.

## Sub-features

- `review-preferences` checks global and role settings across layers, including CI.
- `review-document` describes and validates code-review/1 without a server.
- `review-upload` preserves attribution and handles identical or conflicting writes.
- `review-coverage` reads current coverage and respects restricted evidence.
- `review-recovery` reconciles an uncertain upload before retrying the original snapshot.

## How to get to it (user POV)

- `goodflows validate`, `goodflows config show --sources`, `goodflows schema list`, `goodflows schema show code-review/1 --json`, `goodflows cr validate review.json --json`.
- `goodflows cr code-reviews upload <file>`, `list` or `show <review-id>`, by branch or with `-n <number>`, in text or with `--json`.

## Driving it with control-goodflows-cli

Preconditions: a fresh baseline launch with Web's code-review/1 routes and default port range (4400–4499). Use synthetic data only. Set `O=$(dirname "$GF_CHECKOUT")/offline; D=$GF_CHECKOUT/.goodflows; mkdir -p "$O" "$D"`. Run `$C review <unique-name> <mode> <CLI arguments…>` from the repo root. Check `cli/<name>.cmd`, `.exit`, `.stdout` and `.stderr` in `$GF_RUN_DIR`; the helper's exit is not the CLI's exit.

1. **Preferences.** Put a valid job in `$O/goodflows.toml` (copy the checkout's `[[jobs]]` section). Run `$C review base offline validate` before and after adding `[code_review]` with providers `['thread','codex','host']`, models `['unavailable']`, configured fallback, xhigh effort, false cross-vendor preference, `timeout_secs=1` and `max_parallel=2`, using a new capture name each time. Both exit 0. Replace the table contents with each of `timeout_secs=0`, `providers=['host','host']`, `models=[]`, `roles.typo.effort='low'`, `api_key='fake'`, `fallback='configured'` alone. Expect exit 2 naming the setting.
2. **Layers.** Replace the table with `effort='high'` and `roles.refutation.models=['a','b']` under `[code_review]`. Set `code_review.roles.refutation.models=['repo']` in `$O/goodflows.repo.toml` and `code_review.roles.refutation.effort='max'` in `$O/goodflows.local.toml`. Compare `$C review layers offline config show --sources --json` with `$C review layers-ci ci config show --sources`. Check all three sources, replacement rather than append, and no local effort in CI. Move those three files out of `$O` before continuing.
3. **Template.** Run `$C review formats offline schema list` and `$C review schema offline schema show code-review/1 --json`. Check syntax, limits, permanent storage warning and validator. Fill `.template | fromjson` with a fresh UUID (`cat /proc/sys/kernel/random/uuid`), 64 lowercase hex digits, reviewer name, report, `dirty:false`, `outcome:"ship"` and no findings. Write `$O/review.json`. `$C review valid offline cr validate review.json --json` must return kind `code_review`, no errors and exit 0.
4. **Reject before lookup.** Make separate `.json` variants in `$O` for broken syntax, duplicate keys (edit raw bytes), `PRIVATE_MARKER` as an extra key, null reviewer model, short commit, line without path, 201 findings, a title of 150 `é` plus `x`, and 1,048,577 report bytes. Validate together with `offline cr validate --json <paths…>`. Copy each to `$D` and run `$C review bad-<name> record cr code-reviews upload .goodflows/<name>.json` without `-n`. Expect exit 1, no marker, and only `mode=record` in each `.http`: this mode rejects and records any lookup or submission.
5. **Maximum input.** Follow [Change request lifecycle](change-request-lifecycle.md) through **Open from claims** to get draft 1 with `H=$($C git rev-parse HEAD)`. Set `R=/api/v1/projects/{project}/change-requests/1/code-reviews`. Use a fresh ID, H's parent, dirty true, `fix_first`, 200 findings (e.g. `{"severity":"note","confidence":"confirmed","title":"quoted","description":"a \"quote\""}`), one title of 150 `é` and a 1,048,576-byte ASCII report. Encode UTF-8 and pad the JSON bytes with spaces to 2,097,152. `$C review max pass cr code-reviews upload .goodflows/max.json --json` should show one POST, a summary-only `code_review_uploaded` and exit 0. Compare `$C api max GET "$R/$id" >/dev/null`'s saved `.data` against every supplied field except `format`; coverage is false. Append one space and rerun with `record`: exit 1, no requests, same bytes.
6. **Coverage.** Save `cr verdict -n 1 --json` via `$C cli` before and after two `pass` uploads on H, dirty then clean, fresh IDs, `dont_ship`, one confirmed blocker each. The verdict stays unchanged. Compare `pass cr code-reviews list -n 1 --json` with `$C api reviews GET "$R"`: `code_reviews` newest first, one blocker each, only clean covers H. Run `pass cr code-reviews show <clean-id> -n 1` with and without `--json`. Append a line to `$GF_CHECKOUT/lib/login.ex`, `$C git commit -qam more`, `$C cli advance cr push --json -- -u origin HEAD`. Repeat show: reviewer and poster remain distinct, the `code_review` event retains H and evidence but coverage flips to false.
7. **Race and conflict.** Run two `pass` commands concurrently with different capture names and the same fresh file (`printf '%s\n' race-a race-b | xargs -P2 -I% "$C" review % pass cr code-reviews upload .goodflows/race.json -n 1 --json`). Both succeed; the API list contains one matching ID. Keep the original for replay. Change only the report in a copy to `PRIVATE_MARKER`. Upload that copy in `pass` and `conflict` modes, text and JSON. Both real and injected 409s must give a conflict, one POST, exit 1, no marker and no stored change.
8. **Lost replies.** Use `cr code-reviews upload .goodflows/<name>.json -n 1 --json` for each mode. `drop` forwards a fresh upload and discards the successful response. Expect one POST, one member GET, success and one stored copy. `retry-edit` delays the first reply by 250 ms, returns 503 with Retry-After 1 without forwarding, then replaces the file's report with `EDITED_DURING_WAIT`. Save the original before invoking. Check at least one second from the 503's `at=` to GET arrival, member 404, collection 200 and a second POST. Check the server stored the original and the local edit remains. `lost` drops without forwarding: use the conflicting copy from step 7 and expect conflict after one member GET. `long` returns 429 with Retry-After 11: use a fresh ID and expect exit 1, ID and retry advice, no GET or retry.
9. **Boundaries.** With `-n 1`, use `exhaust` on a fresh upload: expect three 503 POSTs with `same_id=True`, each followed by member 404 and empty list 200, exit 1 and intact input. `redact` on show of the race ID nulls reviewer, posted_by, findings and report; check JSON nulls and restricted text. Use `missing` on list and `forbid` on upload: 404 and 403 respectively, exit 1 without retry. Run `$C cli close cr close -n 1`; in `pass` mode show and replay the original race file by number, then try a fresh ID. Only the latter fails (inactive); confirm absence via API. Run `ambiguous` on upload for a lost reply with both GETs 404. Save `$C api other-review GET "$R/$race_id" >/dev/null` and use `wrong` on a different ID for a 201 containing that saved record. Each fails after one POST.

## Gotchas

- `offline` and `ci` run in `$O` with a fresh HOME, no reporting URL or credentials, and only `ci` sets `CI=true`. Other modes run in `$GF_CHECKOUT`. Only `retry-edit` changes input; use a regular `.goodflows/<name>.json` with the path immediately after `upload`.
- `pass` forwards to the run's Web. Each invocation owns its own proxy, including during a race. `.http` has the mode, monotonic seconds at request arrival, method, path without query, status and reply time. No request headers or evidence bodies belong in the trace. Use separate API reads as proof of storage, not the synthetic replies.
