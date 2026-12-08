---
format: goodflows-verification/1
change: run-full-gate-on-every-merge-commit
base: 22c9bf6d5489799af048d3a94b7a43bf01acc443
deltas:
  "change-merge": 92f2bb063b46d586630ffb9ad9b1ba73df69abd0b3ff9af8cf157798f3b1d441
files:
  "skills/gf-change-merge/SKILL.md": 6bffd1542fa60782f62ec9e19a0098cff63e39b608e9aafdbd42452d8095b3af
  "tests/agents.rs": fcfe349b4a646788c126fc2947e8733a6fbb3e9c271b0e0cdfaa470141c87fe3
open: []
---

Two rounds of verification covered the whole branch and then the fix for review-1 and drift-1.

- Spec to code: each added requirement is built in skills/gf-change-merge/SKILL.md. The gate runs on every merge commit before any merge-result drive and before the push. The lease is checked after the gate, or after a skipped gate on a reused kept commit. kept.json records `gate` for the merged commit. The removed requirement's resolved-only wording is gone.
- Code to spec: round 1 found that the lease-check requirement did not cover a skipped gate (drift-1). The requirement now covers it, recorded as D13. Round 2 found no new drift.
- Decisions and bars: no by: user decision changed. D12 and D13 are by: agent "Found while building:" entries. The test `installed_gf_change_merge_gates_every_merge_commit_before_any_drive` in tests/agents.rs checks the gate path, the per-commit gate/<merged sha>/ folder and its rename rule, and the order of the skill's steps. `goodflows change validate` reports 0 errors and one existing warning, that D10 is cited by no requirement.
- Production risk: round 1 found that gate/ was never emptied between gate runs (review-1). Each merge commit now writes to gate/<merged sha>/, and an earlier folder for the same commit is renamed to <sha>.<n>/. Lease handling, kept.json compatibility and local mode are unchanged.
- QA: verify-goodflows-cli drove all five scenarios against an isolated goodflows_web in round 1 (.verify/goodflows-cli/20261207T181033Z-a26d0db), and all passed. Round 2 re-drove scenarios 1, 2 and 5 after the fix (.verify/goodflows-cli/20261207T182711Z-a26d0db), and all passed, including a rebuild of the same merge commit that renamed the earlier gate folder.
- Close: the full check gate (fmt, clippy, test, doc) passed.

Not verified: QA scenarios 3 (missing run-ci skill stop) and 4 (lease lost during the gate) were not re-driven after the fix, because the fix did not touch those paths. Both passed in round 1.
