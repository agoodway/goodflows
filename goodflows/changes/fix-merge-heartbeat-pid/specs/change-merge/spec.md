## ADDED Requirements

### Requirement: The heartbeat loop records its own process id
Refs: D1, D3, D4, D6, D7, G1
gf-change-merge SHALL start the heartbeat loop so that `.goodflows/merge/<number>/heartbeat.pid` holds the process id of the loop itself, written by the loop before its first heartbeat wait, whether or not the command that detaches it forks. It SHALL detach the loop with `setsid nohup`, or with the harness's own way to keep a background process running; where `setsid` is not on `PATH` it SHALL use the harness's way and not `nohup` alone. After starting the loop, the agent's own shell SHALL wait for the pid file as a step of its own. Cleanup's `kill` of the recorded pid SHALL then stop the loop, so that it starts no further heartbeat.

### Requirement: A heartbeat loop that does not start stops the merge
Refs: D2, D8, D9, D11, G1
When no pid file appears within 10 seconds of starting the heartbeat loop, gf-change-merge SHALL treat the start as failed: run cleanup, which releases the lease, and stop without restarting. A loop that starts after the wait gave up SHALL exit without writing `heartbeat.pid` or `heartbeat-failed`. The loop SHALL also check its token before each heartbeat and before it writes `heartbeat-failed`, and SHALL exit without writing anything once the token file no longer holds its token.

### Requirement: An earlier heartbeat loop is stopped before a new start
Refs: D10, G1
Before starting the heartbeat loop, gf-change-merge SHALL stop the process an earlier `heartbeat.pid` of the same change request names, only when that process is a heartbeat loop for this change request, and then remove the file.
