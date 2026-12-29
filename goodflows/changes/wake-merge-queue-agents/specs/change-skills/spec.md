## MODIFIED Requirements

### Requirement: gf-change-build watches a change request it leaves short of mergeable
Refs: D2, G1
Outside local mode, when a gf-change-build run stops after ship on a change request whose verdict is not mergeable, the orchestrator, not a subagent, SHALL call `goodflows_watch_change_request` with that change request's number before the final report when the harness has that tool, and the report SHALL say the thread is watching it. When the tool is missing or the call fails, the report SHALL say nothing watches the change request, quoting the tool's error when it failed, and the skill SHALL NOT poll. When a watch wakes the thread, it SHALL continue as gf-change-land from reading the verdict, except for `merge_queue_ready` and `merge_queue_removed`, which it SHALL route directly to gf-change-merge for a queue status check, never as merge approval.

## ADDED Requirements

### Requirement: gf-change-land routes queue wakes to the merge skill
Refs: D2, G1
Outside local mode, gf-change-land SHALL route both `merge_queue_ready` and `merge_queue_removed` directly to gf-change-merge for a queue status check instead of starting a review round. Neither event SHALL supply a merge yes or answer an item.
