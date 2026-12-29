---
format: goodflows-verification/1
change: fix-merge-heartbeat-pid
base: 22b7ae6b072e85a12ed59c71c12a7d07419fd8e1
deltas:
  "change-merge": c31c2c41fed09594462dc1ed4cc9c92b4711301060f518d7fd4b2d63be7c56df
files:
  "skills/gf-change-merge/SKILL.md": f23939d1f899a97a03f9b26041f6042ff18ed1b9a8dd675124a460354825b9b5
  "tests/agents.rs": 59e4fa77d55591347f4c043296dbe46a31c4425575697a902b4af90b76a9880b
open:
  - "scenario 3 | not_verified | .goodflows/build/fix-merge-heartbeat-pid/build-1.md | not run on macOS: orb is Linux; the macos-15 CI job will run it | Recommend: none"
---

The spec check (round 3) confirmed that the retry test now waits for the loop to exit before it asserts one call. It also confirmed that each test process numbers its loops from its own pid, so parallel test runs no longer stop each other's loops. The skill's start snippet checks the token at start, after writing heartbeat.pid, before each heartbeat, before the retry and before writing heartbeat-failed.

The bars check (round 3) found that change.md differs from the approved version only by the agent decision D11. It confirmed that the new test for the token check between heartbeats fails when that check is removed, and that the no-token test skips itself when run as root.

The review check (round 3) applied gs-review's correctness and tests briefs to the test repair and found nothing.

The drift check (round 2) matched each behavior the round-1 repair added to a requirement in the change-merge delta, and found that no delta or qa-scenarios.md was edited apart from D11.

The QA check (round 2) drove all six Must scenarios against the installed skill on Linux, and each passed.

Not verified: scenario 3 (installed_gf_change_merge_records_and_stops_a_loop_the_harness_detached) has not run on macOS. It passes on Linux, but this orb is Linux and has no macOS runner, so the macos-15 CI job has to run it.
