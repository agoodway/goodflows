## ADDED Requirements

### Requirement: An approved change authorizes the steps up to the verdict
Refs: D8, D23, G1, A2
The gf-change-build skill SHALL state that an approved change authorizes the run to commit, push with `goodflows cr push` without force, open the change request, upload scenario sets, runs and claims, and run `goodflows cr ready`, with no further yes from a person; that a brief telling it not to merge, or to stop and report, means stopping at the verdict, not before the push; and that a brief explicitly forbidding one of these steps, such as "don't push", is obeyed. Merging, force-pushing, secrets, deploys and the first answer on one-way doors, migrations and auth SHALL stay a person's call. None of gf-change-build, gf-change-land and gf-change-merge SHALL ask a person whether to commit, push, open the change request or mark it ready.

### Requirement: A merge named with the answers is the merge yes
Refs: D5, D6, D14, D15, D16, D21, D22, G2, A1
The gf-change-land skill SHALL treat a message from the person that answers its round and names a merge of this change request, such as "approve ... and merge", "then merge", "merge #<number>" or "Approve all and merge", as the yes to merging it, and SHALL run gf-change-merge on it only once the verdict is mergeable at the head the person answered. "Ship it", "land it", "looks good", and a merge naming another change request number SHALL NOT count. Only a message the person types in the thread SHALL count; a plugin wake message, a quoted event note, or an answer recorded on the web page or with `cr answer` SHALL NOT. The yes SHALL lapse when the head changes before the verdict is mergeable, a new item needs the person, or the message left an item marked `(answer individually)` open; gf-change-land then asks the person again whether to merge. Otherwise it SHALL hold across waits and plugin wakes until the change request merges. Without a merge yes, gf-change-land SHALL ask the person whether to merge once the verdict is mergeable. A message that names no merge SHALL leave the change request unmerged, and the yes SHALL never cover a force-push. When every open item's recommendation is approve, the round SHALL offer "Approve all and merge" as one suggested reply, or "Approve 1-N and merge" naming the item numbers when the round has items marked `(answer individually)`; a round with any other item SHALL offer no merge reply. gf-change-build's final report SHALL mark each item that needs its own answer `(answer individually)` and say a numbered answer covers it, and at mergeable SHALL say the person can name the merge in their answer instead of saying a separate merge question follows; an answer to that report follows the same rules, at the head the report names.

### Requirement: A numbered answer settles an item that needs its own answer
Refs: D7, G3, A3
The gf-change-land skill SHALL count an answer that names an item's number, as in "1 approve, 2 approve", "1, 3 approve", or "approve 1-4" with a range that includes the item, as that item's own answer. "Approve all", "yes to all" and a bare "yes" SHALL NOT settle an item marked `(answer individually)`; such an item stays open and is asked again. The first round that lists such an item SHALL tell the person that a numbered answer covers it.

### Requirement: gf-change-build watches a change request it leaves short of mergeable
Refs: D9, D17, D18, D20, G4
Outside local mode, when a gf-change-build run stops after ship on a change request whose verdict is not mergeable, the orchestrator, not a subagent, SHALL call `goodflows_watch_change_request` with that change request's number before the final report when the harness has that tool, and the report SHALL say the thread is watching it. When the tool is missing or the call fails, the report SHALL say nothing watches the change request, quoting the tool's error when it failed, and the skill SHALL NOT poll. When a watch wakes the thread, it SHALL continue as gf-change-land from reading the verdict.

### Requirement: gf-change-land watches whenever it stops short of mergeable
Refs: D9, D17, G4
The gf-change-land skill SHALL call `goodflows_watch_change_request` with the change request's number after each round, and whenever it ends its turn on a change request that is open or draft and not mergeable, when the harness has that tool. When the tool is missing or the call fails, it SHALL say nothing watches the change request, quoting the tool's error when it failed, and SHALL NOT poll.

### Requirement: gf-change-merge accepts the merge yes gf-change-land took
Refs: D5, D15, A1
The gf-change-merge skill SHALL accept as its approval a merge the person named in a message gf-change-land took as the merge yes, under the same conditions: the verdict is mergeable at the head the person answered. It SHALL still read the verdict right before pushing and stop when it is not mergeable, and SHALL NOT force-push. A verdict turning mergeable SHALL NOT count as approval by itself; the approval is the person's message.

### Requirement: gf-change-write takes a numbered answer as a question's own answer
Refs: D10, G3, A3
The gf-change-write skill SHALL count an answer that names a question's number, such as "1-9 yes" or "Q3 yes", as that question's own answer for a question marked `(answer individually)`, and a bare "yes to all" SHALL still not settle such a question.
