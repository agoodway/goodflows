---
format: goodflows-verification/1
change: report-merge-conflict-resolution
base: 15a032b6ef22168c87312521c376d86cfc3b5165
deltas:
  "change-merge": d1c848f4c46fe9168c2edc9e71e017d27d6ec69e247fb709f60f94f5d22694db
  "merge-coordination": 346ed4189cff5a3b7ba20c262473ff2077ddd3eb6d5460a28fe20e12ee17d34f
files:
  "skills/gf-change-merge/SKILL.md": e61b635512553a391d0da2deb050df08b0eb65216ef1274aa7370ce5fe893175
  "src/agents_guide.md": caa5fcdd2d811d61605db171f7f5254d109ed2c3437bc23eaf212200d87b7661
  "src/change_requests/api.rs": a46b4de1f929e5aeea50e04dfcbfe96e35f0cad3ae736a039f7bbdfe4e5dcf34
  "src/change_requests/git.rs": f2cf3cc941c128ef857f269df8f0cd0dde6b223a99fd487029a73892cbb9a113
  "src/change_requests/mod.rs": b5115874671a0529ae47ca797ed5b5dd6c28436a0c9519b948d52d6e439fbd9e
  "src/output/change_requests.rs": 23879b5696ee5a43de0bdb9e7f31ae2872ba5230271a6ea31ea278dae2c246a0
  "tests/agents.rs": 2fc16bacb405b2a2d6b0982c782fade654c11495e6fa6b88ad7688397542b6d2
  "tests/change_requests.rs": 9bc8f250555044140eed90d5f93cef9d826070c404181b28765993b5d97c6fa8
open:
  - "cr lease resolution reports a conflict resolution under a lease | question | .goodflows/build/report-merge-conflict-resolution/verify-4-review.md | In a treeless clone (--filter=tree:0), a criss-cross merge (more than one merge base) fails in the scratch repository: merge-tree needs trees of the merge bases' own merge base, which the prefetch does not fetch; it exits 1, sends nothing, with no next step. Blobless clones and full clones work. Fix it in this change, after three fix rounds on this requirement? | Recommend: yes, a fourth small fix that adds a next step to that failure (fetch the history without a tree filter, then report again), no further prefetch logic"
---

## What was verified

Four verify rounds ran, each with five checks: spec, drift, bars, review and qa. Round 1 covered the whole branch. Rounds 2 to 4 covered the repairs in fix-1 to fix-3.

- spec: each requirement in both deltas was read against the code and the skill. Round 1 found that "never push while the verdict lists merge_conflict_resolved" forbade merging an approved resolution. The requirement was reworded. Round 4 found every requirement holds as written.
- drift: every user-visible behavior of the new command and the skill maps to a requirement. The refusals for a non-UTF-8 path and for a partial clone whose promisor remote cannot supply objects were added to the refusal list. Every builder edit to a delta is a by: agent decision (D9 to D12) cited on its Refs line.
- bars: the by: user decisions D1, D6 and D8 are unedited and followed. Every refusal names the fault and a next step. The determinism test covers repository config, info/attributes, core.bigFileThreshold, GIT_CONFIG_PARAMETERS and GIT_DIFF_OPTS. The partial-clone test checks the fetched objects.
- review: probes of patch_id determinism under repository config, attributes and environment, the error mapping, and the skill's lease handling. Round 4 compared full, blobless and treeless clones for renames, directory renames, criss-cross merges and plain conflicts. All matched the full clone except a treeless criss-cross merge, which fails with no next step. That case is the open question.
- qa: all 8 scenarios ran against an isolated goodflows_web at 0457022 with a disposable key. Round 1 failed scenario 3 (raw 404 from an old server) and scenario 6 (an approved resolution never merged). Round 2 passed all 8. Rounds 3 and 4 re-drove scenarios 1 and 2, including from blobless clones, and both passed with patch_id c6d916c1.

## Not verified

- Scenarios 3 to 8 were not re-run in rounds 3 and 4 (not_run). They passed in round 2 (.verify/goodflows-cli/20261206T172308Z-164f052), and fix-2 and fix-3 do not touch their code.
- Windows was not run. Git for Windows maps /dev/null to nul in --output, config and attributes files, and nobody had a Windows machine to check it.
- A treeless clone with a criss-cross history fails to report. This is the open question above.

## Known main breakage

The full gate at close passed fmt, clippy and doc. Nextest ran 1053 tests and 1052 passed. The one failure is tests/agents.rs::no_change_request_skill_asks_before_commit_push_open_or_ready. It flags the sentence "ask the person whether to reuse the kept commit or start over" in skills/gf-change-merge/SKILL.md, which is on the base already. It is being fixed on main separately.
