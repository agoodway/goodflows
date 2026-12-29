## ADDED Requirements

### Requirement: An authorized merge joins only on contention
Refs: D1, D7, G1, D19
Outside local mode, gf-change-merge SHALL first try the ordinary eligible `goodflows cr lease acquire`. On `slot_taken`, before the watch it SHALL check that the installed goodflows has `cr queue` and `cr lease acquire --queue-entry`, and otherwise end the attempt and stop without watching or joining, saying to upgrade goodflows. It SHALL then attempt `goodflows_watch_change_request` for that CR with the default types before automatically running `goodflows cr queue join -n CR --json` and immediately reading `goodflows cr queue status -n CR --json`. It SHALL act on an already ready or removed entry before sleeping. No other initial acquire result SHALL trigger a join. Local mode SHALL use neither queue nor watch.

### Requirement: A waiting agent reports its position and sleeps
Refs: D1, D7, G2
For a matching `waiting` entry gf-change-merge SHALL report the CR, target and current position. With a working watch it SHALL end the turn without polling or running a CLI wait. While queued it SHALL hold no lease and send no heartbeats.

### Requirement: CLI wait substitutes for an unavailable watch
Refs: D3, D7, G1, G2
Use JSON error `code` to distinguish `queue_removed` (with `reason`), `queue_absent`, `queue_expired` and `queue_replaced` from `runtime`. On confirmed absence without a known reason report that the entry is gone, without guessing why.
When the watch is missing or fails and the entry is waiting, gf-change-merge SHALL run `goodflows cr queue wait -n CR --json`. It SHALL handle exit 0 as a ready signal and distinguish a removal on exit 1 from an error. When neither method can wait it SHALL stop and warn that nothing will wake the agent, naming the CR, failure and how to check status manually.

### Requirement: Only the current authorized turn can acquire
Refs: D4, D7, G1, D11, D12, D13, D14, D15, D16, D18, D20
Retain the opaque `entry_id` returned in join's `data`. Require the current status entry and any triggering queue event's `data.entry_id` to match it, including on a same-head rejoin. A resync without an event must check the retained ID against status.
gf-change-merge SHALL keep the authorized attempt (the session that wrote it, head, target branch, the person's request, `entry_id`, the claimed entry, restarts with their causes, and why it ended) in `.goodflows/merge/<number>/attempt.json`, written from the person's request, the change request's status, join's reply and its own results, never from event data. A wake in a session other than the one the attempt names SHALL only read queue status and report it, and SHALL NOT claim, end or rewrite the attempt; when the harness gives no session id, the attempt SHALL name none, and only one session in a checkout may then merge that change request. Every stop SHALL end the attempt there, except a sleep in the queue, including after an unknown status read while a working watch remains, and the warning that nothing will wake the agent; a wake that finds no open attempt SHALL NOT act. When an attempt ends while its entry is still waiting or ready, gf-change-merge SHALL NOT leave the queue itself and SHALL tell the person that `goodflows cr queue leave -n CR --json` frees the target for the next waiter sooner. A status entry with another `entry_id`, or a `queue_replaced` error, SHALL end the attempt, be reported, and leave that entry alone. A person's merge request for the same head and target while a queued attempt is open SHALL continue it at the status check instead of joining again, and the attempt then names the requesting session.
For a queued claim gf-change-merge SHALL pass `--queue-entry ID` with that retained ID to `cr lease acquire`. On `stale_queue_entry` recheck status and stop the stale attempt without an unconditional retry or automatic rejoin. Any other refusal of a queued claim SHALL end the attempt with its message, without going back to the change request checks or joining again. A queued claim's acquire that gets no answer from the server SHALL be run once more before `claim_by`; on any other result gf-change-merge SHALL release any lease id either acquire returned, end the attempt, and report that a lease the first acquire may have taken holds the target until its TTL ends.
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
Refs: D6, D1, G1, G2, D11
On an automatic restart of an active server merge, gf-change-merge SHALL clean up the old attempt and rejoin at the back instead of retrying acquire ahead of waiters, only while the original authorization, head, target branch and acquire eligibility still hold. It SHALL use the same watch, immediate status check and fallback, and report the new position. It SHALL carry the existing three-restart limit and causes across waits and turns for this merge in `attempt.json`, stop at the limit and report each cause. Queue wakes alone SHALL NOT count as restarts.
