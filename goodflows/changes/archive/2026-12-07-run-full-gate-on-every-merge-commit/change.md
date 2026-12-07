---
format: goodflows-change/1
id: run-full-gate-on-every-merge-commit
status: archived
size: small
door: two_way
capabilities: [change-merge]
depends_on: []
goals:
  - {id: G1, text: "No merge commit gf-change-merge builds reaches the target without passing the repository's full check gate, whether or not it resolved a conflict"}
non_goals:
  - {id: N1, text: "Any CLI flag, server API field or verdict rule"}
  - {id: N3, text: "Changing local mode, which already runs the full gate on every merge"}
anti_goals:
  - {id: A1, text: "A merge commit pushed to the target with no passing full check gate on that exact commit"}
  - {id: A2, text: "A merge-result drive or upload made on a lease that was lost during the gate"}
decisions:
  - id: D1
    question: Which merged commits get the full check gate in server mode?
    answer: "Every merge commit gf-change-merge builds (the merged commit is not the head SHA), with or without a conflict resolution, run through the repository's run-ci-<app> skill before any merge-result drive and before the push. A fast-forward runs no gate"
    by: user
    why: "Accepted recommendation: the gate on the merged commit would have caught CR #21 (see Why)"
    rejected: [gate only after a resolution (today), gate on fast-forwards too]
  - id: D2
    question: What does a gate failure on a merge commit without a resolution do?
    answer: "A stop: cleanup releases the lease, the target stays unchanged, and the remedy is today's conflict-stop remedy, where a person decides whether to merge the target into the branch and push it"
    by: user
    why: "Accepted recommendation: the failure is in how the branch combines with the target, which only a new head on the branch can fix"
    rejected: []
  - id: D3
    question: What happens when the repository has no run-ci-<app> skill and the merge makes a merge commit?
    answer: "A stop before the push, as after a resolution: cleanup, target unchanged, and the report names the missing skill and says the create-ci-skill skill writes one. A fast-forward still merges without one"
    by: user
    why: "tbrewer: \"3: stop when there's no run-ci skill.\" Nothing lands on the target ungated"
    rejected: [warn and go on without the gate]
  - id: D4
    question: When is the lease checked around the gate?
    answer: "Right after the gate returns and before any merge-result drive: a dead heartbeat loop or a heartbeat-failed file is a lost lease, handled as the heartbeat rule says (restart, or the needs_review stop)"
    by: user
    why: "Accepted recommendation: a long gate is where a lease is most likely to lapse, and CR #21's open item 1 accepted that a lost lease there still cost a merge-result drive and upload"
    rejected: [check only after the drives (today)]
  - id: D5
    question: Does a later run that reuses a kept merged commit run the gate again?
    answer: "No. kept.json records that the gate passed on that merged commit; a run that reuses the same kept commit with that record skips the gate, and one without it runs the gate"
    by: user
    why: "Accepted recommendation: the gate's result depends only on the commit, and a kept commit is kept to save work for the person's merge-result drive"
    rejected: [run the gate again on every reuse]
  - id: D7
    question: How does the check after the gate find a lease lost during the gate, when the heartbeat loop only notices at its next tick (a third of the TTL, 200 s at the default 10m)?
    answer: "Besides checking the loop, gf-change-merge sends one goodflows cr lease heartbeat itself, as step 6 does before the push. A failure with no answer from the server is retried once after 5 s, as the loop does"
    by: agent
    why: "Found by the review check: the loop check alone cannot see a loss newer than its last tick, so a drive and its upload would still run on a lost lease (A2). The extra heartbeat also gives the drives a full TTL"
    rejected: [the loop check alone, with A2 narrowed to losses the loop already saw]
  - id: D8
    question: What does a kept.json without the gate record mean, such as one the released skill wrote?
    answer: "It is still the current shape: the run reuses the kept commit and runs the gate, and never asks the person because the record is missing. Any rewrite of kept.json for the same merged commit keeps an existing gate record; a different merged commit drops it"
    by: agent
    why: "Found by the review check: treating the missing record as an older shape would send every kept.json the released skill wrote to the reuse-or-start-over question"
    rejected: [treat a kept.json without the record as an older shape]
  - id: D9
    question: On a reused kept resolved commit whose gate passed, who runs the workflows a merge_result_workflow_missing reason names?
    answer: "Skipping the gate skips only the full check gate. The workflows a merge_result_workflow_missing reason names on that commit still run through run-ci-<app>, as after a resolution today"
    by: agent
    why: "Found by the builder check: the server keys those runs on the commit, and a run skipped with the gate would leave the reason listed and the kept merge unable to land"
    rejected: [skip them with the gate]
  - id: D10
    question: Does the gate have a time limit while it holds the merge slot, and what does a restart after a passed gate cost?
    answer: "No limit beyond what run-ci-<app> and its checks set; the heartbeat loop keeps the lease for as long as the gate runs. A restart builds a new merge commit, which runs the gate again; only a kept commit reuses a pass"
    by: agent
    why: "Found by the builder check: a fixed limit would stop slow suites the repository considers healthy; other change requests already wait on slot_taken up to the holder's expiry"
    rejected: [a fixed gate timeout, reusing a pass on a rebuilt merge commit with the same tree]
  - id: D12
    question: Which failures of the heartbeat right after the gate get the one retry?
    answer: "Only a failure with no answer from the server, such as a timeout or a lost connection, is sent again after 5 s. A heartbeat the server refused is a lost lease at once, and one naming needs_review is the needs_review stop, with no retry"
    by: agent
    why: "Found while building: the requirement said a heartbeat that fails again after one retry, which read as retrying every failure; D7 retries only a failure with no answer, and retrying a needs_review refusal would only return lease_not_active and hide why the server released the lease"
    rejected: [retry every failure once, as the loop does for failures other than needs_review]
  - id: D13
    question: Is the lease checked before the drives when a reused kept merged commit skips the gate?
    answer: "Yes. The same check runs whether the gate ran or was skipped: the loop, one heartbeat, and the same handling of a lost lease or needs_review"
    by: agent
    why: "Found while building: the requirement said only after the gate returns, so it said nothing of a skipped gate, where a lease lost while waiting would still reach the drives and their uploads (A2)"
    rejected: [check the lease only after a gate that ran]
  - id: D6
    question: Does the skill upload the gate's runs, or does the server learn of them some other way?
    answer: "run-ci-<app> uploads the gate's runs as the repository's [reporting] settings say; the skill adds no upload of its own"
    by: user
    why: "Accepted recommendation: the run-ci skill stays the single writer of workflow runs"
    rejected: []
  - id: D11
    question: When the target itself already fails the gate, what happens to merge commits?
    answer: "Each one stops as D2 says: no failing check is rerun or skipped, and only fast-forwards still land. The stop's report says to check whether the target's own CI already fails that check, so the fix goes to the target first"
    by: user
    why: "Accepted recommendation: tbrewer, \"Red target: yes, keep it that way.\" A merge onto a red target is never known to be safe"
    rejected: [rerun a failed check, skip checks that also fail on the target]
left_to_builder:
  - "The text of each stop's report, with the bar that it names the failed check and its log, or the missing skill, and who acts next"
  - "Where the gate step sits in step 5's text and how the resolved and unresolved paths share it, as long as the gate runs before any merge-result drive and every merge commit gets it once"
  - "Where the gate keeps its logs and its upload spool, with the bar that every log a stop's report names, and any run run-ci-<app> could not upload yet, survives cleanup's removal of <tmp> under <repo>/.goodflows/merge/<number>/"
  - "The key and shape of the gate record in kept.json, with the bar that it names the merged commit it was made on and that the current skill reads a kept.json without it (D8)"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test or a check a verify run drives"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

On 2026-12-06, CR #21's merge commit 15a032b had no conflict, passed all its merge-result scenarios, and broke main: a sentence it added and a test CR #17 added each passed alone and failed together, and nothing ran the test suite on that merge commit before the push.

## Context

gf-change-merge's step 5 runs the full gate through `run-ci-<app>` only after a resolution ("A resolved merge passes the full check gate before the push"), and checks the heartbeat loop at the start of step 5 and after the merge-result drives, but not between the gate and the drives. The server never runs CI on a merge result, and checks CI on one only for a reported resolution's required workflows (`merge_result_workflow_missing` and `merge_result_workflow_failed`); a merge commit without a resolution has no CI check on the server. `report-merge-conflict-resolution` (CR #24, merged) reshaped step 5 and is the text this change edits.

## Approaches

1. Run the gate in the skill on every merge commit (picked): skill-only, works against today's server.
2. A server rule that requires a CI run on the merge result: catches merges made outside the skill, but changes the server and the verdict, which the coordinator proposes separately.
