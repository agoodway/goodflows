---
format: goodflows-verification/1
change: sync-changes-with-server
base: 6cfed8ec6a5b3e7aabbc03a618aa90397060627e
deltas:
  "change-requests": eaacca857719e75a9170bc8cf0171227c93347eed8ef4c7a3d8d52abe909e200
  "change-validation": b55ac4dde6ef2d0382879018a327f5f0b18e141d40569925861233741867601b
  "goodflows-changes": cdf168c2492a13862e64d2ce6bcee3e5b99b5b4ba7be1e7a63f396debb8954e9
  "stored-changes": 8b1fe12efed271dd1e3fd22650ca4f16af5b5941c49e8c17d6fac2282ee3ddd3
files:
  "README.md": b4018f9c119b69a900a834b327b10fdfe4299313b3e3b66520f61bd44b3be750
  "src/agents_guide.md": 82514a26680f9a527f8fcde6434d2ad0d21fd70ee4acf6953e062e77eda9c598
  "src/change_requests/changes.rs": 87cff0515d593b1cc2dbe127ad25cca29af498196f1931a8d43468668e1cb813
  "src/change_requests/merge.rs": 1de14b898a877832ff8ef7c220cb0bd472b753295a3b87af7285f1dc770f4a80
  "src/change_requests/mod.rs": 57c25059cd2e268b9bbb33f6e286948428d2d43db39b06f99391ac458846c118
  "src/change_requests/stored.rs": f4e3dd2e92ff93fd6c4a05957f91e9aa57e2a7a95e6b66a39331d2580abda220
  "src/change_requests/sync.rs": e7fa55f2b165c7047dc41664cedbe99c29f89b12d5c96bf80e1397e8cac80526
  "src/main.rs": 885cf84788b5b81ad9fb7100fa62c17fa85faaca38829a6ca74341bb19faac58
  "src/output.rs": 8c9af403705024f12cebbfacf88dfecf6903e4678e4c9ce4421aceea622c09e9
  "src/output/change_requests.rs": 258a5cd2cc39264913e38e2ca44fd5a030973970e4689d81e4ea3da39ff1ea02
  "src/retention.rs": 3728e660abd3c85f2aaa077b85b8a5d171e424064ac2693477a9bd799cb16967
  "tests/change_requests.rs": 5774b79431dade9d9208f91cc8058288612de9882f8c6f9c0e4b672cd3100ea5
  "tests/schema.rs": a7eb3ed6761f2ddc14931b9927e71eacd53b735819221c5d4e25801d4c79ce29
  "tests/stored_changes.rs": 16adf5e4fb7b47220fd275f21963151cc17a4615e2e51ee06660d6d898d5e783
open:
  - "scenario 6.5 | not_verified | .goodflows/build/sync-changes-with-server/verify-qa-3.md | The verify helper always sets the API key and archive --local takes no --config, so the skill cannot drive 6.5 with the key unset; run by hand it exited 0, sent no request and archived"
  - "A sync record names the version a local copy came from | question | .goodflows/build/sync-changes-with-server/verify-qa-3.md | D28 as edited uses another branch's record when its commit is an ancestor of HEAD, but that commit is HEAD before the synced files are committed, so a branch made earlier at that commit holding an older copy passes the check; push then sends the old files with the latest base_version and the server stores them over newer work (A1). QA 4.7 reproduced it (version 10 replaced by version 9's text) and 4.8 then fails; build-4's tests dodge it with an empty commit. Detached HEADs also all count as the same branch. Which rule? | Recommend: the record keeps the time it was written; on another branch it counts only when HEAD is a named branch whose reflog shows it was created after the record was written, from a commit the record's commit is an ancestor of (or equal to); otherwise push and pull match as D1 does. A detached HEAD never counts as the record's branch. Drop the empty commits so the tests follow 4.7 as written"
---

# Verification of sync-changes-with-server

This file records what each verifier checked on branch `sync-changes-with-server`. The base is 6cfed8e. The scope is that diff plus the new `src/change_requests/merge.rs` and `src/change_requests/sync.rs`. The reports are in `.goodflows/build/sync-changes-with-server/`.

## Round 1

- verify-spec-1 read every ADDED and MODIFIED requirement of the four deltas against the code. It also checked the goodflows_web contract at c1f60c3 and timed `change status` over 50 changes against a local goodflows_web (median 0.20 s, under the 2 s bar). It found two warnings on the status requirement. Status showed fields the server left out as "unassigned" or "not validated" instead of "not reported", and it reported a version-0 copy with files as `diverged`.
- verify-drift-1 compared the code with change.md, the deltas and the durable specs. It found nine rows. Pull could record a newer version number over an older version's files, which breaks anti-goal A1. Pull read a missing `files` list as an empty version. A merged push had no `artifacts`. The `--json` fields `change_list.state` and `change_show.latest` were unstated, and so were status's 404 probe and the handling of an unreadable sync record.
- verify-bars-1 checked each decision, goal, non-goal and anti-goal, and each bar the change left to the builder. It found test gaps for the D4 and D13 merge cases, a lost base below the latest version, `change new` under the lock, push with no matching version, and pull on another branch. It also reproduced the "not reported" bug against a hand-run server.
- verify-qa-1 drove scenarios 1 to 9 with verify-goodflows-cli against goodflows_web c1f60c3 running locally on 127.0.0.1:4400 with a disposable key. It never used the production server. Scenarios 1, 2, 3, 4, 7 and 9 passed. Steps 5.5, 6.2 and 8.1 failed because the scenario text disagrees with the change, and each is now a question in the open list. It also found leftover lock files and a pull that rewrote a matching artifact.
- gs-review-1 ran the Correctness, Security, Architecture, Tests, QA execution and Fresh Eyes roles. Its verdict was "Don't ship" because of the pull version race. It confirmed three findings: the race, the "not reported" text, and a pull of a synced copy that rewrote every file. The second opinion came from a generic subagent, because no model from another vendor was reachable.
- fix-1 fixed all 15 rows of findings-1. It changed the code for the pull race, status's missing fields, no-op pulls, missing files lists, artifacts on a merged push, lock files and hard-linked kept files. It added tests for each gap, and it edited the spec for D33, D34 and D35. Each new test was shown to fail with its fix broken on purpose.

## Round 2

- verify-repair-2 confirmed all 15 fixes against the code and the deltas. It found that no fix broke another requirement. It raised three suggestions: a doc comment attached to the wrong function, and no tests yet for D35 (a broken sync record) or D34 (status's 404 probe).
- gs-review-2 ran Correctness and Security on the round-1 fixes: the pull numbering, lock removal with its inode check, hard links and rollback, status text against JSON, the files-list refusal and the upload counts. It found nothing.
- verify-qa-2 drove scenarios 1, 4, 5, 6 and 7 again against goodflows_web c1f60c3 running locally, not production. Scenarios 1, 4 and 7 passed. Steps 5.5 and 6.2 failed only on the held questions. Hand checks confirmed that a second pull writes nothing, that status prints "not reported", that no lock files remain, that kept artifacts keep their inode, and that a conflicted push reports its uploads.
- fix-2 fixed the three rows of findings-2. It moved the doc comment back to `linked` and added tests for D35 and D34. The code already did both, and each test was shown to fail when the behavior was broken.

## Round 3

- tbrewer answered the 11 open items. The build wrote the answers into change.md, the stored-changes delta and qa-scenarios.md, and tbrewer approved the change again. fix-3 deleted the unit test `a_record_round_trips_and_a_second_lock_is_refused`, as answer 10 asked. Integration tests in `tests/stored_changes.rs` still cover the record round trip and the lock.
- build-4 built D28 as edited and D36. A sync record now stores HEAD's commit, and push and pull use another branch's record when that commit is an ancestor of HEAD. D39 says how a missing or unknown commit counts. Status ignores any record push and pull would ignore. The D22, D37 and D38 values already matched the code, and fix-4 added assertions for them to existing tests.
- verify-repair-3, gs-review-3 and verify-qa-3 each found the same problem with D28 as edited. A pull leaves its files uncommitted, so the record's commit holds the older copy. A branch at or after that commit then uses the record and can push the older copy over newer work, which breaks anti-goal A1. verify-qa-3 drove goodflows_web c1f60c3 locally, not production, and QA 4.7 and 4.8 failed there: version 11 replaced version 10 with version 9's text. build-4's two D28 tests avoid the case with an empty commit after `git branch old`. This rule is held for tbrewer in the open list.
- Every other scenario passed in verify-qa-3. Scenario 6.5 is still not verified through the skill. It passes when run by hand.

## Close

`goodflows change validate sync-changes-with-server` passed with one warning about 24 requirements. The full check gate (fmt, clippy, test and doc) passed locally with reporting credentials unset, so nothing was uploaded.

## Not verified

- Scenario 6.5: the verify helper always sets the API key, and `change archive --local` takes no `--config`, so the skill cannot drive this step with the key unset. Run by hand with the key unset and an empty HOME, it exited 0, sent no request and archived the change.
