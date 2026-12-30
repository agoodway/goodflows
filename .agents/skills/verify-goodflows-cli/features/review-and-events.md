---
paths:
  - "cli/src/cr.blood"
  - "cli/src/cr_actions.blood"
  - "cli/src/cr_view.blood"
  - "cli/src/events.blood"
---

# Review and events

When the policy flags something for a person, the change request's review packet lists each item with the answers it allows. A person (or an agent acting for one) answers items at the current head, the answers open tasks for the agent, and the agent marks them done. An agent waits for a verdict state with `cr wait`, follows project events with `events`, takes the merge slot with `cr lease`, and reports the merge with `cr merged`.

## Sub-features

- `review-packet` shows the packet in Markdown and JSON.
- `review-answer` answers an item; a stale head is refused with a clear message.
- `review-reapply` re-applies earlier answers after a push, by id or with `--untouched`.
- `review-tasks` lists tasks and marks one done.
- `cr-wait` waits for a verdict state and exits `75` on timeout.
- `events-page` reads events and resumes from the integer cursor.
- `events-number` reads only one change request's events with `-n`.
- `lease` acquires, heartbeats and releases the merge slot, or explains why not.
- `cr-merged` reports the merge.

## How to get to it (user POV)

- `goodflows cr review`, `goodflows cr answer <item> <approve|reject|choose|request_change> [--option o] [--note n] [--head sha]`, `goodflows cr reapply [-n N] <item>… [--head sha]` (at most 200 ids, each named once), `goodflows cr reapply --untouched [--head sha]`, `goodflows cr tasks [--state s]`, `goodflows cr tasks done <id>`, `goodflows cr wait --until <states> [--timeout s] [--interval s]`, `goodflows events [-n N] [--after c] [--limit 1-200] [--wait 0-30] [--follow]`, `goodflows cr lease acquire [--base rev | --no-fetch]`, `goodflows cr lease heartbeat|release <lease id>`, `goodflows cr merged --commit <rev> [--target branch] [--lease id]`, each with `--json`.

## Driving it with control-goodflows-cli

Preconditions: builds on [Change request lifecycle](./change-request-lifecycle.md) through **Push** and **States** (change request 1 is `open` with claims whose only fact is `proof: stated`, below the default `min_proof_level` `ran`), under the default policy.

- **Packet.** `$C cli review cr review` and `$C cli review-json cr review --json`. Exit `0`; `.packet.items` has one `unproven_claim` item for rule `proof_below_minimum` with `answers` `["approve", "request_change"]`, and the Markdown prints a `goodflows cr answer -n 1 <id> … --head <HEAD>` line per answer.
- **Answer.** Take the item's id (`jq -r '.packet.items[0].id'`) and run `$C cli answer cr answer <id> request_change --note Add-a-test --json`. Exit `0`. `$C cli answer-stale cr answer <id> approve --head 0000000000000000000000000000000000000000` exits `1` with `change request #1 moved to head <HEAD> since the answer's head; read goodflows cr review again`.
- **Tasks.** `$C cli tasks cr tasks --json` lists one task (`.tasks[0].state` `open`, `answer` `request_change`); `$C cli task-done cr tasks done <task id>` exits `0`, and `$C cli tasks-done cr tasks --state done` lists it.
- **Wait.** `$C cli wait cr wait --until mergeable --timeout 3 --interval 1`. Exit `75` with `Timed out before the verdict reached mergeable.` while it is not. `$C cli wait-now cr wait --until needs_review,blocked,pending --timeout 3` exits `0` at once.
- **Events.** `$C cli events events --limit 5 --json`; it holds five events and `next_cursor` is the integer `5`. `$C cli events-next events --after <that cursor> --limit 200 --json` returns the later events, starting at id `6`. `$C cli events-wait events --after <latest cursor> --wait 2` returns after about two seconds with no events and prints `next cursor: <same>`.
- **Events of one change request.** `$C cli events-number events -n 1 --limit 200 --json` exits `0`, and every event's `number` is `1` (`jq '[.events[].number] | all(. == 1)'`). The server log's request line omits the query string, so it does not show `change_request=1`. The refusal against a server without the filter (exit `1`, `events failed: the server does not support the change request filter`, no events printed) is not driven live, since no launch here runs such a server; `events_number_refuses_a_page_of_another_change_request` in `tests/change_requests.rs` covers it. `$C cli events-number-zero events -n 0` exits `2`.
- **Lease refused.** `$C cli lease-refused cr lease acquire`. While the verdict is not `mergeable` it exits `1` with `cr lease acquire failed: conflict (HTTP 409): ` followed by the server's body, whose `errors.error` is `not_mergeable`, and no lease is held.
- **Re-apply.** Needs a goodflows_web build with `add-review-answer-reapply`; check that `/api/v1/openapi` has a `post` on `.../review/reapply` first. Approve the packet item (`$C cli answer-approve cr answer <id> approve --json`), commit a one-line change to an unrelated file (not `--allow-empty`: an identical diff carries the answer forward), set the claims file's `head:` to the new HEAD and run `cr claims` (without claims at the new head the packet has no items and the verdict is `pending` with `claims_missing`), then `cr push`. `$C cli review-earlier cr review` prints ``- earlier answer: approve by user <id> at head `<old12>` `` (the first 12 characters of the old head), `- since then: 1 commit; it has no paths to compare; …`, the `goodflows cr reapply -n 1 <id> --head <HEAD>` command, and `1 more item has an earlier answer that can be re-applied but changed or may have changed since` (an `unproven_claim` has no paths, so it is never untouched). `review-earlier-json` with `--json` has `.packet.items[0].earlier_answer.reapplicable` true. `$C cli reapply-untouched cr reapply --untouched --json` exits `0` with `.answers` `[]` and `.skipped[0].reason` `item_paths_unknown`, without posting. `$C cli reapply-stale cr reapply <id> --head 0000000000000000000000000000000000000000` exits `1` with `moved to head <HEAD>; nothing was re-applied`. `$C cli reapply cr reapply <id> --json` exits `0`, and `.answers[0].answer.reapplied_from.head` is the old head. `$C cli reapply-again cr reapply <id>` exits `1` naming `<id>` with `answered_at_head`. A non-empty `--untouched` run needs a `sensitive_path` or `open_item` item; `reapply_untouched_picks_only_items_whose_paths_and_content_did_not_change` in `tests/change_requests.rs` covers it. Against a server without the route, `cr reapply <id>` exits `1` with `the server does not support re-apply yet` after only the OpenAPI read; `reapply_says_when_the_server_does_not_describe_the_route` in `tests/change_requests.rs` covers it when no such server runs.
- **Lease.** Make the verdict `mergeable`. After **Re-apply** the packet item is approved at HEAD, which is enough when this run has no scenario sets. When [Scenario sets](./scenario-sets.md) ran first, also upload passing runs for each set at HEAD (as in [Verify runs](./verify-runs.md), one run folder per set, every result `passed`). Check `$C cli verdict-ready cr verdict` reads `mergeable` with `review: 1/1 items cleared`. `$C cli lease cr lease acquire --json` returns `.lease.id` with `state` `active`; `$C cli heartbeat cr lease heartbeat <id>` moves `expires_at` later; `$C cli release cr lease release <id>` prints `state: released`; releasing it again exits `1` with `cr lease release failed: conflict (HTTP 409): ` followed by the server's body, whose `errors.error` is `lease_not_active`.
- **Merged.** On `main` in the scratch checkout, `$C git merge --no-ff -qm merge feat/verify`, `$C git push -q origin main`, then `$C cli merged cr merged -n 1 --commit HEAD`. Exit `0` printing `#1 merged`; `cr-1` read through `api` has `state` `merged` and `merge.merged_commit` equal to the merge commit (`merged_without_lease` true when no lease was held). Check out `feat/verify` again afterwards. [Review policy](./review-policy.md)'s **Calibration** also merges change request 1 and needs `cr ready` first, which a merged change request refuses; in a run that drives both, drive Calibration first. Here `git merge` is then already up to date and `cr merged` returns the stored merge, exit `0`.

## Gotchas

- Answers are per head: any commit after answering makes the answers stale and the packet asks again. Tasks opened by an answer turn `stale` too, which is why **Tasks**, **Wait** and **Lease refused** come before **Re-apply**'s commit.
- A second `cr lease acquire` by the same change request returns its own active lease. `slot_taken` needs a second change request on another branch targeting `main`.
- `--note` values above contain no spaces only to keep the commands copyable; spaces work when quoted.
- `events --follow` never exits by itself; drive it with `timeout 5 …` inside `$C cli` only when a recipe needs it, and expect exit `124`.
- A `410` from `events --after` means the cursor fell out of retention: the CLI exits `1` and says to resync from current state, then read with `--after <latest_cursor>`. With `--follow` it prints a `Note:` and continues after `latest_cursor`.
