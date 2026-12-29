## ADDED Requirements

### Requirement: An authorized merge joins only on contention
Refs: D1, D7, G1
Outside local mode, gf-change-merge SHALL first try the ordinary eligible `goodflows cr lease acquire`. On `slot_taken` it SHALL attempt `goodflows_watch_change_request` for that CR with the default types before automatically running `goodflows cr queue join -n CR --json` and immediately reading `goodflows cr queue status -n CR --json`. It SHALL act on an already ready or removed entry before sleeping. No other initial acquire result SHALL trigger a join. Local mode SHALL use neither queue nor watch.

### Requirement: A waiting agent reports its position and sleeps
Refs: D1, D7, G2
For a matching `waiting` entry gf-change-merge SHALL report the CR, target and current position. With a working watch it SHALL end the turn without polling or running a CLI wait. While queued it SHALL hold no lease and send no heartbeats.

### Requirement: CLI wait substitutes for an unavailable watch
Refs: D3, D7, G1, G2
Use JSON error `code` to distinguish `queue_removed` (with `reason`), `queue_absent`, `queue_expired` and `queue_replaced` from `runtime`. On confirmed absence without a known reason report that the entry is gone, without guessing why.
When the watch is missing or fails and the entry is waiting, gf-change-merge SHALL run `goodflows cr queue wait -n CR --json`. It SHALL handle exit 0 as a ready signal and distinguish a removal on exit 1 from an error. When neither method can wait it SHALL stop and warn that nothing will wake the agent, naming the CR, failure and how to check status manually.

### Requirement: Only the current authorized turn can acquire
Refs: D4, D7, G1
Retain the opaque `entry_id` returned in join's `data`. Require the current status entry and any triggering queue event's `data.entry_id` to match it, including on a same-head rejoin. A resync without an event must check the retained ID against status.
For a queued claim gf-change-merge SHALL pass `--queue-entry ID` with that retained ID to `cr lease acquire`. On `stale_queue_entry` recheck status and stop the stale attempt without an unconditional retry or automatic rejoin.
On immediate status, either queue event or CLI wait completion, gf-change-merge SHALL check authoritative queue status and the current CR against this thread's outstanding authorized attempt. It SHALL ignore stale and duplicate notifications and never take a second lease or repeat a push for one turn. Only a `ready` entry matching the CR, authorized head and target branch can proceed. The agent SHALL acquire through the existing lease command before `claim_by`, five minutes from promotion, not receipt. It SHALL NOT proceed on unknown status, changed head or target, lapsed authorization or an expired turn.

### Requirement: Promotion preserves acquire eligibility
Refs: D4, G1
Before claiming, gf-change-merge SHALL repeat its ordinary preconditions and verdict check, including the existing exception for a kept resolution at this head and its review and approval checks. Readiness SHALL neither require a strictly mergeable verdict when that exception allows acquire nor override a missing resolution approval or another blocker. After acquire the usual heartbeat, grading and pre-push checks SHALL still apply.

### Requirement: Removal ends the queued attempt
Refs: D5, G2
On confirmed removal gf-change-merge SHALL report the reason, end the attempt and rejoin only on an explicit request from the person. A later wake SHALL NOT revive it.

### Requirement: A stop for a person cannot resume on a wake
Refs: D5, G2
Before waiting on a person during an active pre-push merge, gf-change-merge SHALL stop the heartbeat, release the lease and end automatic continuation. It SHALL NOT rejoin or resume on a notification. A later person-directed run SHALL follow the existing approval and reacquisition rules.

### Requirement: Automatic restarts return to the back
Refs: D6, D1, G1, G2
On an automatic restart of an active server merge, gf-change-merge SHALL clean up the old attempt and rejoin at the back instead of retrying acquire ahead of waiters, only while the original authorization, head, target branch and acquire eligibility still hold. It SHALL use the same watch, immediate status check and fallback, and report the new position. It SHALL carry the existing three-restart limit and causes across waits and turns for this merge, stop at the limit and report each cause. Queue wakes alone SHALL NOT count as restarts.
