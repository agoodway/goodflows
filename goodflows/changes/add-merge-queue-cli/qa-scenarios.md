---
format: qa-scenarios/2
source: intent
change: "add-merge-queue-cli"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Join a different checkout's head twice"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "Join uses the reported revision", implied: true}
      - {capability: "merge-coordination", requirement: "Queue commands report the server's turn", implied: true}
  - id: 2
    name: "Read two queues and leave twice"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "List preserves each target's queue order", implied: true}
      - {capability: "merge-coordination", requirement: "Status distinguishes absence from failure", implied: true}
      - {capability: "merge-coordination", requirement: "Leave succeeds even when absent", implied: true}
  - id: 3
    name: "Wake on promotion"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "Wait confirms the original turn against current status", implied: true}
  - id: 4
    name: "Ignore an old promotion and stop after removal"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "Wait confirms the original turn against current status", implied: true}
  - id: 5
    name: "Respect another request's turn"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "A taken slot names its holder", scenario: "Holder unknown"}
      - {capability: "merge-coordination", requirement: "cr lease acquire asks for the merge slot at HEAD", implied: true}
  - id: 6
    name: "Keep the holder retry guidance"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "A taken slot names its holder", scenario: "Holder known"}
---

# QA: add-merge-queue-cli

Use verify-goodflows-cli with a disposable project on a web checkout with add-merge-queue. Start each scenario with mergeable CRs 1 and 2 targeting main and 3 targeting release. Use the selected CR's checkout for lease commands. Compare CLI results with the isolated API and server request log.

## Scenarios

### 1. Join a different checkout's head twice (Must)

1. From CR 2's checkout run `goodflows cr queue join -n 1 --json` on an empty queue.
   - Expect: Exit 0. The 201 result yields one `merge_queue` event with action `join`. Its `data` shows CR 1's reported head, main, position 1, ready and a UTC claim deadline five minutes after promotion.
2. Repeat `goodflows cr queue join -n 1 --json` before expiry.
   - Expect: Exit 0 on 200. The deadline stays the same and `GET merge-queue` lists CR 1 once.

### 2. Read two queues and leave twice (Must)

1. With CRs 1, 2 and 3 queued in that order, run `goodflows cr queue list --json`.
   - Expect: The data array shows 1 before 2 at positions 1 and 2 on main, and 3 at position 1 on release.
2. Run `goodflows cr queue status -n 2`.
   - Expect: CR 2 is waiting at position 2 on main without a claim deadline.
3. Run `goodflows cr queue leave -n 2 --json` twice.
   - Expect: Both deletes exit 0 with null data.
4. Run `goodflows cr queue status -n 2 --json`.
   - Expect: Exit 0 with null data. The project queue still contains 1 and 3.

### 3. Wake on promotion (Must)

1. With CR 2 behind ready CR 1, start `goodflows cr queue wait -n 2 --json`.
   - Expect: The CLI reads status and waits on the project events feed for CR 2.
2. In another process run `goodflows cr queue leave -n 1`.
   - Expect: After `merge_queue_ready` the waiter reads status again and exits 0 with CR 2's ready entry and current deadline. It sends no lease request.
3. Run `goodflows cr queue wait -n 2` again before expiry.
   - Expect: Exit 0 on the initial ready status without waiting for another event.

### 4. Ignore an old promotion and stop after removal (Must)

1. After CR 2 previously became ready and left, queue it behind ready CR 1 at the same head and run `goodflows cr queue wait -n 2 --json`.
   - Expect: The old ready and removed events do not end the wait while status is waiting.
2. In another process run `goodflows cr queue leave -n 2`.
   - Expect: After receiving the removal the waiter checks status, reports `queue_removed` with reason `left` and exits 1. No new join appears in the server log.
3. Run `goodflows cr queue wait -n 2` again.
   - Expect: Exit 1 on absence. The queue still excludes CR 2.
4. Repeat with the waiter suspended after it reads its waiting entry. Leave and rejoin at the same head before resuming it.
   - Expect: The new entry_id differs. Wait exits 1 with `queue_replaced` and leaves the new entry alone.
5. Run `goodflows cr queue wait -n 2 --json` against an unreachable loopback server.
   - Expect: Exit 1 with `runtime`, not a queue state error.

### 5. Respect another request's turn (Must)

1. With CR 1 ready and CR 2 second, run `goodflows cr lease acquire -n 2 --base main` before CR 1 claims.
   - Expect: Exit 1 on `slot_taken`. The message names CR 1 as next and position 2 for the caller, without claiming a lease exists. CR 1 stays ready.
2. Save CR 1's entry_id, leave both queues and rejoin CR 1. From its checkout run `goodflows cr lease acquire -n 1 --base main --queue-entry OLD` with the saved ID, then repeat with the new ID.
   - Expect: The old claim exits 1 on stale_queue_entry with no unconditional retry. Only the new ID yields a lease and exit 0.

### 6. Keep the holder retry guidance (Must)

1. With CR 1 holding an active lease on main, run `goodflows cr lease acquire -n 2 --base main`.
   - Expect: Exit 1. The message names CR 1, gives its lease expiry and advises retry after merge or expiry.
2. While the lease remains active, run `goodflows cr queue join -n 1`.
   - Expect: Exit 1 identifying `already_leased`. No queue entry appears for CR 1.
