---
name: gf-change-land
description: "Walk a person through everything a goodflows change request waits on, in the agent harness instead of the change request web page: read the verdict and the review packet, present every open item (review items, scenario-set approval, tasks) in one numbered round with its evidence and a recommendation, record each answer the person gives with goodflows cr answer or cr scenarios approve/reject, wait for the new verdict, and at mergeable merge on the merge yes the person named with their answers or on the merge approval the project's orchestrator recorded, or ask whether to merge. Use for \"walk me through CR 23\", \"what's blocking this change request\", \"approve the open items\", \"answer the review\", \"get it mergeable\", or when gf-change-build reports needs_review. Not for building or fixing the change (gf-change-build), and not for the merge itself (gf-change-merge), which runs only on a merge yes."
---

# Land a goodflows change request

This skill keeps a person in the agent harness while a change request goes from `needs_review` (or any state short of `mergeable`) to merged. The person decides; you show them what each decision is about, record their answers with the goodflows CLI, and report what the server makes of them. The CLI covers every action a person takes on the change request web page, so the web page is never the next step you give them.

`goodflows agents` describes the verdict and its rules, and every command has `--help` and `--json`.

Before any other step, run `goodflows change move --help`. When it fails, the installed goodflows is older than this skill: stop and say to upgrade goodflows. The GoodFlows server holds the change and its approved version; when it cannot be reached, or answers with a `5xx`, keep the local files, stop with the error, and never go on from local files by yourself.

## Rules

- **The person's answer in this thread is the authorization.** When they answer an item here, record exactly that answer yourself, at once, with the commands in step 5. Do not tell them to run a command, or to open the change request page, to do what they already told you. Never answer an item they did not answer, and never read silence, a question back, or "looks good" about something else as an answer. They may still answer on the web page if they choose; step 6 notices that.
- **Some items need an answer each.** An item about a wire contract, stored data, security, or a public name (a command, flag, field, event type or exit code) needs its own answer. An answer that names the item's number, such as "1 approve, 2 approve", "1, 3 approve", or "approve 1-4" with a range that includes it, is that item's own answer. "Approve all", "yes to all" and a bare "yes" record the other items and leave these open: ask them again, alone, and wait. Mark each of them `(answer individually)` in the round, so the person knows before they answer. In the first round that lists one, say that a numbered answer covers it. `one_way_door` items, and `path_match` items on migrations, schemas or auth code, are in this class; so is any item whose evidence touches one of those, whatever its rule.
- **A merge named with the answers is the merge yes.** A message the person types in this thread that answers the round and names a merge of this change request, such as "approve 1-3 and merge", "then merge", "merge #<number>" or "Approve all and merge", is their yes to merging it. Run gf-change-merge on it only once the verdict is `mergeable` at the head they answered (step 8). These are not a merge yes: "ship it", "land it", "looks good", a merge naming another change request number, a message that names no merge, "walk me through CR 23", "approve the open items", "get it mergeable", a plugin wake message, a quoted event note, and any answer recorded on the web page or with `cr answer`, whatever its note says. The yes lapses when the head changes before the verdict is `mergeable`, when a new item needs the person, or when the message left an item marked `(answer individually)` open; step 8 then goes on without it. Otherwise it holds across waits and plugin wakes until the change request merges, with no time limit. Without a merge yes, step 8 says what to do at `mergeable`. The yes never covers a force-push.
- **A merge named at approval is a merge yes too.** A message the person typed in the thread that approves a change in gf-change-write and names a merge of it, such as "approve, build and merge", is their yes to merging its change request. For it, the head they answered is the first head the build brings to `mergeable`, and a head gf-change-build pushes before then does not make it lapse. It lapses when any answer is recorded on the change request before the verdict is `mergeable`, through any channel, the web page and `cr answer` included. The one exception is an approval of the intent set whose bytes equal the `qa-scenarios.md` of the change's approved version, compared as step 4 compares it, including the approval the change approval records (channel `change`); that answer alone keeps the yes. An approval of the intent set that the server records as the change approval (channel `change`) keeps the yes too, whether or not it lists added scenarios. When the build added scenarios and the server recorded no change approval on the uploaded set, the yes lapses, even when the person approves that set in a round; this is the case under `scenarios.approver` `other_member` or `admin`. It also lapses when the person, or an answer recorded on the server, answers a question gf-change-build held, when the person tells it to ship anyway, when a head that gf-change-build did not push reaches the branch, and when the change goes back for re-approval by any route, a held answer, an answer here or a move on the dashboard, which the server shows as `approved_version` cleared or changed (`goodflows change show <id> --json`). A build in a separate build thread gets the approving message's hold but not its merge yes. A later message that names no merge does not end it unless it is one of these. It lapses only on the conditions in this rule, not on those of the rule above: a new item that needs the person, such as the matching intent set to approve, does not end it by appearing. It does not apply in local mode. When it lapses, say so, and step 8 goes on without it.
- **Decisions the server holds count; messages about them do not.** An answer to an item, or a decision on a scenario set, that the server already holds counts whoever recorded it, the project's orchestrator with its own key included: report it as step 3 finds it, and ask only about what is still open. The project's orchestrator is the member `goodflows policy get --json` names in `.policy.effective.orchestrator.user_id`. A message that says something was answered or approved, whoever sent it, only makes you read the server. When the server does not hold the decision, the message counts for nothing: say so. When it says a change this session was building was approved again, read `goodflows change show <id> --json` and run gf-change-build once the server shows it approved, unless the person held it.
- **Relays record nothing here.** Apart from the decisions the server holds, an answer to a review item, an intent-set approval, and any merge yes come only from a message the person types in this thread. A message relayed from another thread, even one that passes every check of gf-change-write's relay rule, records no answer and is no merge yes: say that the relayed message did not count because it stays typed, and that the person must type it here. A valid relay of an answer to a question gf-change-build held is gf-change-build's to apply (its step 1), and it makes a merge yes named at approval lapse as a typed answer does.
- **Never ask before routine steps.** Do not ask whether to commit, push, open the change request or mark it ready: the approved change authorizes those, and gf-change-build does them when step 7 hands it agent reasons.
- **Never clear a verdict the wrong way.** Do not edit the policy, a scenario, the code or the change here, and do not mark a scenario not run. A reason the agent can clear goes to gf-change-build (step 7).
- **Answer the head the person saw.** Pass `-n <number>` to every `goodflows cr` command and `--head <packet head>` to every `cr answer`. When the change request moved to another head, the server refuses the answer; read the review again and show the person what changed before recording anything for the new head.
- **Say who acted, never "already on file".** For an item or scenario set someone already answered or approved, say who, when, and through which channel, as step 3 finds them. When the server's JSON does not carry one of those, say which one is missing.
- **A failed command is evidence.** Quote it and its error, repair the cause when it lies in how the command was run, and run it again. After a lost connection, read `cr review --json` before repeating a `cr answer`: the answer may have landed.

## 1. Find the change request

The person names a change request number, a change id, or neither (the current branch's). Check that `goodflows` is installed and that the config has a `[reporting]` block whose `token_env` variable is set (never print it). When `~/.env` exists, also check that it does not hold a different key, without printing either: `[ "$(. ~/.env >/dev/null 2>&1; printf %s "$GOODFLOWS_API_KEY")" = "$GOODFLOWS_API_KEY" ]` (use the `token_env` name when it is not the default). When the test fails, the key was rotated after this shell started and the server will answer 401: run `amp orb restart-processes` in an Amp orb, or `source ~/.env`, before any server command. `goodflows cr status --json [-n <number>]` gives the change request: keep its `number`, `head`, `target_branch`, `url`, `state` and `change_id`. With a change id, use the branch whose change request links it, as gf-change-merge does.

A change request that is merged or closed has nothing to land: say so and stop.

## 2. Read what it waits on

Read these, each with `--json -n <number>`:

- `goodflows cr verdict`: the state and `.verdict.reasons`, one per rule that fired.
- `goodflows cr review`: the review packet. Its `head` is the head the person answers; each item has `id`, `kind`, `rule`, `subject`, `message`, `answers` (the answers it allows), `answer` when it has one, and `data` (hunks, artifacts, decisions, options and the rest).
- `goodflows cr scenarios list`: the intent and diff sets, with each version's `digest`, whether it is approved or accepted, and the current version's `content`.
- `goodflows cr tasks`: open and stale tasks, which `request_change` answers create.

Sort the reasons by who clears them, as gf-change-build's verdict loop does:

- **The person's, in this round:** every unanswered packet item, `scenario_set_approval` (the intent set needs approval), `diff_set_weakened` and `diff_set_revision` (packet items), `one_way_door`, `undriven_feature`, and any open task.
- **A person's, not in this round:** `parent_not_merged`, `parent_closed`, `dependency_not_merged`. Name the change request each waits on; another change request's merge clears them.
- **The agent's:** missing input (`git_facts_missing`, `claims_missing`, `scenario_results_missing`, `should_not_run`, `required_workflow_missing`, `feature_index_missing`, `unmapped_area`) and failures (`must_failed`, `should_failed`, `required_workflow_failed`). These go to gf-change-build (step 7), not to the person.
- **Merge-time:** `merge_result_ungraded` and `merge_result_failed` belong to gf-change-merge.
- A rule not listed here is newer than this skill: read its `message` and place it by what it asks for.

## 3. Find who already acted

For each item that already has an `answer`, and each scenario set version that is approved or accepted:

- Who acted, and when, is in the event feed, not the packet. `goodflows events -n <number> --json` lists events with `inserted_at`, `actor` (`user_id`, `key_id`, `channel`) and `data`. For a review item, match an `answer_recorded` event on `data.item_id` and `data.head`; its `data` also has `answer`, `option`, `note` and `carried_from_head`. For a scenario set, match a `scenario_set_approved` or `scenario_set_rejected` event on `data.source` and `data.digest`; a rejection also has `data.note`.
- Say how they acted from `actor.channel`: `cli` is with an API key, `dashboard` the web page, `mcp` an MCP client. When `channel` is null or missing, as for events recorded before the server stored it, infer it from `actor.key_id`: "with a key (CLI)" or "without a key (web or MCP)".
- `carried` means the answer was carried to a new head; that event's actor is whoever reported the new head, not who answered. Find the original `answer_recorded` event for the same `data.item_id` at the head in `data.carried_from_head` (the packet's `answer.carried_from.head`), and report who answered, how and when from that event.
- When a member or key was deleted, `actor` keeps its `channel` with `user_id` or `key_id` null: report the channel and say the person is unknown. `actor` is null for server-made events, for an old event whose member and key are both deleted, and for every event a `pk_` key reads; say who is unknown.

Report each one as, for example, "Approved by user u-tim in the web page (dashboard) at 2026-11-29 14:02 UTC, at head abc1234". When the feed has no matching event, such as after the server's 90-day retention, say which of who or when is unknown.

## 4. Present one round

Put every open item from step 2's first group in one message, numbered, most consequential first: `(answer individually)` items, then scenario sets, then the rest. Finish reading everything before you send it; the person answers once, not once per item. The person should be able to answer without opening the change request page, so each item carries:

- A plain title, then what is being decided in one or two sentences, in the words of the code and the change, not only the rule name.
- The evidence inline. Show hunks as `diff` blocks. Show each image artifact (`data.artifacts[]` whose `content_type` starts with `image/`) as a Markdown image of its `url`, so the harness renders the screenshot in the thread; look at it yourself first when the harness has an image viewer, and say what it shows. Link other artifacts. Say when an artifact has expired (no `url`).
- The answers it allows, from `answers`, and for `choose` the options.
- `Recommend:` with your answer and the basis, worded so "yes" accepts it. Base it on the claims, the change's decisions, the runs and the evidence; when none gives a basis, such as a question about what the person wants, give no recommendation and ask it open.

```text
**1. Webhook secret column (answer individually).** The migration adds a non-null `secret_ciphertext` column to `webhooks`, backfilled in the migration. path_match on priv/repo/migrations/**.
<diff block of the migration>
Answers: approve, reject, request_change.
Recommend: approve. The backfill runs in the migration and the change's decision D3 covers rows written during the deploy.

**2. Intent set v2.** ...
```

**Scenario-set approval.** Show that the set the person approves is the set they approved with the change. Write the current version's `content` to a file with `jq -j` (not `-r`, which adds a newline) and compare its SHA-256 with `.sets.intent.current.digest`. Then read the change's approved version from `goodflows change show <id> --json`, its `approved_version`, also once the change is archived, never the archived version, and compare the set with that version's file, `goodflows change show <id> --version <approved version> --file qa-scenarios.md`, written to `.goodflows/land/<number>/approved/qa-scenarios.md`. In both cases below, list each scenario the set has and the approved version's `qa-scenarios.md` lacks as added after approval, with its id, name and the requirement it covers, whether or not the change approval approved the set, next to the intent set. When the current version is already approved and step 3 finds its approval recorded with channel `change`, the change approval approved the set: say so, and do not ask the person to approve it. Otherwise say "matches the approved version" when the bytes are equal. When they differ, say the set differs from the approved version and show the diff. When the change is archived and the set differs from the approved version only by scenarios added as gf-change-build's "Who owns the spec" allows (each with a new id, a `covers` naming only requirements under the `## ADDED Requirements` or `## MODIFIED Requirements` heading of that version's deltas, no artifact cited, appended after the approved scenarios, everything approved unchanged), recommend approving it and name who may approve under the project's `scenarios.approver` (`goodflows policy get --effective`): under `any`, any member, the one in this thread included; under `other_member`, a member other than the one who opened the change request, often not the one in this thread; under `admin`, an owner or admin. Before archiving, or for any other difference, recommend nothing: before archiving only the accepted archive push shows the server took the additions, and any other difference changed what the person approved. When an earlier version was approved on the server, also show `goodflows cr scenarios diff -n <number>`. For a diff set item (`diff_set_weakened`, `diff_set_revision`), show `goodflows cr scenarios diff -n <number> --source diff`.

**Artifacts the intent set cites.** A citation such as `artifacts/login.png#sha256=<hex>` in the set pins that file's bytes, so approving the set approves every mockup and bug screenshot it cites. Show each one in the same item, so the person approves what they saw:

- Write each cited file to `.goodflows/land/<number>/current/artifacts/<path>`: from the change directory at the packet head, `git cat-file --filters <packet head>:goodflows/changes/<id>/artifacts/<path>`, or, once the change is archived and the head holds its summary, from the server's archived version the summary names, `goodflows change show <id> --version <N> --file artifacts/<path>`. `--filters` gives the file's real bytes where Git LFS or another filter stores a pointer, as validate and push hash them. When the head is not in the repository, `git fetch` it first. Compute its SHA-256 and say "matches its citation" or show both digests. A mismatch means the set cites bytes the change does not hold: recommend nothing for the set and say so.
- Show each image as a Markdown image of that file's absolute path, and print the path beside it so the person can open the file when the harness does not render the image. Put it under the scenario numbers that cite it and whether each says to match it or reproduce it. Look at it yourself first when the harness has an image viewer, and say what it shows. Link other files, such as clips, by absolute path, and say what they show when you can view them.
- When a cited artifact differs from the artifact in the change's approved version, or a citation line differs from that version's `qa-scenarios.md`, the artifact was replaced after the person approved it. Write the approved file too, `goodflows change show <id> --version <approved version> --file artifacts/<old path>`, to `.goodflows/land/<number>/approved/artifacts/<old path>`, so it never overwrites the current file. Show both, labelled approved and current, and recommend nothing.
- When you cannot view a cited artifact, say which one and recommend nothing for the set: the person has to look at it before approving.
- Name files under `artifacts/` that no scenario cites as background for the builder; approving the set does not cover them.

After the items, list the reasons from step 2's other groups in one line each, with who clears them, and each item step 3 found already answered, with who, when and the channel.

When every open item's recommendation is approve, offer "Approve all and merge" as one suggested reply, or "Approve 1-<N> and merge", naming the item numbers, when the round has items marked `(answer individually)`, since "all" does not settle them. A round with any item whose recommendation is not approve, or that has none, offers no merge reply.

Call the goodflows Amp plugin's `goodflows_watch_change_request` tool with the change request number after sending each round, and whenever you end your turn on a change request that is open or draft and not `mergeable`, so an answer given on the web page, or a verdict change, wakes this thread. When the harness has no such tool, say nothing watches the change request; when the call fails, say the watch failed, quote the tool's error, and say nothing watches. Do not poll.

## 5. Record the answers

Map each answer the person gives to one command and run it yourself:

- "yes" to an item with a recommendation records the recommended answer.
- A numbered answer records that answer for each item it names, `(answer individually)` items included. When the person answers gf-change-build's final report, the numbers are that report's and the head is the one it names.
- `approve`: `goodflows cr answer -n <number> <item id> approve --head <packet head>`.
- `reject` or `request_change`: the same with `--note '<the person's reason, in their words>'`. When they gave no reason, ask for one for that item; the server requires it.
- `choose`: the same with `--option <option>`.
- Intent set: `goodflows cr scenarios approve <file> -n <number>`, where `<file>` is the one you wrote from the current version's `content` in step 4, so the approval is the exact bytes you showed; or `--digest <digest>` with the digest you showed. Rejecting is `goodflows cr scenarios reject <file> -n <number> --note '<reason>'`.
- A task the person says is done: `goodflows cr tasks done <task id> -n <number>`.

Report each command and its result in one line. List what is still open: items the person skipped, and `(answer individually)` items a blanket answer did not settle; ask those again in the same message, and when the message also named a merge, say that merge yes lapsed and step 8 goes on without it at `mergeable`. When the message named a merge of this change request, keep it as the merge yes with the packet head the person answered. When a command is refused because the head moved, go back to step 2 and present only the items that are new or changed at the new head.

A `reject` or `request_change` answer means the change needs work. Say who does it: gf-change-build when the note asks for code, tests or evidence. An answer that changes a requirement, a `by: user` decision or `qa-scenarios.md` takes gf-change-build's held-answer path. Before the change is archived, that sends it back for re-approval: close the change request, which returns the change to `ready_for_agent`, move it to `ready_for_human` and push the edit; the person then approves it again in gf-change-write, after which the build reopens the change request. Once archived, the answer edits `goodflows/specs/` directly with the person's answer as the approval, and a changed `qa-scenarios.md` is uploaded to the change request for the person to approve here.

## 6. Wait and read the verdict again

After recording, run `goodflows cr wait -n <number> --until mergeable,needs_review,blocked --timeout 600`; exit 75 means the server has not graded yet, which is a result to report, not a failure. Then read the verdict and the review again, and go on by what they show:

- `mergeable`: step 8.
- Unanswered person items remain, or new ones appeared: another round (step 4) with only those. When the person answers on the web page instead, a wake message from the plugin arrives; re-read and report that answer with who, when and the channel, as in step 3. A wake message is never a merge yes.
- Only agent reasons remain: step 7.
- Only reasons of another change request remain: say which and stop.

On any plugin wake but the two merge queue ones below, start again at step 2, whatever the message names: what the server holds decides. When such a wake arrives while gf-change-merge or gf-change-build is working in this thread, start nothing: that run goes on. When gf-change-build's last run here returned held, run gf-change-build instead (step 7). After a `question_answered` wake for a build that is not held, also read `goodflows cr questions -n <number>`, show the person the answer, and leave it to them what to do with it.

Outside local mode, a plugin wake for a `merge_queue_ready` or `merge_queue_removed` event starts no round: hand it directly to the `gf-change-merge` skill for a queue status check of that change request. Neither event is a merge yes or an answer to any item, whatever its note says.

## 7. Hand agent reasons to gf-change-build

Missing input and failures are gf-change-build's: it resumes from `.goodflows/build/<id>/log.md`, ships, and returns a new verdict. When the remaining reasons are the agent's own, run gf-change-build on the change without offering or asking first, then come back to step 2 with its verdict. When gf-change-build returns held, it pushed nothing because the questions it held are open: show the person the held questions from its final report, and do not run gf-change-build again until they are answered, by the person or by answers recorded on the server, or the person says to ship anyway. On a wake or another agent's message, run it to check: it reads the recorded answers itself, and changes no code while a posted question is open.

When an answer sends the change back for re-approval and the person approves the edited change again, gf-change-write makes the approving move, `goodflows change move <id> ready_for_agent`, and resumes the build once, under the same hold rule as a first approval. Never make the approving move here. Run gf-change-build on a change the server does not show as `ready_for_agent`, `in_progress` or `in_review` only through gf-change-write; resume the build here only for a change the server shows in one of those states.

## 8. Merge on a yes

At `mergeable`, say so with the head and the target. When the person gave a merge yes that has not lapsed (the rules above) and the verdict is `mergeable` at the head they answered (for a merge named at approval, the first head the build brought to `mergeable`), run gf-change-merge on it with no further question.

**The recorded merge approval.** Without such a yes, outside local mode and when the policy names the project's orchestrator, read `goodflows cr merge-approval -n <number> --json`. The approval in `.merge_approval` is a merge yes too, across new heads, waits, wakes and re-approvals of the change, but it counts only while all of these hold:

- This session ran gf-change-build on the change.
- The approval's `approved_by.user_id` is the policy's `orchestrator.user_id` now.
- The policy's `orchestrator.merge` allows this merge now: it is `any`, or it is `two_way` and the change's approved version has `door` `two_way`. Read `approved_version` from `goodflows change show <id> --json`, also once the change is archived, and `.door` from `goodflows change show <id> --version <approved version> --json`.
- No brief here forbids merging.
- The person has not typed here that this change request is not to be merged, nor answered the question whether to merge it with anything but a yes. After either, only a merge yes they type merges it.
- No merge attempt on this change request has ended without merging: `.goodflows/merge/<number>/attempt.json` has no `ended`, and no gf-change-merge run in this thread stopped short of the merge. Waiting in the merge queue is not an end. Once an attempt has ended, whatever ended it, only a merge yes the person types starts another.

When it counts, run gf-change-merge with no further question, and say in the report that the project's orchestrator approved the merge, who that is and when. When none counts, call `goodflows_watch_change_request` as step 4 says, read the approval once more, and when still none counts, ask the person, saying whether no approval is recorded or which condition one fails. When the installed goodflows or the server cannot read merge approvals, say so and ask.

**Ask.** Otherwise ask exactly: "Merge #<number> into <target>?" When the policy names the project's orchestrator and an approval would count here, add that the project's orchestrator can approve the merge too. The server keeps the first approval, so after one a former orchestrator gave, no other counts. Run gf-change-merge on the person's answer only when the person's next message says yes to that question or names a merge of this change request. Any other reply leaves the change request mergeable and unmerged.

## Report

End each turn with: what you recorded (item, answer, command result), the verdict now, who acted on anything answered elsewhere, and the next step with who takes it. Link the change request `url` as a reference only, never as the place to act.
