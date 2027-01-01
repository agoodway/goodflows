This guide ships in the binary, so it describes the goodflows that printed
it. Pass `--config PATH` to every command below when the run used it.

The config can be layered: `goodflows.repo.toml` and `goodflows.local.toml`
beside it override parts of it, and CI skips the local one. When a job or
setting is not what the file says, `goodflows config show --sources` prints the
merged config and which file set each key.

## Exit codes

| Exit | Meaning | Next step |
|---|---|---|
| `0` | Every selected job passed or was skipped, and every required job passed | Green |
| `1` | A job failed or timed out, a required job did not pass (even with no failed job), a `--require-complete` run was incomplete, a `--require-reporting` record was not acknowledged, or goodflows hit a runtime error after it accepted the command and config | Read the `Failures` section and `requirements.unmet`; the command is right |
| `2` | A usage or config error: bad arguments, no config, a config that does not parse or validate, an unknown workflow, job, environment or run id, enforcement flags that cannot be honoured, or no record for `last` or `run --failed` | Fix the command or the config, then run it again |
| `75` | Only from `wait` and `cancel`: the run is still going; from `cr wait`: the verdict is not there yet. Neither a pass nor a fail | Run the same command again |
| `130`, `143` | Interrupted by SIGINT or SIGTERM; `cancel` makes a detached run exit `143` | Rerun when nothing interrupts it |

`last` and `wait` exit with the exit code of the run they report, so `1`
means that run failed. Their own usage errors, and `last` with no record,
exit `2`.

## Error codes

With `--json`, a command that cannot do what it was asked ends with one
`{"type":"error","code":...}` event. Text mode prints the message after
`Error:`, and a suggestion after `Hint:` when there is one, such as a close
match for a misspelled job.

| `code` | Exit | Meaning |
|---|---|---|
| `usage` | `2` | The arguments did not parse, or combine flags that do not go together |
| `missing_config` | `2` | No `goodflows.toml` or `.goodflows.toml`, or the `--config` file cannot be read |
| `config_parse` | `2` | The file, or one of its layers, is not valid TOML, or has an unknown key or a wrong type |
| `config_invalid` | `2` | The file parsed but failed validation; `problems` lists every problem |
| `no_default_workflow` | `2` | The file has no default workflow and the command named none |
| `unknown_workflow` | `2` | The workflow name is not in the file; the message lists the names that exist |
| `unknown_job` | `2` | A `--jobs` name is not in the selected workflow; the message lists the names that exist |
| `unknown_environment` | `2` | The `--env` name is not in the file |
| `no_last_run` | `2` | `last` or `run --failed` found no recorded local run of that config, or `run --failed` named a different workflow or `--env` |
| `no_failed_jobs` | `2` | `run --failed` found nothing to rerun |
| `unknown_required_job` | `2` | A `--require-passed` name is not a job of the root workflow |
| `overrides_rejected` | `2` | `--reject-overrides` found a `.repo.toml` or `.local.toml` layer that would apply |
| `reporting_unavailable` | `2` | `--require-reporting` found no `[reporting]` block with `history = true` and a project, or an unset URL or key variable |
| `unknown_run` | `2` | `status`, `wait` or `cancel` found no detached run with that id beside that config |
| `config_exists` | `2` | `init` would overwrite an existing config; pass `--force` |
| `ambiguous_harness` | `2` | `skills install` detected harnesses that load different directories; pass `--harness` |
| `no_skills_installed` | `2` | `skills update` found no goodflows skills in `.agents/skills`, `.claude/skills` or `.grok/skills`; run `skills install` |
| `secret_unavailable` | `1` | A secret a selected job lists could not be read from 1Password before any job started; `secret` names the variable, and no job ran |
| `runtime` | `1` | Anything else that stopped goodflows |

`goodflows list` and `goodflows list --workflows` show the names that exist.

## Errors from `cr`, `features`, `policy`, `events` and stored `change` commands

These commands have no codes of their own. Their `error` event has one of
these codes:

| `code` | Exit | Meaning |
|---|---|---|
| `usage` | `2` | The arguments did not parse or do not go together, such as `--env cannot be used with cr commands`, `--state cannot be used with cr tasks done`, `--base` with `--no-fetch`, a `cr answer` value other than `approve`, `reject`, `request_change` or `choose`, `cr reapply` with no item id and no `--untouched`, with both, with more than 200 ids or with an id named twice, or `cr webhooks add` with stdin that is a terminal, empty, more than one non-empty line, not UTF-8, or longer than 64 KiB |
| `missing_config`, `config_parse`, `config_invalid` | `2` | The config, as for a run. `cr validate`, `features validate`, `change validate --local`, `change verified` and `change archive --local` read no config |
| `queue_absent`, `queue_removed`, `queue_replaced`, `queue_expired` | `1` | `cr queue wait` only: the change request is not queued, its entry was removed (the error carries `reason` only when the server's removal event supplies one, saying why: `left`, `closed`, `merged`, `head_changed`, `retargeted`, `ineligible` or `claim_expired`), another entry replaced it, or its turn's `claim_by` passed. It never joins again by itself; join with `goodflows cr queue join` and wait again |
| `runtime` | `1` | Everything else: no `[reporting]` block, `GOODFLOWS_URL` or `GOODFLOWS_API_KEY` unset, a file that fails its checks, a git failure, or an error from the server |

`cr wait` exits `75` when `--timeout` passes before the verdict reaches a
wanted state, and a signal makes any of them exit `128` plus its number,
such as `130`.

A server error reads `<command> failed: <reason> (HTTP <status>): <body>`,
such as `cr ready failed: forbidden (HTTP 403)` for a key without write
access. In the errors of `cr webhooks add`, the webhook URL read from stdin
reads `<webhook URL>` wherever the server's body quotes it. Nothing is
retried, except two kinds of request. The commit of `cr runs upload`
retries a `503` five times. A `change move`, each change's validation
in `change validate`, and the archive push of `change archive` are sent again on a `503` with
`retry-after`, up to 3 times, waiting the seconds it names and at most 10.
The CLI rewrites the server's conflicts below, and the `404` and `403`
the table names, into a message that says what to do. Each one still has
`code` `runtime` and exits `1`, so match the conflict in `message`, not
`code`. Any other `409`, and any other `404` or `403` of those commands,
keeps the generic message.

| Server conflict | Command | Next step |
|---|---|---|
| `slot_taken` | `cr lease acquire` | With a holder, another change request holds the target branch's merge slot until the time the message names; wait for it to merge or expire, then acquire again. Without one, the slot is kept for the merge queue's turn, and the message names the next change request and this one's position when the server sends them; join with `goodflows cr queue join`, wait with `goodflows cr queue wait`, then acquire with `--queue-entry <entry_id>` |
| `not_open`, `stale_head`, `target_changed`, `not_mergeable`, `already_leased` | `cr queue join` | Nothing was queued, and the message names the code: make the change request ready, check its reported head or target with `goodflows cr status`, see `goodflows cr verdict`, or merge under the lease it already holds or release it with `goodflows cr lease release <lease_id>`; then join again |
| `stale_queue_entry` | `cr lease acquire --queue-entry` | That entry no longer has the turn and nothing was acquired; wait with `goodflows cr queue wait -n <N>`, then acquire with the `entry_id` it prints |
| `lease_not_active` | `cr lease resolution` | The lease is unknown, released or expired; acquire a new one with `goodflows cr lease acquire` |
| `needs_review` | `cr lease heartbeat` | The verdict needs review, so the server released the lease; answer the review (`goodflows cr review`), then acquire again |
| `stale_head` | `cr lease resolution` | The change request moved to the head the message names after the lease was taken; nothing was recorded; acquire a lease at that head, merge again and report again |
| `413` | `cr lease resolution` | The report is larger than the server accepts; nothing was recorded; merge the target into the branch by hand and push it with `goodflows cr push` |
| `422` | `cr lease resolution` | The server refused the fields the message names; nothing was recorded; when it names `paths`, merge the target into the branch by hand and push it with `goodflows cr push`, otherwise upgrade goodflows and report again |
| `orchestrator_forbidden` (`403`) | `cr questions answer`, `cr merge-approval record` | The review policy does not let the project's orchestrator make this decision, and nothing was stored; ask another member to decide |
| `already_answered` | `cr questions answer` | The question has another answer, which stands; read it with `goodflows cr questions` |
| `too_many_questions` | `cr questions add` | The change request holds the most questions it may, and this one was not stored; ask the person in the thread |
| `not_orchestrator` (`403`) | `cr merge-approval record` | This key's member is not the project's orchestrator, and nothing was stored; the member the review policy names records it |
| Different Git facts for the head | `cr open`, `cr claims`, `cr push` | That HEAD was reported against the target with another merge base; make a new commit, or retarget, and report again |
| Different claims for the head | `cr open`, `cr claims` | Claims are fixed per head; commit the change, set the file's `head` to the new HEAD, and upload again |
| The change request moved to another head | `cr answer` | Read `goodflows cr review` again and answer at the new head |
| The change request moved to another head | `cr reapply` | Nothing was re-applied; read `goodflows cr review` again and re-apply or answer the items at the new head |
| `previous_version` is not current | `policy set` | Another write landed first; read `goodflows policy get`, make the change again, and set it |
| `change_not_approved` | `cr open --change` | The change is not `ready_for_agent` or later, so no one has approved it and nothing was opened; approve it with `goodflows change move <id> ready_for_agent` (from `abandoned`, move it to `backlog` first), then run `cr open` again |
| `change_done` | `cr open --change` | The change is `done`, which is final, and nothing was opened; for more work, create a new change with a new id |
| `change_not_found` (`404`) | `cr open --change` | The project has no stored change with that id, and nothing was opened; push it, approve it with `goodflows change move <id> ready_for_agent`, then run `cr open` again |
| `change_not_approved` | `cr reopen` | The linked change is no longer approved, for example because a push sent it back to `ready_for_human`, so the change request stays closed; approve the change with `goodflows change move <id> ready_for_agent`, then reopen |
| `transition_not_allowed` | `change move` | No one makes that move from the change's state, and nothing moved; the message names both states and what to do from there. A `done` change stays `done` |
| `state_derived` | `change move` | Only the change requests make that move (into `in_review` or `done`, or from `in_review` back to `in_progress`); open, ready, merge or close the change request with `goodflows cr` instead |
| `change_request_active` | `change move` | Draft or open change requests, named in the message, link the change, so it was not abandoned; close them with `goodflows cr close -n <number>` first |
| `approver_forbidden` (`403`) | `change move` | The project's `scenarios.approver` does not let this key's member approve the change, so it was not moved; ask a member the policy allows to run `goodflows change move <id> ready_for_agent` |
| `change_invalid` | `change move` | The server validated the latest version against the project's specs snapshot and found errors, which the message lists with their files; the change stays where it was; fix them, push, and move it again |
| `version_conflict` | `change move` | A newer version exists, and the message names it; nothing was approved; read it with `goodflows change pull <id>`, then approve it |

These lease conflicts keep the generic message. The server's code is in
the body after the prefix, and the body can quote anything, so match the
prefix the CLI writes first:

| Server conflict | Message starts | Next step |
|---|---|---|
| `not_mergeable` | `cr acquire failed: conflict (HTTP 409): ` | The verdict is not `mergeable`, and the body names its state; read `goodflows cr verdict` |
| `stale_head` | `cr acquire failed: conflict (HTTP 409): ` | HEAD is not the change request's reported head, which the body names; run `goodflows cr push` or `goodflows cr claims`, or check out that head |
| `not_open` | `cr acquire failed: conflict (HTTP 409): ` | The change request is not open; run `goodflows cr ready` first |
| `lease_not_active` | `cr heartbeat failed: conflict (HTTP 409): ` or `cr release failed: conflict (HTTP 409): ` | The lease is unknown, released or expired; acquire a new one with `goodflows cr lease acquire` |

`cr reapply` is all or nothing. A `422` that refuses some items fails
with exit `1`, says nothing was re-applied and names each refused id
with the server's message, which gives its `not_reapplicable_reason`
(`kind`, `answer`, `option_removed` or `answered_at_head`); drop those ids
or answer them with `cr answer`, then re-apply the rest. Against a server
whose `/api/v1/openapi` does not describe the reapply route, it fails
with exit `1` before posting and says the server does not support
re-apply yet. `cr reapply --untouched` re-applies only items whose
`changed_since.item_paths_changed` and `content_changed` are both
`false`; its `review_reapply` event lists each other re-applicable item
under `skipped` with `reason` `item_paths_changed`, `item_paths_unknown`,
`content_changed`, `content_unknown` or `history_rewritten`. Read those
in `cr review` before re-applying them by id.

`cr lease resolution <LEASE_ID> --commit <REV>` computes the resolved paths
and their patch id from the merge commit and its two parents itself. It
fails with exit `1` and sends nothing when git is older than 2.38, the
commit does not have exactly two parents (pass the merge commit), it
equals the automatic merge (there is nothing to report), or it differs in
more than 10,000 paths or in a path that is not UTF-8 (merge the target
into the branch by hand and push it with `goodflows cr push`). Against a
server whose `/api/v1/openapi` does not describe the resolution route, or
does not serve that document, it fails with exit `1` before sending and
says the server is older than this command: merge without a server record
of the resolution, or upgrade the server.

`cr queue join|leave|status|wait -n <N>` and `cr queue list` print one
`merge_queue` event whose `action` is the verb and whose `data` is the
server's entry, list, or null (`leave`, and `status` when not queued). An
entry has `entry_id`, `change_request`, `head`, `target_branch`, `position`
(from 1 within its target branch), `state` (`waiting` or `ready`) and
`claim_by` (null while waiting). `join` sends the change request's reported
head and target, not this checkout's. `wait` reads status, then long-polls
`events` for the change request and reads status again after each event of
its entry, each quiet poll and each retention gap; it exits `0` only while
that same entry is `ready` before `claim_by`, and the next step is
`goodflows cr lease acquire --queue-entry <entry_id>`, which the server
refuses with `stale_queue_entry` once the turn is gone. No queue command
acquires a lease.

`cr questions -n <N>` prints one `change_request_questions` event with
`number` and `questions`, oldest first. `cr questions add <QUESTION>` and
`cr questions answer <QUESTION_ID> <ANSWER>` print one
`change_request_question` event with `number` and `question`. A question
has `id`, `question`, `recommendation`, `risk` (`ordinary` or `risky`; the
server stores `risky` when `add` has no `--risk`), `state` (`open` or
`answered`), `asked_by`, `inserted_at` and `answer`, which is null while
open and otherwise holds `answer`, `note`, `by_orchestrator`,
`answered_by` and `answered_at`. Posting a question the change request
already has returns that one with exit `0`, answered or not.
`cr merge-approval` prints one `change_request_merge_approval` event with
`number` and `merge_approval`: null, or `approved_by`, `approved_at` and
`note`. `cr merge-approval record` stores it as the project's orchestrator
and prints the same event, also when one was already stored. When the
change request exists and the server lacks these routes, each command
exits `1` and says the GoodFlows server is older than it needs: upgrade
the server.

`events` without `--follow` fails the same way when the server deleted the
events after `--after` (`410` with `latest_cursor`): resync from the
current state, then read with `--after` set to the `latest_cursor` the
message names. With `--follow` it prints a note and goes on from there.
`events -n <N>`, also under `--follow`, fails with exit `1` without
printing a page that holds an event of another change request, or of none:
the server does not support the change request filter. Update the server,
or read without `-n` and keep only change request N's events.

## File formats: `goodflows schema`

goodflows owns the formats of the files it reads: scenario sets
(`qa-scenarios/2`, intent or diff), a verify run's `run.md`
(`verify-run-notes/1`), a change request's claims file (`change-claims/2`)
a verify skill's feature files (`feature-file/1`), a project's review
policy (`review-policy/1`, TOML, checked by the server on `policy set`), and
an archived change's summary (`goodflows-change-summary/1`).
`goodflows schema list` names them, with the file each applies to and its
validator. Before writing one, run `goodflows schema show <format>`
(`--source intent` or `--source diff` for a scenario set) and follow it
over any skill's default format; it prints a template, the field, body and
handling rules, and the validator to run after writing. `--json` prints
the same as one `schema` event with `template`, `fields`, `body`,
`handling` and `validate`. It needs no API key or `goodflows.toml`.
`goodflows skills install` writes a block pointing at it into the
project's `AGENTS.md`, and into `CLAUDE.md` for Claude Code.

## Goodflows changes: `goodflows-change/2`

A change is planned before code in `goodflows/changes/<id>/` (`<id>` is
1-64 characters of a-z, 0-9 and -) and linked with `cr open --change <id>`.
It holds every decision the builder cannot make alone, and nothing else:

- `change.md`: YAML front matter with these required keys, then prose (why,
  context, the approaches considered). `format: goodflows-change/2`; `id`
  (the directory name);
  `size` (`small` or `project`); `door` (`one_way` or `two_way`);
  `capabilities` (the capability names it has deltas for); `depends_on`
  (change ids: this change is written against the specs as they leave
  them, and lands after them); `goals`, `non_goals` and `anti_goals` (lists of
  `{id, text}`); `decisions` (lists of `{id, question, answer, by, why}`
  plus optional `rejected`, a list of strings; `by` is `user` or `agent`);
  `left_to_builder` (strings). Goal and decision ids share one namespace.
  Two keys are optional, `type` and `links`.
  `type` is `feature`, `fix` or `chore`, the kind of work the change is. It
  decides which files the change must have, as the list of types below
  says. A missing `type` means `feature`. Leave the key out of a feature,
  since goodflows releases without `change new --type` refuse it.
  `links` holds the threads that planned the change and
  its tickets, which the server stores with each pushed version. It is a
  mapping with `tickets`, `threads` or both, each a list of 1 to 32
  strings, under the rules a workflow run's `links` follow. A ticket is 1 to
  64 bytes of printable ASCII other than a space or comma, such as
  `GOO-291`, unique ignoring ASCII case; quote one made only of digits,
  such as `"291"`, and do not use one of only digits with a leading zero,
  such as `007`, quoted or not. A thread is an `https` URL with no user
  name, query or fragment, already in normalized form (lowercase host, no
  default port, a path), listed once. `links` with no value is an error; leave the key out instead.
  There is no `status` key: the GoodFlows server holds each change, and
  the server's state is the change's status, such as `backlog`,
  `ready_for_agent`, `in_progress` or `done`, along with the version a
  person approved. `change status` and `change show` print both.
  `change validate` and `change push` refuse a `status` key, and a
  `format` other than `goodflows-change/2`, with `drop status and set
  format: goodflows-change/2`. Archived directories
  keep the format they were archived with.
- `specs/<capability>/spec.md`: a delta with `## ADDED Requirements`,
  `## MODIFIED Requirements`, `## REMOVED Requirements` (each holding
  `### Requirement: <name>` blocks) and `## RENAMED Requirements` (pairs of
  ``- FROM: `### Requirement: <old>` `` and ``- TO: `### Requirement: <new>` ``
  lines). The first line after each requirement heading is
  `Refs: <id>, <id>` naming the goals and decisions it comes from.
  `#### Scenario:` blocks are optional; keep them to boundaries.
- `qa-scenarios.md`: a `qa-scenarios/2` intent set with `change: <id>`.
  Each scenario's `covers` lists `{capability, requirement}` plus either
  `scenario: <spec scenario name>` or `implied: true`.

Validate, with and without `--local`, applies these rules for the `type`:

- A `feature` needs `qa-scenarios.md`, and a requirement must cite every
  `by: user` decision.
- A `fix` needs `qa-scenarios.md` with at least one `must` scenario, and
  may have no spec delta. When it has one, a requirement must cite every
  `by: user` decision, as in a feature.
- A `chore` has no spec delta and no `qa-scenarios.md`, and its `door` is
  `two_way`. Write only its `change.md`; `change verified` adds
  `verification.md`.

Any other `type` is an error, and the change is checked as a `feature`
until you correct it. In a `chore`, and in a `fix` without a spec delta, a
goal or decision that no requirement cites is neither an error nor a
warning, and `capabilities` is `[]`. Every other rule applies to all three
types.

`goodflows change validate [<id>...]` exits `1` when a change has an
error, and `0` when it has only warnings. It checks every active change
when no id is given. Without `--local` it asks the server, whose gates
give the same answer: it first uploads the project's specs snapshot, as
`change specs push` does (below), then runs push's own checks on each
change, sending nothing for a change that fails them, and sends the rest
to the server, at most 4 changes at once, reporting them in id order. It
reads the config's `[reporting]` project, URL and key. Without a config it
exits `2`, and without `[reporting]`, the URL or the key it exits `1`;
both errors name `--local`. A `503` still answered after its retries,
any other `5xx`, or a request that failed in transport reports that
change as not validated, with one error naming `--local`, and keeps the
other results. A `401`, `403` or `404` stops the command with exit `1`
and no `change_validation` event. It never falls back to the offline
checks by itself. `--no-fetch` skips the upload and
validates against the server's current snapshot. `change validate
--local` runs the offline checks against this checkout's
`goodflows/specs/`, sends no request, and needs no config or key. With
`--json` both modes print `change_validation`, where each change's
`errors` and `warnings` are `{path, message}` objects: `path` is the
file relative to the change directory, or null for an error about no
single file of the change. `errors_total` and `warnings_total` count them
all, since the server lists at most 200 of each. The server checks the
change against the project's specs snapshot, and its rules differ from
the offline ones in places, such as `depends_on` and delta targets. The
offline checks report a broken rule of the change's `type` (above), a
wrong or unknown front matter field, an `id`
that is not the directory name, a duplicate id, a requirement without `Refs:` or citing an unknown
id, a `by: user` decision no `Refs:` line cites (where the `type` needs
the citation), an added or modified
requirement no Must scenario covers, a `covers` target that does not
exist, a listed capability without a delta or a delta not listed, a
MODIFIED, REMOVED or RENAMED target missing from
`goodflows/specs/<capability>/spec.md`, an ADDED requirement it already
has, a `depends_on` id that is neither an active change nor archived (a
`YYYY-MM-DD-<id>/` directory or `YYYY-MM-DD-<id>.md` summary under
`goodflows/changes/archive/`), a
`depends_on` cycle among active changes (named as a path, `a → b → a`),
`TBD` or `TODO` anywhere outside `artifacts/`, an artifact path
`change push` refuses, or a citation in the body of `qa-scenarios.md`
(a token starting with `artifacts/` and containing `#sha256=`) that is
not `artifacts/<path>#sha256=<64 lowercase hex>`, names a missing file,
or does not match the file's SHA-256; that error prints the citation
with the current SHA-256. An uncited artifact is fine. Targets are resolved with the deltas of the
change's active dependencies applied first; a missing target that another
active change adds names that change to add to `depends_on`. Warnings, which exit `0`, flag likely
over-specification: more than 8 requirements in a `small` change or 20 in
a `project`, more than 3 scenarios on one requirement, a `by: agent`
decision or a goal no requirement cites (where the `type` needs the
citation), and an empty `left_to_builder`.
The offline checks count only the scenarios the change adds or rewrites:
one that a MODIFIED requirement keeps with the same name and text, apart
from whitespace, does not count. It is compared with the requirement as
the change's active dependencies and its own renames leave it. Without
`--local`, the server may count those too.

`cr open --change <id>` needs the change in `ready_for_agent` or later:
the server refuses an unapproved change with `change_not_approved`, a
`done` one with `change_done` and an unknown id with `change_not_found`,
and the CLI turns each into a next step (see the conflicts table).
`cr reopen` of a change request whose change is no longer approved fails
with `change_not_approved` the same way.

`cr scenarios upload` of an intent set to a change request that links a
change sends `approval: "change"`, which asks the server to credit the
change's approval to the set: when the file is, byte for byte, the
`qa-scenarios.md` of the version the approving move named, the set is
approved with no second step. On a server at API 1.7.0 or later under
`scenarios.approver` `any`, an intent set that only adds scenarios
covering the change's added or modified requirements keeps the change
approval too, and `change_approval.added` lists them; the text output
names each added id on a second line. Under `other_member` or `admin`
the set then needs a person's approval, and the answer is
`content_differs`. A diff set, or an upload to a change
request with no linked change, never sends it. With `approval` sent, the
`scenario_set` event carries `change_approval` as the server answers it
(null when the answer has none). When the server answers `400` or `422`
to an upload that carried `approval`, as a server released before
approval from a change does, the CLI sends the same upload once more
without `approval`; when that one succeeds, `change_approval` is
`{"recorded": false, "reason": "server_unsupported"}`, and when it fails,
its refusal is the command's error. Any other refusal is the command's
error with no second upload. `change_approval` with `recorded` false
means the server stored the set but did not approve it. The upload still
exits `0`, and the text output names the `reason` with a next step:
`content_differs` (the file is not that version's `qa-scenarios.md`
and does not only add scenarios to it, or the policy credits only that
file; a set that only adds scenarios needs `goodflows cr scenarios
approve`, and an edited set needs the change pushed and approved again),
`no_approved_change_version` (approve the change first),
`digest_rejected` (upload a revised set), `approver_forbidden`
(`scenarios.approver` no longer allows the change's approver) or
`server_unsupported` (the server cannot record a change's approval). In each
case the set still needs approval: run `goodflows cr scenarios approve`,
or fix the cause and upload again.

`cr open --change <id>` and every `cr push` read `depends_on` from the
linked change's `change.md` in the commit they report, leave out changes
archived in that commit (as a dated directory or a summary), and set the change request's dependencies with
`PUT .../dependencies` when the list differs from the stored one. The
server keeps the change request `pending` (`dependency_not_merged`) until a
change request linking each dependency merges. Nothing is sent when no
change is linked or `change.md` is not in the commit.

While a change is built, its deltas follow the code. The builder may change
the text of requirements already in the delta where that text comes from
`by: agent` decisions or `left_to_builder`, or says nothing about a
behavior the code needs, without changing a goal or anti-goal; it records
each edit as a `by: agent` decision whose `why` starts with "Found while
building:", and the change stays approved. Before the change is
archived, the builder may also append scenarios to `qa-scenarios.md`,
each with a new id, any priority and a `covers` naming only ADDED or
MODIFIED requirements of the approved version's deltas, citing no
artifact, with every approved scenario, the intro and the front matter
left as approved; the change stays approved. The archive push accepts
such a set under every policy, while a server older than API 1.7.0
refuses it, and the build restores the approved file and holds the
added scenarios for the user. Adding, removing or renaming a
requirement, any other edit to `qa-scenarios.md` (every added or
modified requirement needs a Must scenario there), any addition after
archiving, or changing what a `by: user` decision, a goal or an
anti-goal says goes back to the user, who approves the change again.

`goodflows change verified <id> [--base <rev>]` runs once the code has been
verified against the change. It writes
`goodflows/changes/<id>/verification.md`, a `goodflows-verification/1`
file whose front matter has exactly `format`, `change` (the id), `base`
(the merge base of HEAD and `--base`, default `origin/HEAD`), `deltas`
(capability to the SHA-256 of its delta), `files` (each file that differs
from `base` in the working tree, committed or not, plus untracked files
git does not ignore, outside `goodflows/changes/`, to its SHA-256, or
`null` when deleted), and `open` (findings left unresolved, as strings).
An existing file keeps its `open` list and its body, the verification
summary; a new one starts with `open: []`. `change validate` checks the
file's format when it exists.

`goodflows change archive <id>` archives a change that the server says is
`in_progress` or `in_review`, or `done` with no archived version, that has
no active dependency, and whose `verification.md` has nothing `open` and
delta hashes and changed files that still match the checkout; otherwise
it lists each mismatch. It first uploads the specs snapshot (unless
`--no-fetch`). It also refuses when a delta does not merge into this
checkout's `goodflows/specs/`, or a `depends_on` change is not archived
in this checkout. It does not check whether the local copy is synced.
Archive in the change's branch, before it merges, so the merged code and
`goodflows/specs/` agree.

It then sends `goodflows/changes/<id>/` as it is on disk, every file and
artifact with `verification.md`, as an archive push based on the
server's latest version, read just before sending. The server gates that
push on its own validation; archive sends no separate validation
request. The push is sent again on a `503` as a move is. A refusal exits
`1`, names the reason and changes nothing: `version_conflict` (run
archive again), `archive_not_allowed` with the change's state,
`change_invalid` with each error and its file, or a `qa-scenarios.md`
that does not only add scenarios to the approved version's, as the
server decides; archive makes no such check itself. Only after the server
stores the archived version does archive change the checkout. It applies
RENAMED, REMOVED, MODIFIED and then ADDED requirements to
`goodflows/specs/`, drops the `Refs:` lines, writes the summary
`goodflows/changes/archive/<date>-<id>.md`, and deletes
`goodflows/changes/<id>/` and `.goodflows/changes/<id>.json`. The
summary is a `goodflows-change-summary/1` file (`goodflows schema show
goodflows-change-summary/1`) whose front matter holds `format`, `id`,
`title` (the server's), `project` (the `[reporting]` project), `version`
(the archived version on the server), `archived_at` (that version's
`pushed_at` in UTC, whose date is the file's `<date>`), `capabilities`
(those the deltas touched) and `links` when `change.md` had them. Its
body is one line naming `goodflows change show <id> --version <N>`. The
repository keeps no other copy: read a summarized change's files with
`goodflows change show <id> --version <N> [--file <path>]`. `cr validate`
checks a summary, with kind `change_summary`, and with no paths checks
every `<date>-<id>.md` under `goodflows/changes/archive/`; a summary
there whose name is not `<archived_at date>-<id>.md` is an error.

If archive stops after the server stored the archived version, run it
again. When the directory matches the latest archived version, the rerun
sends nothing and finishes the local step, counting a delta already
merged as merged; an `abandoned` change exits `1`. When it differs and
the change is `in_progress` or `in_review`, the rerun pushes a new
archived version; in any other state it exits `1` naming the files that
differ. Archive takes the change's sync lock and a checkout-wide archive
lock, so a second archive of any change exits `1` until the first ends.
An id that already has an archive entry, a summary or a dated directory,
is refused in both modes, naming the entry, and nothing is sent.
`--json` prints `change_archive` with `id`, `version`, `path` (the
summary, or the directory with `--local`) and the merged `specs`.

`change archive <id> --local` skips the server's state and runs the
offline checks of `change validate --local` instead of the server's. It
sends no request, needs no API key or `goodflows.toml`, as `change
validate --local` and `change verified` do, writes no summary and moves
the whole change to `goodflows/changes/archive/<UTC date>-<id>/`, with
`version` null. On any problem it changes nothing.

So an archived change has one of two shapes under
`goodflows/changes/archive/`: a `<date>-<id>.md` summary from `change
archive`, or a full `<date>-<id>/` directory from `change archive
--local` and from archives made before summaries. Every reader counts
both as the id `<id>`, once: the offline `depends_on` check, change
request dependencies, the specs snapshot's archived ids, `change status`,
and the refusals of `change pull` and `change new`.

### Stored changes

The GoodFlows server holds the authoritative copy of each change; the
files in `goodflows/changes/<id>/` are a working copy. These commands use
the config's `[reporting]` project, URL and key, as `cr` does:

- `change new <id> --title <text> [--type feature|fix|chore]` creates the
  change on the server in `backlog` and writes a template `change.md` and,
  except for a `chore`, `qa-scenarios.md`, or, when the directory already
  exists, leaves its files as they are. The template names the type of a
  `fix` or a `chore`. Without `--type` the command sends no type, and the
  change is a `feature`. Any other type exits `2` and sends nothing. When
  a server older than change types refuses `--type`, the command exits `1`
  and writes nothing; upgrade the server, or leave `--type` out.
  `change_exists` exits `1` and writes nothing. An id archived in this
  checkout is refused before any request.
- `change push <id>` sends the files as a new version with the version
  they came from. When someone else pushed a newer version, push merges
  it into the local files three ways and exits `1` with `status` `merged`
  or `conflicted`, pushing nothing; review the merge, resolve any
  `<<<<<<< `, `=======` and `>>>>>>> ` lines, and push again. Push refuses
  files that still hold those lines, and a change the server has not
  created (run `change new`).
- `change pull <id> [--version N] [--force]` writes a version into the
  directory, merging local edits into a newer version; `--force` takes the
  server's copy as it is. It refuses an id archived in this checkout,
  even with `--force` or `--version`, before any request.
- `change status [<id>]` prints each local change's sync state (`synced`,
  `ahead`, `behind`, `diverged`, `untracked`, `unknown` or
  `not_on_server`) with the server's state, title, assignee, validity
  and approved version. An id with no directory and an archive entry
  reports `archived`, with `local_version` null. It exits `0` whatever
  the states are.
- `change list` lists every stored change with its state, type, assignee,
  priority and tags. `--state <a,b>`, `--assignee <email>|none`, `--tag
  <a,b>` (every tag must match) and `--priority <a,b>` filter it, and
  `--sort updated|rank|priority` orders it (default `updated`).
- `change show <id>`, `change versions <id>` and `change delete <id>
  --yes` read and delete stored changes. `change delete` exits `1` and
  sends nothing when `goodflows/changes/archive/` holds a summary for the
  id, since the summary would point at nothing.

`change show` prints the type of the version it shows. With `--json`, the
`change_new` and `change_show` events carry the type as `change_type`,
since `type` is the event's own name, and each `change_list` row carries
it as `type`. The event of `change show --file` has no type. A server
older than change types reports none: the text output says `not
reported`, and `change_type` is null.

Push, pull and new keep `.goodflows/changes/<id>.json`, the version the
copy came from and each file's SHA-256; do not edit it. A second command
syncing the same change exits `1` until the first one ends. A merged or
conflicted push and a conflicted pull print their result event, not an
`error` event, and exit `1`; read `status` and `conflicted`.

### The board

A stored change is in one of seven states: `backlog`, `ready_for_human`,
`ready_for_agent`, `in_progress`, `in_review`, `done` and `abandoned`. A
person or agent makes these moves with `goodflows change move <id>
<state> [--note <text>]`:

| From | To |
|---|---|
| `backlog` | `ready_for_human` (once it has a version), `ready_for_agent`, `abandoned` |
| `ready_for_human` | `backlog`, `ready_for_agent`, `abandoned` |
| `ready_for_agent` | `backlog`, `ready_for_human`, `in_progress` (the start move), `abandoned` |
| `in_progress`, `in_review` | `abandoned` |
| `abandoned` | `backlog` |

`change move` takes only `backlog`, `ready_for_human`, `ready_for_agent`,
`in_progress` and `abandoned`; any other state exits `2`. Moving to the
state the change is already in records nothing. The note is at most
4,000 characters and holds no NUL, else the command exits `2` and sends
nothing. The change requests that link a change drive it into
`in_review` and `done`, and from `in_review` back to `in_progress`: the
server sets `in_progress` while a draft or open change request needs an
agent, `in_review` while one is open and waits on a person, `done` when
one merges, and `ready_for_agent` again, keeping the approval, when they
are all closed. A person's move to one of those states is refused with
`state_derived`. `done` is final.

Moving a change to `ready_for_agent` is the approval. The server records
it only when the project's `scenarios.approver` policy (`any`,
`other_member` or `admin`) allows the key's member, and under
`other_member` the member who pushed the version may not approve it.
The move names the version the local copy is synced to, so an agent
never approves a version it has not read. It exits `1`, naming the sync
state and sending no move, when the copy is `ahead`, `behind`,
`diverged` or has no sync record; run `change pull` or `change push`
first, or name the version with `--version <N>`. A `version_conflict`
answer means a newer version exists. The server validates the latest
version before the move from `backlog` to `ready_for_human` and before
every approving move, and refuses one with errors as `change_invalid`.
A push to a change in `ready_for_agent` sends it back to
`ready_for_human` and clears the approval, so approve it again after
the push.

After the start move only an abandon or its change requests move it:
the server refuses an ordinary push to a change in `in_progress`,
`in_review`, `done` or `abandoned` (`change_locked`) and stores the
build's final version when the change is archived. The server refuses to
abandon a change while a draft or open change request links it
(`change_request_active`). The conflicts table above lists every refusal
with its next step. With `--json` the move prints `change_move` with the
change's `state`, `title` and `approved_version`.

The moves to `ready_for_human` and `ready_for_agent`, `change validate`
and `change archive` (each without `--local`) first upload the project's
specs snapshot, unless one read of the server's snapshot shows it
already has the default branch's tip. A failed upload stops the command
before it validates or moves, and its error names `--no-fetch`, which
skips the upload and uses the server's current snapshot.

- `goodflows change specs push` uploads that snapshot itself. It reads
  the project's `default_branch` from the server, fetches it from
  `origin` (unless `--no-fetch`), and uploads every
  `goodflows/specs/<capability>/spec.md` at the tip of
  `refs/remotes/origin/<default_branch>`, never the local branch or the
  current branch, with the ids of the changes archived there. It exits
  `1` and sends nothing without an `origin` remote, when the fetch fails,
  or when a spec file is not UTF-8 or holds a NUL. `--json` prints
  `change_specs_push` with `commit`, `files` and `unchanged`.
- `goodflows change set <id>` edits work fields in one request, with one
  or more of `--title <text>`, `--assignee <email>|none`, `--priority
  none|low|medium|high|urgent`, `--tags a,b` (the full list; `--tags ""`
  clears it) and `--before <id>` or `--after <id>` (its place in the
  board order). It needs no move and leaves the approval as it is. An
  unknown assignee, tag or neighbor exits `1` naming it. `--json` prints
  `change_set`.
- `goodflows change tags list`, `change tags create <name> [--color
  <c>]`, `change tags edit <name> [--name <new>] [--color <c>]` and
  `change tags delete <name> --yes` manage the project's tags, which
  only label changes; create a tag before `change set --tags` uses it.
  `--json` prints `change_tags`, `change_tag` and `change_tag_delete`.
- `goodflows change moves <id>` lists every recorded move, newest first,
  with its from and to states, cause, version, note, who made it and
  when; a move a change request made names that change request. `--json`
  prints `change_moves`.

A move, and each change's validation, is sent again on a `503` with
`retry-after`; field edits, tag commands and the snapshot upload are
never retried.

## Read a failure

A failed job is not a skipped one. A job is skipped when a dependency did not
pass, when its condition was false, or when fail-fast stopped new jobs after a
failure.

The text report ends a run: one row per job, the counts, then a `Failures`
section when a job failed or timed out. Each entry names the job, its failed
step when it has steps, its command, its error, and its output:

- Short output shows whole, in a `stdout:` block and a `stderr:` block.
- Longer output is one `stdout and stderr:` block in the order goodflows read
  the streams: the first 4 KiB, a `… N bytes omitted …` line, then the last
  4 KiB. Errors printed first, such as compiler errors, are in the start.
- With `--log-dir DIR`, `stdout log:` and `stderr log:` give the paths of the
  full output.

A failed root run ends with `Rerun failed:` and the command that reruns the
failed jobs, or `Rerun workflow:` when a job name contains a comma, which
`--jobs` cannot select. Copy either line as printed: a bare
`goodflows --jobs <names>` selects the default workflow and the default config.

Without `--output`, a run uses `--output=failures` when stdout is not a
terminal or a coding agent runs it: one status line per job, no job output,
then the report. `--output=stream` also prints every output chunk after
`[job stdout]` or `[job stderr]` (`[job/step stdout]` for a step).

## Required jobs: read `requirements.unmet`

A workflow's `require_passed` (or the caller's `--require-passed`) names jobs
that must pass. A required job that was skipped, or that ran no command, fails
the run with exit `1` even when no job failed, so the `Failures` section can
be empty. Read the root `summary`'s `requirements` instead:

- `unmet` lists each required instance that did not pass: `job`, `status`,
  `reason`, and `partition` (`index`, `count`) for one partition of a
  partitioned job.
- `reason` says what to fix. `failed`, `timed_out`: fix the job, as in
  `Failures`. `skipped_condition`: its condition was false; the check never
  ran. `skipped_dependency`: a job it depends on did not pass; fix that one
  first. `skipped_fail_fast`: another failure stopped it; fix that failure.
  `cancelled`: the run was interrupted. `no_command_executed`: every step was
  skipped by its condition, so nothing was checked. `call_no_evidence`: the
  called workflow passed but none of its jobs ran a command; look at the
  called workflow's own `summary`.
- `met: true` with `outcome: failed` means a job nobody requires failed;
  `met: false` with `failed: 0` means a required job was skipped or ran
  nothing.
- `complete: false` means the run was partial (`--jobs`, `run --failed`, or a
  diagnostic run), and `out_of_scope` names the required jobs it did not run.
  A partial pass is never a full pass, and no number of partial passes adds
  up to one: rerun the whole workflow before you report it green.
- `execution.scope` is `full`, `selected`, `retry` or `diagnostic`. Do not
  pass `--no-require-passed`, `--base-only` or `--reject-overrides` to make a
  run pass, and do not edit `require_passed` to drop a check that fails.
- A called workflow's unmet requirement fails its call job; its own
  `summary` has its `requirements`.

`success` is true when `outcome` is `passed`. The root's `exit_code` is the
process exit and `delivery` says whether reporting succeeded (`disabled`,
`acknowledged`, `pending`, `rejected` or `error`). A passing run is not
permission to merge: the change request's verdict decides that.

`goodflows list --json` shows a workflow's required jobs as `require_passed`
on the `jobs` event, and `goodflows validate --json` shows `requirements`
(`enforced`, `sources`, `required`, `scope`) on `config_valid`, both with the
command's `--require-passed` names added.

## Show the last run again: `goodflows last`

`goodflows last` prints the last local run's report again, `Failures` section
included, without running anything, and exits with that run's exit code. A run
that called workflows shows each called workflow's report before the root's.
`goodflows last --json` prints the run's `summary` events. The record is kept
beside the config file, one per config file, and every local run replaces it.

## Rerun what did not pass: `goodflows run --failed`

`goodflows run --failed` reruns the failed and timed-out jobs of the last local
run, the jobs skipped because a dependency did not pass, and the jobs they
depend on, in the last run's workflow and `--env`. Do not add the workflow
name or `--env`: one that differs exits `2` with `no_last_run`. `--failed`
rejects `--jobs` and `--sprite`. Other run flags, such as `--log-dir` or
`--no-fail-fast`, are not kept, so pass them again when they matter. It exits
`2` with `no_failed_jobs` when the last run has nothing to rerun.
It also reruns the jobs listed in `requirements.unmet`, and keeps the last
run's required jobs, `--require-reporting`, diagnostics and `--base-only` or
`--reject-overrides`. Its `execution.scope` is `retry` and its
`requirements.complete` is false even when it reruns every job: report the
workflow green only after a full run passes.

A `--sprite` run writes no record, so `last` and `--failed` see the local run
before it. Read that run's own report, and rerun it with its `Rerun failed:`
line, which keeps the workflow, `--config`, `--env` and `--sprite`.

## Detached runs

A coding agent's shell often stops a command after about 2 minutes, and a
stopped run leaves no result. Run a workflow that may take longer detached:

1. `goodflows run --detach`, or `goodflows run NAME --detach`, with the run's
   other flags. It returns at once and prints the run id. With `--json` it
   prints one `run_detached` event with `run_id`, `pid` and `run_dir`.
   `--detach` is a flag of `run`: a bare `goodflows --detach` exits `2`. It
   rejects `--sprite`. A usage or config error still exits `2` before anything
   starts.
2. `goodflows wait RUN_ID --timeout 90`, with the id written out, since the
   next command may run in a new shell. While it exits `75`, run the same
   `wait` again; stopping `wait` does not stop the run. Once the run finished,
   `wait` prints its report, or its `summary` events with `--json`, and exits
   with the run's exit code. A run that died, for example from SIGKILL, makes
   `wait` exit `1` with `stopped without a result` and the path of its
   `stderr.log`.
3. `goodflows status RUN_ID` shows the run's state and which jobs are running,
   passed, failed, timed out, skipped or cancelled.
4. `goodflows cancel RUN_ID` stops a run that is still going, cancelling its
   running and waiting jobs, and exits `0` once it stopped. A run that already
   stopped is reported as it is.

`status`, `wait` and `cancel` find the run beside the config, so pass the run's
`--config`; without it they exit `2` with `unknown_run`. Starting a detached
run keeps the newest 10 finished runs of that config and removes older ones.

## JSON

`--json` prints JSON Lines on stdout; every event has `schema_version` 1,
except the stored change events (`change_push`, `change_list`,
`change_show`, `change_pull`, `change_versions`, `change_delete`,
`change_status`, `change_new`, `change_archive`, `change_move`,
`change_set`, `change_tags`, `change_tag`, `change_tag_delete`,
`change_moves`, `change_specs_push` and `change_validation`), which have
2. An
`error` event always has 1.
`--json=summary` on a run prints only `run_started`, any `error`,
`sprite_unresolved` when a Sprite run cannot report, the cache events, and
the `summary`, which is last. A run that called workflows prints each called workflow's `summary`,
with `parent_run_id` and `caller_job`, before the root's.

The `summary` event:

- `success`: true only when `outcome` is `passed`. `outcome` is `passed`,
  `failed` or `cancelled`.
- `execution`: `scope`, `root_run_id`, `config_mode` and `config_layers`.
  `requirements`, when the workflow requires jobs or the run is a
  diagnostic: see [Required jobs](#required-jobs-read-requirementsunmet).
- The root's `delivery` and `exit_code`.
- `passed`, `failed`, `timed_out`, `skipped`, `cancelled`: job counts.
- `results`: each job instance with `name`, `status`, `command`, `exit_code`
  and `error`, `executed` (a command other than a condition ran),
  `partition` for a partitioned job, and `steps` for a job with steps.
- A failed or timed-out result has `output_head` and `output_tail`, the first
  and last 4 KiB of its stdout and stderr together in the order goodflows read
  them; `output_truncated` is true when output between them was left out, and
  `output_omitted_bytes` says how much. `stdout_tail` and `stderr_tail` are the
  last 4 KiB of each stream, with `stdout_truncated` and `stderr_truncated`.
- With `--log-dir`, each job that ran has `stdout_log` and `stderr_log`.
- A job with caches has `caches`: each cache's `name`, `result`, `tier`, and
  `saved` (the stores written) or `skipped` (the reason).
- A failed root run has `rerun_command`, the command of its `Rerun failed:` or
  `Rerun workflow:` line. A called workflow's summary has none.

Cache events never change a job's status or the exit code:

- `cache_restored`: `job`, `partition`, `cache`, `result` (`exact`,
  `fallback`, `present` or `miss`), `tier` (`local`, `remote`, `workdir` or
  null), `bytes` and `duration_ms`. A `present` or `miss` result means the job
  rebuilt or reused what was already in the tree. An exact key of either
  archive format (gzip or Zstandard) is `exact`.
- `cache_saved` with `tiers`, or `cache_save_skipped` with `reason` (`hit`,
  `exists`, `not_passed`, `read_only`, `no_scope`, `too_large`, `quota` or
  `error`).
- `cache_warning` with `message`: a restore or save failed and the job ran as
  on a miss. `cache_remote_unavailable` with `reason`: the run uses only the
  local store.

Saves write Zstandard archives; `GOODFLOWS_CACHE_COMPRESSION=gzip` writes
gzip instead, for a server older than Zstandard support, and any value
other than empty, `gzip` or `zstd` prints one `cache_warning` and writes
gzip. Restores read both formats. A server that refuses Zstandard prints
one `cache_warning` naming the override and skips remote Zstandard saves
for the run.

The `run_status` event from `status`, `cancel`, and a `wait` that timed out
has `state` (`running`, `finished` or `lost`), `exit_code` once finished,
`jobs` (the job count), `elapsed_ms`, and a list of job names for each of
`running`, `passed`, `failed`, `timed_out`, `skipped` and `cancelled`. From
`cancel` it adds `was_running`, true when `cancel` stopped the run.

## MCP

`goodflows mcp` serves the same commands as MCP tools: `run` (with `detach`),
`wait`, `status`, `cancel`, `last`, `list` and `validate`. For a run that may
take more than a minute or two, call `run` with `detach` and then `wait` with
a short `timeout` until it returns the run's result.
