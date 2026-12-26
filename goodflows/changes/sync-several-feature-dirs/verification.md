---
format: goodflows-verification/1
change: sync-several-feature-dirs
base: ad99ddc4ef3afb6fca13655e7b185b0ae4b03866
deltas:
  "feature-index": ce7a9d8c8b05b139252e89b703605721266ae758324dcd730f2bbb10a19cdcef
files:
  "README.md": fbccc89fde16fbe230d326c14ece836a3d9125e46e1b672f3a8d6faba3de0ff9
  "src/change_requests/mod.rs": fcc763d48528c05e5eda42c4b8537f01e53135ae4feedf1fe33564b2f8eef9df
  "src/main.rs": bb314dbd9d0df2087f7b6a42ccb9f2b92b6106c7b560ba718c30c51b59adc4d2
  "src/schema.rs": 3e400f8158f330ced4e7a88bfe76e3e36c2804533498b211cc62abf343e98ff4
  "tests/change_requests.rs": 0fb555767c077da729e29e43a3a4051cc1a8a5c75c993a1abd01fd2e171effcc
open:
  - ".verify run folder not uploadable | not_verified | .goodflows/build/sync-several-feature-dirs/verify-qa-1.md | verify-goodflows-cli has no run mode that writes a verify-run-notes/1 run.md and a scenarios.md copy, so goodflows cr validate refuses the run folder (all Must scenarios passed when driven) | Recommend: add a scenario-set run mode to verify-goodflows-cli"
---

# Verification of sync-several-feature-dirs

Three verify rounds ran against base ad99ddc. The full check gate (fmt, clippy, test, doc) passed before this record was written.

## What each verifier checked

- Spec (rounds 1 to 3) traced each requirement in the feature-index delta to the code and its tests. Round 3 checked the fix-2 repairs: the directory and file problems now name a next step, sync checks problems before it needs the API key, and the no-paths problem appears only when every directory could be read. It found no rows.
- Drift (rounds 1 to 3) matched every behavior the code added to a requirement in the delta. Round 1 asked that the text say a repeated directory keeps its first position, and a later fix made that change. Rounds 2 and 3 confirmed that change.md differs from change-approved.md only by the agent decisions D5, D6 and D7, and that qa-scenarios.md is unchanged.
- Bars (rounds 1 to 3) checked the decisions, the error bar and the test bar. Round 3 ran five mutations in a copy of the tree with rebuilt test binaries, and a features test caught each one. Round 2's mutation result was invalid because its test binaries pointed at the original tree, and round 3 says so.
- Review (gs-review in round 1, verify-review in rounds 2 and 3) looked for production risk. Round 1 found a blocker: an unreadable file in one directory was dropped and sync uploaded a partial index. It also found that the first unreadable directory hid every other problem. Fix 1 and fix 2 repaired both, along with the round 2 rows. Round 3 found nothing.
- QA (round 1) drove the four scenarios against an isolated goodflows_web server. The three Must scenarios and the Should scenario passed, and the server log shows a POST only for the two syncs that were meant to succeed.

## Not verified

- The QA run folder could not be uploaded. `goodflows cr validate` refuses `.verify/goodflows-cli/20261226T215650Z-4129461` because it has no `scenarios.md` copy and its `run.md` has no verify-run-notes/1 front matter. verify-goodflows-cli has no run mode that writes either one. Every Must scenario passed when driven. The fix belongs to a person: add a scenario-set run mode to verify-goodflows-cli.
