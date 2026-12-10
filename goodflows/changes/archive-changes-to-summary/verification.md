---
format: goodflows-verification/1
change: archive-changes-to-summary
base: 7e8d7aad1911f3695e85c91ed89228156c3d7e17
deltas:
  "change-requests": 62c75465aab58868ea387c8dee56d1c0d747bba6f8c3c46ddcb40774e15080f8
  "change-validation": a1464ee7f1f202315e09662daf10cb7b8c4cc2793a7f7960fead920487dee44e
  "file-schemas": bde6eb801946391739a9a0540c59799df9679d9d1098268b41133619ec15dafc
  "goodflows-changes": 7d1d95dc11a8c1ba68b199c12b80dbab5b946f07fe63fd9403bcd549421d02ef
  "stored-changes": 2e31b4cdbacf5fd467f6b05fe4da56a778cb26f1270e3c82ec3453485eada404
files:
  "README.md": fcc7866dee221eb638cffaf827dd914490ef0a715fb840536423d1e40bd38612
  "src/agents_guide.md": 9948c77e2523a2a47f3bd64b793c15f72c93cc6ccb5c640d23df15ce0de7c554
  "src/change_requests/api.rs": 89b8417a0bc793feeb4b1a0b1ffbbcb0f2bd4fb2613f94a497594d6c315e2e11
  "src/change_requests/board.rs": a619a7f659c6b21a6f3fc82c4b54a3ad87552868be32e876876766bcd84ffca3
  "src/change_requests/changes.rs": cc0f107ddee5b4ae8c15d738fdb8128b8aad0c62a1bb4b397c91952763aa3fee
  "src/change_requests/mod.rs": 4b0679fa97b0ebe96e2b4153343aace814d99580c5ae7756859dfe17bcfda145
  "src/change_requests/stored.rs": a210b3bc73541c265abb90e39251ea2d24b218335a69a79a3157c927d08493fe
  "src/change_requests/summary.rs": d7e6fa6041997fc9b5eaeaed82f20eb0821606d6b9c6de289b143ea0a14c6297
  "src/change_requests/sync.rs": d65070a97e88574c1b2d8e1b447751799527b468a5d25b8caeaf8cf013c83658
  "src/change_requests/verify_run.rs": a99132cc522946b02b0b5e174ea8f7ea7c8036ec04017573b55edd549f1341b8
  "src/output/change_requests.rs": e33326c6685697b1371869747b5991774a3ebab21e6ced4882382b16896bbc89
  "src/schema.rs": 9da5856d34c7ba5ba3d7cfaeff34fd06e5f0cbe3babf6115db59f29b8e0d17c7
  "tests/agents.rs": 57c1bdf8c7bc498f1022161219fb12b21a820ae15a6cb7471158e114420012de
  "tests/change_requests.rs": 0b7f150372a1a1157209a10c2128ff90e872ac01c0164351701f5eb0b717eefa
  "tests/schema.rs": f546fce67c0abe2b21954660eab0970b078f7ac5b8956c04bef854c7f8bcfc6a
  "tests/stored_changes.rs": 778b18b4a7498770ec1b5e607a4b59d9f2692ab1d364b95211394cbf9e9bee00
open:
  - "change archive leaves a summary file | question | .goodflows/build/archive-changes-to-summary/build-2.md | Should archived_at keep the server's fractional seconds, or be whole UTC seconds as built? The door is one_way and this is a stored field. | Recommend: whole seconds; add \"archived_at in whole seconds, YYYY-MM-DDTHH:MM:SSZ\" to the requirement as a by: agent decision"
  - "summary title over 200 characters | question | .goodflows/build/archive-changes-to-summary/build-2.md | When the server's title would make an invalid summary (over 200 characters), archive exits 1 after the server stored the archived version, and every rerun refuses the same way. Should the summary cut the title to 200 characters instead? | Recommend: cut it to 200 characters"
---

# Verification of archive-changes-to-summary

This file records what each verifier checked on branch `archive-changes-to-summary`. The base is 7e8d7aa. The scope is that diff plus the new `src/change_requests/summary.rs`. The reports are in `.goodflows/build/archive-changes-to-summary/`.

## Round 1

- verify-spec-1 read every ADDED and MODIFIED requirement of the five deltas against the code. It found one gap: `finish_summarized` never read the change's state, so a rerun with a summary already written deleted an abandoned change's directory. The requirement and D5 say an abandoned change exits 1 and changes nothing.
- verify-drift-1 listed each behavior of the diff that a user or another system would notice and looked for the requirement that states it. It found the same abandoned-change gap.
- verify-bars-1 checked each decision, goal, non-goal and anti-goal, and each bar left to the builder. It found four rows. The refusal for a differing directory named a `change pull --force` step that pull refuses. A failed local step in server mode said "nothing was archived" although the server already held the archived version. The archive push passed a 507 and `artifact_size_mismatch` through as raw server errors instead of using push's messages. The delete refusal for a summarized change named no next step.
- verify-qa-1 drove all 8 Must scenarios with verify-goodflows-cli against goodflows_web 19854ca running locally with a disposable key. It never used the production server. The run folder is `.verify/goodflows-cli/20261210T131709Z-f4058a6/`. All 8 passed.
- gs-review-1 ran the Correctness, Tests and Fresh Eyes roles, with a generic subagent as the second opinion. Its verdict was "Fix first". verify-review-1 turned its findings into four rows. The summary wrote `id` and `project` unquoted, so an id such as `1234` read back as a number and the archive could never finish. The rollback in `land` had no test. The rerun path through `Spec::holds` was tested only for ADDED deltas. No test covered an archive push that uploads a new artifact.
- fix-1 fixed all nine rows. `finish_summarized` now refuses an abandoned change before it deletes anything. The refusals name steps that work. `archive_refusal` shares push's `storage_refusal`. The summary quotes `id` and `project`. New tests cover the rollback, REMOVED and RENAMED reruns and the artifact upload. Each new test failed with its fix broken on purpose.

## Round 2

- verify-spec-2, verify-drift-2 and verify-bars-2 checked the fix-1 repair against the deltas and decisions. No decision or delta changed. verify-spec-2 found that `land` left a partly written staged file `.<name>.<pid>` behind when its write failed.
- verify-qa-2 drove all 8 Must scenarios again against goodflows_web 19854ca with a disposable key, because the repair touched code that every scenario reads. The run folder is `.verify/goodflows-cli/20261210T133930Z-f4058a6/`. All 8 passed.
- gs-review-2 reviewed the repair and reproduced a panic: `cr validate` on a summary with `archived_at: null` exited 101 instead of listing a problem.
- fix-2 made `summary::read` report a present `archived_at: null` as a problem, and made `land` remove the staged file when its write fails. Both new tests failed with the fixes reverted.

## Round 3

- verify-spec-3, verify-drift-3 and verify-bars-3 checked the fix-2 repair. A null in any required summary field now gives exactly one problem naming that field, and a failed staged write leaves the checkout as it was. They found no rows.
- gs-review-3 reviewed the repair and tried null, empty and wrong-type values for each summary field through `cr validate` with the built binary. Every case listed a problem and none panicked. Its verdict was "Ship".

## Close

`goodflows change validate archive-changes-to-summary --local` passed. The configured production server does not serve the change routes yet, so close used `--local`. verify-qa-1 and verify-qa-2 drove the server path against goodflows_web 19854ca. The full check gate (fmt, clippy, test and doc) passed locally after fix-2, with the reporting credentials unset, so nothing was uploaded.

Two questions from held.md stay open for the person: whether `archived_at` keeps the server's fractional seconds, and whether a title over 200 characters is cut. The change is not archived until both are answered.

## Not verified

None. No check reported not_verified. The QA scenarios were not driven again after fix-2, which changed only how the summary checker treats a null `archived_at` and the removal of a staged file after a failed write. Unit and integration tests cover both, and gs-review-3 drove the null cases with the built binary.
