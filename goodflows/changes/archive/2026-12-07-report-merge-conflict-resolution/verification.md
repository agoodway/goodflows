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
  "src/change_requests/git.rs": 0abbe03189203e12ddb722d2b5a932598a418128883a62f68472b8c96fc5a817
  "src/change_requests/mod.rs": b5115874671a0529ae47ca797ed5b5dd6c28436a0c9519b948d52d6e439fbd9e
  "src/output/change_requests.rs": 23879b5696ee5a43de0bdb9e7f31ae2872ba5230271a6ea31ea278dae2c246a0
  "tests/agents.rs": 2fc16bacb405b2a2d6b0982c782fade654c11495e6fa6b88ad7688397542b6d2
  "tests/change_requests.rs": 1bbafc78f1027191285c916361b0714de5532a5a6a8e2b8d48a30bda18733b83
open: []
---

## What was verified

Five verify rounds ran, each with five checks: spec, drift, bars, review and qa. Round 1 covered the whole branch. Rounds 2 to 5 covered the repairs in fix-1 to fix-4. Fix-5 came from round 5's review row and changed only the wording of one error message and its test assertion.

- spec: each requirement in both deltas was read against the code and the skill. Round 1 found that "never push while the verdict lists merge_conflict_resolved" forbade merging an approved resolution. The requirement was reworded. In rounds 4 and 5, every requirement held as written.
- drift: every user-visible behavior of the new command and the skill maps to a requirement. The refusals for a non-UTF-8 path and for a partial clone whose promisor remote cannot supply objects were added to the refusal list. Every builder edit to a delta is a by: agent decision (D9 to D12) cited on its Refs line.
- bars: the by: user decisions D1, D6 and D8 are unedited and followed. Every refusal names the fault and a next step. The determinism test covers repository config, info/attributes, core.bigFileThreshold, GIT_CONFIG_PARAMETERS and GIT_DIFF_OPTS. The partial-clone test checks the fetched objects. The treeless criss-cross test fails if the next step is removed or if any request is sent.
- review: probes of patch_id determinism under repository config, attributes and environment, the error mapping, and the skill's lease handling. Round 4 compared full, blobless and treeless clones. Every case matched the full clone except a treeless criss-cross merge, which failed with no next step. Round 5 found that the first next step, written in words, worked only as an explicit refetch. A plain `git fetch` keeps the clone's tree:0 filter and fails again.
- qa: all 8 scenarios ran against an isolated goodflows_web at 0457022 with a disposable key. Round 1 failed scenario 3 (raw 404 from an old server) and scenario 6 (an approved resolution never merged). Round 2 passed all 8. Rounds 3 and 4 re-drove scenarios 1 and 2, including from blobless clones. Both passed with patch_id c6d916c1.

## The treeless question

A merge with more than one merge base cannot be reported from a treeless clone (`--filter=tree:0`). merge-tree needs trees that the prefetch does not fetch. tbrewer answered the held question: add a next step to that failure and no new prefetch logic. Fix-4 added the next step and fix-5 made it a command. When merge-tree fails in a partial clone, the command still exits 1 and sends nothing, and the message now ends with "run git fetch --refetch --filter=blob:none <remote>, then report again", where <remote> is the promisor remote it found. A full clone gets the old message. A manual probe ran that fetch in a treeless clone. The report then computed the resolution and got as far as the network.

## Not verified

- Scenarios 3 to 8 were not re-run after round 2 (not_run). They passed in round 2 (.verify/goodflows-cli/20261206T172308Z-164f052), and later fixes do not touch their code. Scenarios 1 and 2 were not re-run after round 4 (not_run), because fix-4 and fix-5 change only an error message on a failure path.
- Fix-5 had no verify round of its own. Its change is the message text round 5 asked for, covered by the updated test assertion and a manual probe.
- The treeless check ran against a local mock, not the isolated server.
- Windows was not run. Git for Windows maps /dev/null to nul in --output, config and attributes files, and nobody had a Windows machine to check it.

## Known main breakage

The full gate at close passed fmt, clippy and doc. Nextest ran 1054 tests and 1053 passed. The one failure is tests/agents.rs::no_change_request_skill_asks_before_commit_push_open_or_ready. It flags the sentence "ask the person whether to reuse the kept commit or start over" in skills/gf-change-merge/SKILL.md, which is already on base 15a032b. Main fixes it at 19ba0fd, and this branch is rebased onto main next.
