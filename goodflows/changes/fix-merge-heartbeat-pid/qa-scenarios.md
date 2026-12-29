---
format: qa-scenarios/2
source: intent
change: "fix-merge-heartbeat-pid"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Cleanup stops a loop that setsid forked"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The heartbeat loop records its own process id"
        implied: true
  - id: 2
    name: "Cleanup stops a loop that setsid did not fork"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The heartbeat loop records its own process id"
        implied: true
  - id: 3
    name: "Where setsid is missing, a loop the harness detached is recorded and stopped"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The heartbeat loop records its own process id"
        implied: true
  - id: 4
    name: "A loop whose pid file never appears stops the merge"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A heartbeat loop that does not start stops the merge"
        implied: true
  - id: 5
    name: "A loop that starts after the wait gave up writes nothing"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A heartbeat loop that does not start stops the merge"
        implied: true
  - id: 6
    name: "A new start stops an earlier loop of the same change request"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "An earlier heartbeat loop is stopped before a new start"
        implied: true
---

# QA: fix-merge-heartbeat-pid

Run these on a scratch directory with the gf-change-merge skill installed by `goodflows skills install`, a fake `goodflows` on `PATH` whose `cr lease heartbeat` appends a line to a calls file and succeeds and whose `cr lease release` appends a line to a release file, and a heartbeat interval of 1 second. Nothing contacts a GoodFlows server. Scenarios 1 and 2 need `setsid`, so they run on Linux; scenario 3 runs anywhere, including macOS.

## Scenarios

### 1. Cleanup stops a loop that setsid forked (Must)

1. In a bash with job control on (`set -m`), run the installed skill's start snippet with `setsid nohup` in place, then its wait for the pid file.
   - Expect: the wait exits 0, `heartbeat.pid` names a running heartbeat loop, and the calls file grows by about one line a second.
2. Run the skill's cleanup step that stops the loop.
   - Expect: within 5 seconds the process `heartbeat.pid` named is gone (or a zombie), and after 3 more seconds the calls file has not grown.

### 2. Cleanup stops a loop that setsid did not fork (Must)

1. In a bash without job control, run the same snippet and wait.
   - Expect: the wait exits 0, `heartbeat.pid` names the running heartbeat loop, and the calls file grows.
2. Run the cleanup step.
   - Expect: within 5 seconds that process is gone, and after 3 more seconds the calls file has not grown.

### 3. Where setsid is missing, a loop the harness detached is recorded and stopped (Must)

1. With no `setsid` on `PATH`, read the installed skill's start step.
   - Expect: it tells the agent to detach the loop with the harness's own way to keep a background process running, and not with `nohup` alone.
2. Start the loop's command from a separate shell that exits right after starting it, standing in for the harness, then run the skill's wait for the pid file from another shell.
   - Expect: the wait exits 0, `heartbeat.pid` names the running loop, and the calls file grows.
3. Run the cleanup step.
   - Expect: within 5 seconds that process is gone, and after 3 more seconds the calls file has not grown.

### 4. A loop whose pid file never appears stops the merge (Must)

1. Put a fake `setsid` on `PATH` that exits 0 without starting anything, then run the start snippet and its wait.
   - Expect: the wait exits non-zero within 12 seconds, and no `heartbeat.pid` exists afterwards.
2. Read the installed skill's text for a start whose pid file never appears.
   - Expect: it tells the agent to run cleanup, which releases the lease, and stop without restarting, and it does not count the failure as a lost lease.

### 5. A loop that starts after the wait gave up writes nothing (Must)

1. Put a fake `setsid` on `PATH` that sleeps 15 seconds, then runs its arguments. Run the start snippet and its wait.
   - Expect: the wait exits non-zero within 12 seconds.
2. Wait 10 more seconds.
   - Expect: no `heartbeat.pid` and no `heartbeat-failed` exist, the calls file has no heartbeat, and no heartbeat loop process is running.

### 6. A new start stops an earlier loop of the same change request (Must)

1. Start the loop as scenario 2 does, then delete nothing and run the start snippet and wait again for the same change request number.
   - Expect: the first loop's process is gone, `heartbeat.pid` names a new running loop, and only one heartbeat loop for that number is running.
2. Write an earlier `heartbeat.pid` naming a running `sleep 60` process, then run the start snippet and wait.
   - Expect: the `sleep 60` process is still running, and `heartbeat.pid` names the new loop.
