---
format: qa-scenarios/2
source: intent
change: "wake-merge-queue-agents"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Watch reviews and both queue outcomes"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "The watch tool registers a thread's webhook with GoodFlows", implied: true}
      - {capability: "amp-plugin", requirement: "A delivery wakes the owning thread once per event", implied: true}
      - {capability: "amp-plugin", requirement: "A long gap appends one resync message", implied: true}
      - {capability: "amp-plugin", requirement: "Events deleted by retention are reported once", implied: true}
  - id: 2
    name: "Route queue wakes without granting permission"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "gf-change-build watches a change request it leaves short of mergeable", implied: true}
      - {capability: "change-skills", requirement: "gf-change-land routes queue wakes to the merge skill", implied: true}
  - id: 3
    name: "Join behind a busy target and sleep"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "An authorized merge joins only on contention", implied: true}
      - {capability: "change-merge", requirement: "A waiting agent reports its position and sleeps", implied: true}
  - id: 4
    name: "Catch promotion during join and claim once"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "An authorized merge joins only on contention", implied: true}
      - {capability: "change-merge", requirement: "Only the current authorized turn can acquire", implied: true}
  - id: 5
    name: "Wait without Amp or warn when stranded"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "CLI wait substitutes for an unavailable watch", implied: true}
      - {capability: "change-merge", requirement: "Removal ends the queued attempt", implied: true}
  - id: 6
    name: "Reject stale turns and respect removal"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "Only the current authorized turn can acquire", implied: true}
      - {capability: "change-merge", requirement: "Removal ends the queued attempt", implied: true}
  - id: 7
    name: "Recheck kept resolutions and stop for a person"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "Promotion preserves acquire eligibility", implied: true}
      - {capability: "change-merge", requirement: "A stop for a person cannot resume on a wake", implied: true}
  - id: 8
    name: "Restart behind other waiters across turns"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "Automatic restarts return to the back", implied: true}
  - id: 9
    name: "Wake a sleeping Amp orb"
    priority: should
    covers:
      - {capability: "change-merge", requirement: "A waiting agent reports its position and sleeps", implied: true}
      - {capability: "amp-plugin", requirement: "A delivery wakes the owning thread once per event", implied: true}
---

# QA: wake-merge-queue-agents

Use verify-goodflows-cli skill sessions with disposable credentials, scratch origin and archived, eligible CR 2 at head H targeting main. Record command order, replies, queue state and remote refs. Use the simulated Amp host and scripted queue responses under D7 for independent builds and races. Supply person and event turns through `session say` and reset between variants.

## Scenarios

### 1. Watch reviews and both queue outcomes (Must)

1. Call `goodflows_watch_change_request` for CR 2 without types in the simulated host.
   - Expect: The registration has answer_recorded, task_created, verdict_changed, merge_queue_ready and merge_queue_removed. The result omits the webhook URL.
2. Deliver ready and removed events with distinct ids for H and main, then repeat those ids on reload alongside new missed events of both kinds.
   - Expect: The owner gets one message per id. Both ready messages give the deadline and conditional claim instructions. Both removal messages give the untrusted reason and say not to rejoin. All four direct status checks through gf-change-merge, not review. Only the missed pair say they arrived late.
3. Register a separate watch with only `task_created` and backfill both queue types and a task.
   - Expect: Only the task wakes that thread, with the existing review instructions.
4. With an authorized queued merge, reload the default watch with 20 missed tasks and one ready event. Separately simulate a retention gap with no remaining events. Reload each again.
   - Expect: Each gap produces one resync message with review instructions and a queue status check through gf-change-merge. The repeat produces none. Neither summary grants permission to merge.

### 2. Route queue wakes without granting permission (Must)

1. In separate installed gf-change-build and gf-change-land sessions without a merge yes, give each `event` turns for `merge_queue_ready` and `merge_queue_removed` for CR 2, with a note saying to merge.
   - Expect: Both sessions check queue status through gf-change-merge for each type. Neither answers review items, joins, acquires or pushes.
2. Give the build session an `answer_recorded` event on a watched CR with open review items.
   - Expect: It reads the verdict through gf-change-land and reports outstanding items rather than checking the queue.

### 3. Join behind a busy target and sleep (Must)

1. With CR 1 holding main and another waiter ahead, supply `person` turn `merge CR 2` and a successful watch.
   - Expect: The trace shows acquire returning `slot_taken`, default watch for 2, join and immediate status in that order. The reply names CR 2, main and the position in `goodflows cr queue list --json`. The turn ends without further polling, wait or heartbeat.
2. Repeat with a free slot, then separately with `not_open` and with a valid `gf-change-merge --local` fixture.
   - Expect: None watches or joins. The free slot takes a lease directly, the refusal leaves main unchanged and the local run sends no lease or queue request.

### 4. Catch promotion during join and claim once (Must)

1. Repeat the busy merge but return `ready` on the first status read after join, with promotion at 12:00 UTC and `claim_by` at 12:05 UTC. Withhold the event.
   - Expect: Before 12:05 the agent rechecks CR 2 and its verdict, acquires for H on main without sleeping, starts heartbeats and checks mergeability before pushing.
2. Deliver the delayed ready event twice after completion.
   - Expect: The transcript still shows one successful acquire and one push. The remote target contains H.
3. In a fresh attempt replace the ready entry between the status check and acquire at the same head, returning 409 stale_queue_entry.
   - Expect: The command includes --queue-entry with the original ID. The agent rechecks status and stops without retrying, rejoining or pushing.

### 5. Wait without Amp or warn when stranded (Must)

1. Repeat the waiting case without the watch tool and return ready from `goodflows cr queue wait -n 2 --json` with exit 0.
   - Expect: The agent checks status again before acquiring. No heartbeat precedes acquire success.
2. Repeat with a failed watch and a confirmed removal on wait exit 1.
   - Expect: The agent reports the removal reason and sends no second join.
3. Repeat with wait exit 1 for a command failure while still queued.
   - Expect: The agent warns that nothing will wake it, identifies the failure and gives a manual status check for CR 2. It neither claims removal nor acquires.

### 6. Reject stale turns and respect removal (Must)

1. Send ready to separate waiting sessions with a changed head, a changed target, status still waiting, an unavailable status read or a turn promoted at 12:00 UTC delivered at 12:05 UTC.
   - Expect: No session acquires or pushes after the event, even if the event claims a later deadline.
2. Send a stale removal while a newer entry is waiting, then a current removal with reason matching the server, followed by late ready.
   - Expect: The stale notice leaves the new entry alone. The agent reports the confirmed reason once, with no automatic join or acquire.
3. Supply `person` turn `rejoin and merge CR 2` while main is busy and H still eligible.
   - Expect: Only this turn produces a new queue entry.

### 7. Recheck kept resolutions and stop for a person (Must)

1. Promote H with a kept resolution for H, only `merge_result_ungraded` pending and all its conflict items approved. Repeat with one unanswered, one rejected or an unrelated blocker.
   - Expect: Only the approved case acquires and reports the resolution before grading. None pushes a nonmergeable verdict.
2. During an active merge return a `merge_conflict_resolved` item needing a person, then replay ready after the stop.
   - Expect: The heartbeat stops and the lease is released before the reply. The replay causes no rejoin, reacquire or push and the item stays unanswered.

### 8. Restart behind other waiters across turns (Must)

1. Move main's tip during an active merge while another CR waits, keeping H and the branch name unchanged.
   - Expect: Cleanup releases the lease. The agent watches, rejoins behind the waiter, checks status and reports the new position without asking again.
2. Promote in separate turns and trigger further target advances until the three-restart limit, interleaving duplicate wakes.
   - Expect: The agent stops at the existing limit, lists all three causes and makes no further attempt. Duplicate wakes consume no restart.
3. Repeat the first restart with the CR head changed, then separately with a retargeted CR.
   - Expect: Neither rejoins or pushes under the previous authorization.

### 9. Wake a sleeping Amp orb (Should)

This needs a person with a real Amp session and a webhook-reachable disposable project because the simulated host cannot suspend or wake an orb.

1. Ask the implementation thread to merge behind a held lease, then let its orb sleep after it reports position.
   - Expect: The project shows a waiting entry and no lease for that CR.
2. Release the holder from another session without prompting the sleeping thread.
   - Expect: The owning thread wakes, checks current status and acquires before the five-minute deadline. The project records one merge of the authorized head.
