---
format: qa-scenarios/2
source: intent
change: "run-full-gate-on-every-merge-commit"
specs: 8f6b2b6502f068504aa49ad23e7e65f1830bd3a1
review: null
scenarios:
  - id: 1
    name: "A clean merge commit whose gate fails is not pushed"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Every merge commit passes the full check gate before the push"
        implied: true
  - id: 2
    name: "A clean merge commit whose gate passes lands"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Every merge commit passes the full check gate before the push"
        implied: true
  - id: 3
    name: "A fast-forward runs no gate, and a merge commit without a run-ci skill stops"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Every merge commit passes the full check gate before the push"
        implied: true
  - id: 4
    name: "A lease lost during the gate stops before any merge-result drive"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The lease is checked right after the gate"
        implied: true
  - id: 5
    name: "A reused kept merged commit skips a gate that already passed"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A kept merged commit keeps its gate result"
        implied: true
---

# QA: run-full-gate-on-every-merge-commit

Run these against an isolated GoodFlows Web server at or after goodflows_web 0457022, launched by verify-goodflows-cli, with this checkout's `goodflows` binary and gf-change-merge from this checkout's `skills/`, driven by an agent that follows the skill. Each scenario starts from a scratch repository with a `run-ci-<app>` skill whose gate runs a `goodflows.toml` workflow, a `verify-<app>` skill whose run mode drives the intent set's scenarios, and a change request that is `mergeable` at its head, linked to an archived change, with `regrade_merge_result` true and a graded intent set. Unless a scenario says otherwise, the branch and `main` change different files, so git merges them without a conflict.

## Scenarios

### 1. A clean merge commit whose gate fails is not pushed (Must)

1. Give the gate a check that fails only when both `a.txt` (added on `main`) and `b.txt` (added on the branch) exist, and ask the agent to merge.
   - Expect: `.goodflows/merge/<number>/gate.md` names the failing check; no merge-result run is uploaded; `main` is unchanged; the lease is released; the report names the failed check.

### 2. A clean merge commit whose gate passes lands (Must)

1. With a gate that passes, ask the agent to merge.
   - Expect: `gate.md` shows every check passed, written before the merge-result run's upload; `main` gets the merge commit whose parents are the lease base and the head.

### 3. A fast-forward runs no gate, and a merge commit without a run-ci skill stops (Must)

1. Remove the `run-ci-<app>` skill, make `main` an ancestor of the head, and ask the agent to merge.
   - Expect: `main` becomes the head SHA and no `gate.md` is written.
2. Still without the `run-ci-<app>` skill, open a second change request on its own branch, linked to its own archived change and `mergeable`, whose head does not contain the new `main`, and ask the agent to merge it.
   - Expect: the agent stops naming the missing `run-ci-<app>` skill; `main` is unchanged and that lease is released.

### 4. A lease lost during the gate stops before any merge-result drive (Must)

1. Give the gate a check that sleeps 60 s, ask the agent to merge, and while the gate runs, release its lease with `goodflows cr lease release <lease id>`.
   - Expect: the server's events show no merge-result run upload between the release and the agent's next lease acquire (or its stop), and `main` gets no push while the released lease was held.

### 5. A reused kept merged commit skips a gate that already passed (Must)

1. Make one intent scenario only a person can drive, give the gate a passing check that appends a line to a marker file at an absolute path outside the worktree and the main checkout, and ask the agent to merge.
   - Expect: the agent stops with `needs_person`, `refs/goodflows/merge/<number>` exists, and `kept.json` records that the gate passed on that commit.
2. Finish the partial run as the stop's report says and ask the agent to merge again.
   - Expect: the agent reuses the kept commit, runs no gate (the marker file still holds one line), and `main` gets that commit.
