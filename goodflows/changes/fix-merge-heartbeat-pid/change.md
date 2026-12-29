---
format: goodflows-change/2
id: fix-merge-heartbeat-pid
size: small
door: two_way
capabilities: [change-merge]
depends_on: []
goals:
  - {id: G1, text: "gf-change-merge's cleanup always stops the heartbeat loop it started, however the loop was detached"}
non_goals:
  - {id: N1, text: "Changing the heartbeat interval, the retry on a failed heartbeat, or what the loop writes to heartbeat-failed"}
anti_goals:
  - {id: A1, text: "A heartbeat loop left running after cleanup, holding the target branch's merge slot with no limit"}
decisions:
  - id: D1
    question: Who records the loop's process id?
    answer: "The loop itself: inside its bash -c, it writes its own pid ($$) to .goodflows/merge/<number>/heartbeat.pid before its first sleep. The skill then waits up to 10 seconds for the new file"
    by: user
    why: "Accepted recommendation: $! is the pid of setsid, which forks whenever it is a process group leader, so the file names a process that has already exited and cleanup's kill misses the loop"
    rejected: []
  - id: D2
    question: What happens when the pid file never appears?
    answer: "The start counts as failed: gf-change-merge runs cleanup, which releases the lease, and stops without restarting; the failed start does not count as a lost lease"
    by: user
    why: "Accepted recommendation: a pid file that never appears almost always comes from the environment, such as a harness wrapper or a write error, so every restart would fail the same way. Today a dead loop restarts the run, which the first round's wording got wrong"
    rejected: []
  - id: D3
    question: Does cleanup change?
    answer: "No: cleanup still runs kill \"$(cat .goodflows/merge/<number>/heartbeat.pid)\" and ignores an error, and it now reaches the loop itself"
    by: user
    why: "Accepted recommendation: the fix belongs where the pid is recorded"
    rejected: []
  - id: D4
    question: How is the fix proved?
    answer: "A Must scenario starts the installed skill's snippet in a real shell, runs cleanup, and checks that the loop is gone and sends no further heartbeat"
    by: user
    why: "Accepted recommendation: the bug only shows when the real setsid forks, which a check of the skill text alone cannot catch"
    rejected: [a test of the skill text only]
  - id: D6
    question: How do the pid file and the failed-start rule apply when a harness detaches the loop?
    answer: "The harness option stays. However the loop is detached, the agent's own shell then runs the wait for the pid file as its own step, and a non-zero exit of that wait is the failed start"
    by: agent
    why: "Found by the review check: a harness that backgrounds the snippet hides its exit status, so the wait must run where the agent sees it"
    rejected: [drop the harness option]
  - id: D7
    question: What happens on a machine without setsid, such as macOS?
    answer: "The skill requires the harness's own way to keep a background process running; nohup alone is not enough, since the harness may kill the tool call's process group when the call ends"
    by: user
    why: "Accepted recommendation: a loop killed with its tool call would make every merge on such a machine fail its liveness check"
    rejected: [nohup alone]
  - id: D8
    question: What about a heartbeat already in flight at cleanup?
    answer: "Accepted: cleanup guarantees the loop starts no further heartbeat, not that one already sent is recalled"
    by: agent
    why: "Found by the review check: the server refuses heartbeats on a released lease, so an in-flight one changes nothing"
    rejected: []
  - id: D9
    question: What does a loop that starts after the wait gave up do?
    answer: "Nothing: each start writes a one-time token file the loop checks before it writes anything, and a wait that gives up deletes the token, so a late loop exits without writing heartbeat.pid or heartbeat-failed"
    by: user
    why: "Accepted recommendation: a late loop writing into the folder a retry of the merge uses could make the retry track the wrong loop or think its own healthy loop died"
    rejected: [accept the late loop, give each start its own file names]
  - id: D10
    question: What happens to an earlier pid file whose loop is still running?
    answer: "Before removing it, the start stops the process it names, but only when that process is a heartbeat loop for this change request"
    by: user
    why: "Accepted recommendation: a merge run that died partway leaves its loop running, and deleting its pid file would lose the only way to find it"
    rejected: [only delete the file]
  - id: D11
    question: When does the loop check its token?
    answer: "When it starts, right after it writes heartbeat.pid, before each heartbeat, and before it writes heartbeat-failed. A loop that finds the token gone or changed exits without writing anything, and one that finds it gone right after writing heartbeat.pid deletes that file first"
    by: agent
    why: "Found while building: a check only at the start leaves a loop that passed it just before the wait gave up free to write heartbeat.pid after the wait deleted it, and to keep heartbeating"
    rejected: [check only at the start]
left_to_builder:
  - "Exact shell of the snippet and the wait for the pid file, as long as it works whether or not setsid forks"
  - "Wording of the skill's text around the snippet and of any message a person reads when the start fails, which names the pid file and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
  - "How the wait for the pid file signals a failed start, as long as a script can check it and no pid file is left behind"
  - "The token file's name and content, and how a start tells that a process is a heartbeat loop for this change request, as long as a process that is not one is never stopped"
  - "How cleanup confirms the loop is gone, as long as it is gone within 5 seconds of cleanup; a killed loop its parent has not reaped yet (a zombie) counts as gone"
---

## Why

After each merge, gf-change-merge's cleanup is meant to stop the heartbeat loop that keeps its merge lease alive. The build of run-gf-skills-on-server-changes found that the pid file can name the wrong process, so cleanup misses the loop; its merge of #30 had to work around the snippet. A loop left running keeps heartbeating a lease that cleanup released.

## Context

Step 3 of gf-change-merge starts the loop with `setsid nohup bash -c '...' >/dev/null 2>&1 &` and writes `$!` to `.goodflows/merge/<number>/heartbeat.pid`. `$!` is the pid of `setsid`. When `setsid` is a process group leader, it forks, the child runs the loop, and the parent exits. A background job is a group leader whenever the shell has job control on, as an interactive shell or `set -m` does: in a bash with `set -m` the recorded pid differs from the loop's, and without job control they match. The pid file then names a process that no longer exists: the liveness check `kill -0` fails on a healthy loop, and cleanup's `kill` misses it. The skill also allows the harness's own way to keep a background process running, which can leave `$!` naming a wrapper too. `tests/agents.rs` runs the installed snippet in the foreground with `setsid nohup ` stripped, so it never sees the fork.

## Approaches

- The loop writes its own pid (picked, D1). One line in the snippet, and the pid file names the loop whether or not `setsid` forks or a harness wraps it.
- Kill the loop's whole session group at cleanup. It needs the group id, which means recording the right pid anyway, so it adds machinery for the same result.
- Look the loop up with `pgrep` at cleanup. It is fragile, because a second merge on the same machine runs a matching loop.
