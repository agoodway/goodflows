## ADDED Requirements

### Requirement: Every merge commit passes the full check gate before the push
Refs: D1, D2, D3, D6, D9, D11, G1, A1
Outside local mode, whenever the merged commit is a merge commit rather than the head SHA, gf-change-merge SHALL run the repository's full check gate on it through its `run-ci-<app>` skill, unless "A kept merged commit keeps its gate result" lets it skip the gate, before any merge-result drive and before the push, with or without a conflict resolution, and SHALL add no upload of the gate's runs beyond what `run-ci-<app>` does. A failed check, a blocked gate, or a missing `run-ci-<app>` skill SHALL release the lease and stop the merge with the target unchanged, and the report SHALL name the failed check or the missing skill; for a failed check it SHALL say to check whether the target's own CI already fails it. A failing check SHALL never be rerun or skipped to get a pass. A fast-forward SHALL run no gate.

### Requirement: The lease is checked right after the gate
Refs: D4, D7, D12, D13, A2
After the gate returns, or is skipped for a reused kept merged commit, and before any merge-result drive, gf-change-merge SHALL check the heartbeat loop and heartbeat the lease once itself, retrying once after 5 s only a heartbeat that failed with no answer from the server; a dead loop, a `heartbeat-failed` file, a heartbeat the server refused, or a second failure with no answer SHALL be handled as a lost lease, a failure naming `needs_review` as the needs_review stop, and no merge-result run SHALL be driven or uploaded on that lease.

### Requirement: A kept merged commit keeps its gate result
Refs: D5, D8
When gf-change-merge keeps a merged commit whose gate passed, `kept.json` SHALL record that the gate passed on that commit, and a later run that reuses the same kept commit with that record SHALL NOT run the gate again. The record is optional: a `kept.json` without it SHALL NOT be treated as an older `kept.json` shape, and every rewrite of `kept.json` for the same merged commit SHALL keep an existing record.

## REMOVED Requirements

### Requirement: A resolved merge passes the full check gate before the push
Refs: D1
**Reason**: "Every merge commit passes the full check gate before the push" covers resolved merges and every other merge commit.
