---
format: goodflows-change/1
id: report-merge-conflict-resolution
status: proposed
size: small
door: one_way
capabilities: [merge-coordination, change-merge]
depends_on: [fix-gf-change-merge-follow-ups]
goals:
  - {id: G1, text: "gf-change-merge tells the server, under its lease, which paths a conflict resolution touched, so the verdict asks a person about review-gated or driven resolutions and gates the merged commit on the required workflows"}
  - {id: G2, text: "Against a server without the resolution route, the CLI and the skill ask a person instead of failing with a raw 404"}
non_goals:
  - {id: N1, text: "Any server change; goodflows-web CR #34 already shipped the route, the reasons and the item kind"}
  - {id: N2, text: "Reporting resolutions made outside gf-change-merge"}
anti_goals:
  - {id: A1, text: "A resolution pushed to the target that the server was never told about, while the server supports the route"}
  - {id: A2, text: "A patch_id that differs between two reports of the same resolution, which would make a person answer the same resolution twice"}
decisions:
  - id: D1
    question: What is the subcommand called and what does it take?
    answer: "goodflows cr lease resolution <LEASE_ID> --commit <REV>. It computes paths and patch_id itself from the merged commit and its two parents; nobody passes them by hand"
    by: agent
    why: "Lease commands already take the lease id as their argument, and the route is PUT merge-leases/<id>/resolution. Computing paths and patch_id inside the CLI keeps CR #34's patch_id definition in one place (A2)"
    rejected: [goodflows cr resolution, goodflows cr lease resolve, flags for --paths and --patch-id]
  - id: D2
    question: How are paths and patch_id computed?
    answer: "The automatic merge result is the tree git merge-tree --write-tree prints for the commit's first and second parent, conflict markers included. paths are the files where the merged commit differs from that tree; patch_id is git patch-id --stable of the diff from that tree to the merged commit, limited to paths, or null when git prints no id. A commit without exactly two parents, or with no such path, is refused and nothing is sent"
    by: agent
    why: "This is CR #34's D17 definition, made concrete. merge-tree --write-tree reproduces the automatic merge without a worktree and is deterministic for the same parents"
    rejected: [patch-id of the whole merge against its first parent, the conflict-marker worktree state saved by the skill]
  - id: D3
    question: How does the CLI find out the server supports the route?
    answer: "It asks /api/v1/openapi for PUT /api/v1/projects/{project}/merge-leases/{lease_id}/resolution before sending, as cr reapply does; when the route is missing it exits 1 with code unsupported, says the server is older and nothing was sent"
    by: agent
    why: "From the coordinator's brief and CR #34's D11: on an older server the client must ask a person rather than get a raw 404"
    rejected: [send and map a 404]
  - id: D4
    question: How are the route's refusals shown?
    answer: "409 lease_not_active as the other lease commands show it; 409 stale_head naming the change request's current head; 413 saying the report has more paths than the server accepts; 422 listing each field at fault as the server names it. Each exits 1, and with --json prints the CLI's usual error event with the server's error as code"
    by: agent
    why: "From the coordinator's brief; reuses the CLI's existing error shapes so the skill handles them like the other lease commands"
    rejected: []
  - id: D5
    question: What does cr lease heartbeat print for the new 409 needs_review?
    answer: "Its own message: the verdict needs review, so the server released the lease; answer the review and acquire again. Exit 1, code needs_review"
    by: agent
    why: "CR #34 releases a lease on a needs_review heartbeat; today the CLI prints it as a generic server error, and gf-change-merge stops on a failure that names needs_review"
    rejected: []
  - id: D6
    question: When does gf-change-merge report, and what does a refusal do?
    answer: "Right after it commits a resolution and before the merge-result runs. unsupported: cleanup, then ask the person whether to merge this resolution without a server record (a yes in the conversation, as for a kept resolution). lease_not_active: a restart. stale_head: cleanup and stop, since the head moved"
    by: agent
    why: "From the coordinator's brief. Reporting before the runs means the runs and the required workflows grade a commit the server knows is a resolution"
    rejected: [report after the merge-result runs]
  - id: D7
    question: How does gf-change-merge handle the new verdict reasons?
    answer: "merge_conflict_resolved: cleanup (the heartbeat's needs_review release does the same) and route the person to gf-change-land; the next run reapplies the kept resolution, whose same patch_id keeps their answers. merge_result_workflow_missing: run each required workflow on the merged commit through run-ci-<app> with history on, then read the verdict again. merge_result_workflow_failed: a conflict stop with today's remedy"
    by: agent
    why: "From the coordinator's brief. CR #34 keys merge_conflict_resolved items on patch_id, so a reapplied resolution keeps its answers across the release and the next acquire"
    rejected: []
  - id: D8
    question: "In server mode, which ask gates a resolution that touches review-gated or covered paths: the skill's own stop, the server's merge_conflict_resolved item, or both?"
    answer: "Recommend: the server's item replaces the skill's conversational stop whenever the server supports the route; the skill commits, reports, and the person answers the item through gf-change-land. The skill's own stop remains for local mode, for an older server, and for paths only the skill counts as covered (feature validate failed)"
    by: agent
    why: "Without this, the person says yes in the conversation and then again on the item. Open for tbrewer"
    rejected: [keep both asks]
left_to_builder:
  - "The text of each message, with the bar that each names the lease, commit or head at fault and what to do next"
  - "The fields of the success event beyond the server's response, as long as --json prints the response's lease_id, change_request, head, base, commit, paths, patch_id and reported_at"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test or a check a verify run drives"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

goodflows-web CR #34 shipped `PUT merge-leases/:lease_id/resolution` and three verdict reasons that gate a resolved merge. gf-change-merge resolves conflicts in its merge commit (CR #15) but has no way to tell the server, so the server cannot ask about review-gated resolutions or gate the merged commit on required workflows.

## Context

`goodflows cr lease` has acquire, heartbeat and release. `cr reapply` already checks `/api/v1/openapi` for a route before sending. CR #34 defines the body as exactly `{commit, paths, patch_id}` and `patch_id` as the `git patch-id --stable` of the diff from the automatic merge to the merged commit, limited to the resolved paths, or null. A resolution applies until the next acquire; `merge_conflict_resolved` item ids include `patch_id`, so answers survive a release and a later reapply of the same resolution. This change is written on top of `fix-gf-change-merge-follow-ups`'s skill text.

## Approaches

1. A CLI subcommand that computes and sends the report, called by the skill (picked): one place owns the patch_id definition.
2. The skill computes paths and patch_id with git and calls the API itself: no public command, but every agent recomputes patch_id and may drift (A2).
