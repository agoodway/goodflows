---
format: goodflows-change/1
id: report-merge-conflict-resolution
status: archived
size: small
door: one_way
capabilities: [merge-coordination, change-merge]
depends_on: [fix-gf-change-merge-follow-ups]
goals:
  - {id: G1, text: "gf-change-merge tells the server, under its lease, which paths a conflict resolution touched, so the verdict asks a person about review-gated or driven resolutions and gates the merged commit on the required workflows"}
  - {id: G2, text: "Against a server without the resolution route, the CLI says the server is older instead of failing with a raw 404, and the skill merges under the rules it has today"}
non_goals:
  - {id: N1, text: "Any server change; goodflows-web CR #34 already shipped the route, the reasons and the item kind"}
  - {id: N2, text: "Reporting resolutions made outside gf-change-merge"}
anti_goals:
  - {id: A1, text: "A resolution pushed to the target that the server was never told about, while the server supports the route"}
  - {id: A2, text: "A patch_id that differs between two reports of the same resolution, which would make a person answer the same resolution twice"}
decisions:
  - id: D1
    question: What is the subcommand called and what does it take?
    answer: "goodflows cr lease resolution <LEASE_ID> --commit <REV>. It computes paths and patch_id itself from the merged commit and its two parents; nobody passes them by hand. On success it prints one event of type merge_resolution holding the server's response"
    by: user
    why: "Accepted recommendation: Lease commands already take the lease id as their argument, and the route is PUT merge-leases/<id>/resolution. Computing paths and patch_id inside the CLI keeps goodflows-web CR #34's patch_id definition in one place (A2). The event type follows merge_lease"
    rejected: [goodflows cr resolution, goodflows cr lease resolve, goodflows cr lease report-resolution, flags for --paths and --patch-id, the skill computing both and calling the API itself (every agent recomputes patch_id and may drift)]
  - id: D2
    question: How are paths and patch_id computed?
    answer: "The automatic merge result is the tree git merge-tree --write-tree gives for the commit's first and second parent, in that order, with plain merge-style conflict markers. paths are the literal names of the files that differ between that tree and the merged commit, without rename detection. patch_id is git patch-id --stable of the diff from that tree to the merged commit limited to paths, with a/ and b/ prefixes, no rename detection, git's default diff algorithm and three lines of context, after every removed line that starts with <<<<<<< or >>>>>>> loses the label after the marker; null when git prints no id. Git older than 2.38 (no merge-tree --write-tree), a commit without exactly two parents, no such path, or more than 10,000 such paths is refused and nothing is sent"
    by: agent
    why: "This is CR #34's D16 definition, made concrete. The marker labels are the parents' names, so without the strip the same resolution on a newer base would get a new id, while the server leaves the base out of item ids so answers survive a newer base. 10,000 is the server's limit on paths"
    rejected: [patch-id of the whole merge against its first parent, the conflict-marker worktree state saved by the skill, temporary refs as fixed labels (writes to the repository)]
  - id: D3
    question: How does the CLI find out the server supports the route?
    answer: "It asks /api/v1/openapi for PUT /api/v1/projects/{project}/merge-leases/{lease_id}/resolution before sending, as cr reapply does; when the route is missing it exits 1, says the server is older than this command and nothing was sent"
    by: agent
    why: "From the coordinator's brief and CR #34's D11: on an older server the client must not get a raw 404"
    rejected: [send and map a 404]
  - id: D4
    question: How are the route's refusals shown?
    answer: "409 lease_not_active with the message heartbeat and release give; 409 stale_head naming the change request's current head; 413 saying the report is larger than the server accepts; 422 listing each field the server names. Each exits 1 with code runtime, like every other server conflict, and agents match the message; the agents guide's conflict table gains a row for each"
    by: agent
    why: "The agents guide already documents that server conflicts keep code runtime and are matched on message; a new coded-error type for one command would split that contract and add public names"
    rejected: [new error codes unsupported, lease_not_active, stale_head, too_large, invalid]
  - id: D5
    question: What do cr lease heartbeat and the skill's heartbeat loop do with the new 409 needs_review?
    answer: "The command prints its own message: the verdict needs review, so the server released the lease; answer the review and acquire again. Exit 1, code runtime, with a row in the agents guide's conflict table. The skill's loop writes the first failed heartbeat's output to heartbeat-failed and skips its retry when that output names needs_review, since the retry would only say lease_not_active"
    by: agent
    why: "CR #34 releases a lease on a needs_review heartbeat; today the CLI prints it as a generic server error, and the loop's retry hides it, so the skill's needs_review stop never fires and it restarts instead"
    rejected: []
  - id: D6
    question: When does gf-change-merge report, and what does each outcome do?
    answer: "Whenever the merged commit holds a resolution, including a kept merged commit a later run reuses, it commits the resolution in <tmp>, keeps it, and reports it after the acquire and before the check gate and the merge-result runs. A client error with no server answer (a timeout) is retried once, since an equal report changes nothing. lease_not_active: a restart. stale_head: cleanup and stop, since the head moved. Route missing: the run goes on under today's rules (CR #15), and the report says the server could not record the resolution. Any other refusal: cleanup and stop with the message; a resolution is never pushed unreported while the server has the route"
    by: user
    why: "Accepted recommendation: Reporting before the gate and the runs means they grade a commit the server knows is a resolution. A new acquire ends the earlier report, so a reused commit must be reported again (A1). On an older server, asking about every resolution would undo CR #15 for servers that cannot record one anyway"
    rejected: [report after the merge-result runs, ask the person before merging any resolution on an older server]
  - id: D7
    question: How does gf-change-merge handle the new verdict reasons?
    answer: "It reads the verdict right after the report. merge_conflict_resolved: cleanup and route the person to gf-change-land; the kept resolution waits on that item. Before acquiring for a resolution that waits on an item, the next run reads goodflows cr review: while the item is open it asks the person to answer it there and does not acquire; when it is answered approve, it acquires and reuses the kept merged commit when head and base are unchanged, or reapplies the kept files on a new merge, so the patch_id and the answer are the same; on any other answer it stops and says the conflict needs resolving by hand on the branch. merge_result_workflow_missing: run each named workflow on the merged commit through the repository's run-ci-<app> skill, which uploads it as the repository's [reporting] settings say, then read the verdict again; when the reason remains, cleanup and stop, saying the workflow's run did not reach the server. merge_result_workflow_failed: a conflict stop with the existing remedy"
    by: agent
    why: "CR #34 keys merge_conflict_resolved items on patch_id and keeps a resolution through a release until the next acquire, so the item and its answer can be read before acquiring, and an acquire with the same patch_id brings the answer back. Stopping right after the report avoids grading a commit that waits on a person"
    rejected: [run the gate and the merge-result drives before reading the verdict]
  - id: D8
    question: "While the server has the route, which ask gates a resolution that touches review-gated or covered paths: the skill's own stop, the server's merge_conflict_resolved item, or both?"
    answer: "The server's item replaces the skill's conversational stop for the paths the verdict's merge_conflict_resolved items name, and gf-change-land's answer to that item is the yes for the kept resolution. After the report, a path the skill's own rule matches that no such item names (a feature the server has not seen driven, or validate failed) gets the skill's own stop. A blocked glob needs no rule: a conflicted path is one the head changed, so such a glob already blocks the head before any lease. Local mode and an older server keep the skill's own stop"
    by: user
    why: "Accepted recommendation: Without this, the person says yes in the conversation and then again on the item; and the server raises items only for needs_review globs and driven features, so the skill's rule still catches the rest"
    rejected: [keep both asks, drop the skill's own rule in server mode]
  - id: D9
    question: What happens to a resolution that needs a yes when the report finds the server lacks the route?
    answer: "The skill only learns that the server lacks the route from cr lease resolution, which needs a merged commit. So with a server it commits in the temporary worktree, reports, and on an older server keeps the resolution, discards that commit with the worktree, and stops for the person's yes as it would have before the commit"
    by: agent
    why: "Found while building: the route check lives in the CLI (D3), so the skill cannot know before committing, and a commit in the temporary worktree is never pushed or kept, so the stop is the same one the rules without a server record give"
    rejected: [check the route in the skill before committing (the skill has no route check of its own)]
  - id: D10
    question: Which merge_conflict_resolved reasons keep gf-change-merge from pushing?
    answer: "Only a merge_conflict_resolved reason whose item is unanswered or answered other than approve. The skill finds the item in goodflows cr review by kind and subject and decides on the verdict's state and the review packet, never on the reason being listed"
    by: agent
    why: "Found while building: the server keeps listing a merge_conflict_resolved reason after its item is answered approve (verdict state mergeable, review 2 of 2 cleared, in QA scenario 6 step 3), so a rule on the listed reason alone would never merge an approved resolution, against D7"
    rejected: [stop on any listed merge_conflict_resolved reason]
  - id: D11
    question: What does cr lease resolution do with a resolved path that is not UTF-8?
    answer: "It exits 1 and sends nothing, like the other refusals, and says to merge the target into the branch by hand"
    by: agent
    why: "Found while building: the server takes paths as JSON strings, so a path git prints that is not UTF-8 cannot be reported as it is, and sending a lossy name would report a path the commit does not have"
    rejected: [send the path with its invalid bytes replaced]
  - id: D12
    question: What does cr lease resolution do in a partial clone?
    answer: "It fetches, in one batch from the promisor remote, the blobs the merge and the diff read: the paths both sides changed, the paths either side added or deleted, and the parents' and the commit's versions of the resolved paths (with several merge bases, every file either side changed). When the remote cannot supply them, it exits 1, sends nothing and says to check that the remote can be reached"
    by: agent
    why: "Found while building: the merge runs in a temporary repository without config (A2), which borrows the objects but cannot fetch a blob a partial clone lacks, so the CLI fetches them first, and only the ones the merge reads"
    rejected: [carry the promisor remote config into the temporary repository (its URL may need the user's credential and proxy config), fetch both versions of every file either side changed (thousands of blobs for a one-file conflict)]
left_to_builder:
  - "The text of each message, with the bar that each names the lease, commit or head at fault and what to do next"
  - "The fields of the success event beyond the server's response, as long as --json prints the response's lease_id, change_request, head, base, commit, paths, patch_id and reported_at"
  - "How the CLI keeps the user's git config (conflictStyle, color, noprefix, external diff, textconv, diff algorithm, context, quotePath, merge drivers) out of paths and patch_id, with the bar that the id equals the one qa-scenarios' hand pipeline prints under any config"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test or a check a verify run drives"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

goodflows-web CR #34 shipped `PUT merge-leases/:lease_id/resolution` and three verdict reasons that gate a resolved merge. gf-change-merge resolves conflicts in its merge commit (CR #15) but has no way to tell the server, so the server cannot ask about review-gated resolutions or gate the merged commit on required workflows.

## Context

`goodflows cr lease` has acquire, heartbeat and release. This change is written on top of `fix-gf-change-merge-follow-ups`'s skill text.
