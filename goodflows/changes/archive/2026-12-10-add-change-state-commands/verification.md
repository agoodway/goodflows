---
format: goodflows-verification/1
change: add-change-state-commands
base: 0cbebea9b910242970ad0fc8b7412d4c85b37133
deltas:
  "change-requests": 079dbcff1630e8830252fcec6ca7ca059085fa46416cb5da2bc84d7e068b9e03
  "change-validation": 693be80e1bc1bfa1843298ab65aa0556f7aa72123abf699668c037ab18346928
  "goodflows-changes": 6c9dd65281a9627496a0086865da69761622a29a8c24585863829bac629cf1d7
  "qa-scenario-sets": 896aa3f8feafe51e21b141f43b105ba066879902ebc2273f44249a1f7539ef81
  "stored-changes": 613a24c456c814e2f5c9edb48d5e3681bd3e5b493b5d8edabeea35071e2c7d81
files:
  ".agents/skills/verify-goodflows-cli/features/README.md": 294fcc4f51d5f830d00e74bdc14a4c4b962a143a6da5b16353a8a824b1ff160f
  ".agents/skills/verify-goodflows-cli/features/change-board.md": 4b0afc1c07c02c6dff95de0f1aaff42a18c867b1cf8a8768efcbfbfe62c344b1
  ".agents/skills/verify-goodflows-cli/features/stored-changes.md": cc1a6bf1d90fd79d41926dbe04804f6a078a606c1844b99e7706696c89384999
  "Cargo.lock": 650a4511f43d240a15b7e52773905707935480ca5bf3ffbd65a028ea5737fa0f
  "Cargo.toml": d63235ce07e9af5b644ee1399a8979cca1862948ad03691749aa96cb5178e2a6
  "README.md": 5f3fdebf9fd994e00c65a771d2bf15724a6238ce004d44fe836f302b0199227c
  "src/agents_guide.md": ba7701372e76771e313cc5709f67734af0182fd27d39307aa4e46dbf9fa135e3
  "src/change_requests/board.rs": 1d4de05010d25fa9286c2d6e3ef0fb39dedf81181b8e676e50b407e659f2c3d2
  "src/change_requests/changes.rs": fa6fe426e6815ecb9629e68cdea01313212bd16aa09690a2ec5bba940492d31c
  "src/change_requests/git.rs": 3074dda5a5c705cf9d0816564f0bb27aa8c826878089a09346f358419fa7e7bc
  "src/change_requests/mod.rs": e29c520f9eaef8723a0ba1ba35838055fe4d7ae3d9fee91a1d5f6a9bad47389c
  "src/change_requests/stored.rs": 84460929665e63bafe70dbd3003d94931fe45a2c0ac04f51970a244545afe0fe
  "src/main.rs": a3f992d9e0935ea87a5a87d9ab38bfa9c684929920b3ab66740a61dbe82bd0a2
  "src/output.rs": b8e171b227dbfb41449a708dd9dc71617c8f03feabcd5905ba9685b43f20692a
  "src/output/change_requests.rs": 498edc307794acd01d73c7c9c0515bc15667d682f12c6150efc50fe0107f23b8
  "tests/change_requests.rs": 0bbbaff9c9a388179daee8b3b3888d3b353afbae6981977a5fc18db9b4ca0737
  "tests/schema.rs": 1200478ca318b020758d77785415671a9d0a036dfc6ed21266cf180e72be4635
  "tests/stored_changes.rs": e72d4b86658c54fba85e1014c16a2cc3c1aeb55ce060694e09a3b973e9b4a78c
open: []
---

# Verification of add-change-state-commands

This file records what each verifier checked on branch `add-change-state-commands`. The base is 0cbebea. The scope is that diff plus the new `src/change_requests/board.rs` and `.agents/skills/verify-goodflows-cli/features/change-board.md`. The reports are in `.goodflows/build/add-change-state-commands/`.

## Round 1

- verify-spec-1 read every ADDED and MODIFIED requirement of the five deltas against the code. Every requirement was built as written. It raised one suggestion: when `change_approval.recorded` was false with a reason the CLI did not know, the text gave no next step, and the known hints printed a literal `<id>`.
- verify-drift-1 listed each behavior of the diff that a user or another system would notice and looked for the requirement that states it. It found four rows. A 401, 403, 404 or 500 from the validate route stops the whole `change validate` run. The validate requirement did not name the conflict-marker check that validate runs. The specs snapshot skips spec paths whose capability name `change validate` rejects. `--no-fetch` with `--local` exits 2. Three of these were held as questions for the person, and the conflict-marker one was a spec fix for the builder.
- verify-bars-1 checked each decision, goal, non-goal and anti-goal, and each bar the change left to the builder. Every Must scenario has an integration test that a wrong implementation would fail. It found that the escaping tests fed only ESC, so a renderer that left C1 characters or tag names raw would pass. It also found that the `change specs push` error for a non-UTF-8 or NUL spec file gives `--no-fetch` advice that is untrue for `specs push` itself. That one was held with the specs push question.
- verify-qa-1 drove all 10 Must scenarios with verify-goodflows-cli against goodflows_web c8a39a7 running locally with a disposable key. It never used the production server. The run folder is `.verify/goodflows-cli/20261210T011435Z-a59287d/`. Scenarios 1 to 6, 8 and 9 passed. Scenario 9 validated 50 changes in a median of 1.19 s, under the 15 s bar. Scenario 7 failed at step 2: the server recorded the change approval, but `cr scenarios list` marks a version approved only when `scenarios.require_approved_intent` is true, and the scenario does not set it. Scenario 10 failed at step 2: the step removes `[reporting]` from `goodflows.toml` after `change verified`, so the archive refuses the edited file. That check predates this change. Both failures come from the scenario text, and each was held as a question.
- gs-review-1 ran the Correctness, Security, Architecture, Tests, QA execution and Fresh Eyes roles. Its verdict was "Fix first" with no blocker. verify-review-1 checked its six candidates against the checkout and goodflows_web c8a39a7: three confirmed, one plausible and two refuted. The confirmed ones were a 5xx other than 503 from the validate route dropping every other change's result, a 422 key such as `files.qa-scenarios.md.change` becoming a `path` that names no file, and no tests for the `state_derived` and `change_request_active` move refusals. The 5xx handling and the plausible specs upload race change a contract, so they were held as questions.
- fix-1 fixed the five rows of findings-1. It added a default next step for an unknown approval reason and dropped the `<id>` placeholder. It added D34 and named the conflict-marker check in the validate requirement. It made the escaping tests feed U+009B and U+0085 next to ESC and check tag names. It matched 422 keys against the paths that were sent. It added tests for the two move refusals. The spec-1 and review-2 tests were shown to fail with the fix broken on purpose.

## Round 2

- verify-repair-2 confirmed the five fixes against the code and the deltas. No user decision changed: change.md adds only D31 to D34, all `by: agent`. It found that no test ran server-mode `change validate` on a change with conflict markers.
- fix-2 added that test. It runs `change validate` without `--local` on a clean change and one with conflict markers, and checks exit 1, the error, one POST for the clean change only, and that the clean change's result is kept. The code already did this. The test failed both when the conflict-marker check was disabled and when the error stopped the whole run.

## Round 3: the person's answers

tbrewer answered all eight held questions: "Yes to all: 1-8 on add-change-state-commands ... ship both". Each answer accepts the recommendation of the question it names, and held.md is now empty.

- fix-3 applied the eight answers. It added D35 to D39, all `by: user`, and cited each on the `Refs:` line of the requirement it changed. In `change validate`, any 5xx for one change now reports that change as not validated, names `--local` and keeps the other results, while 401, 403 and 404 stop the command with exit 1. The requirement, D28 and the agents guide say so. The non-UTF-8 or NUL spec-file error from `change specs push` now says to fix the file on the default branch, and validate, move and archive keep the `--no-fetch` advice. It edited step 2 of scenario 7 to set `scenarios.require_approved_intent` to true as setup, and step 2 of scenario 10 to remove `[reporting]` before `change verified` runs. The new tests for the 5xx handling and the specs push message failed before the code change.
- verify-repair-3 checked the repair against the answers, in both directions between spec and code, and against the bars. No `by: user` decision, goal or anti-goal changed apart from the new D35 to D39. It found no rows.
- verify-qa-3 drove scenarios 5, 6, 7 and 10 with verify-goodflows-cli against goodflows_web c8a39a7 running locally with a disposable key. The run folder is `.verify/goodflows-cli/20261210T103459Z-7f85931/`. All four passed as written. Its one row said the change-board recipe needs `origin/HEAD` in the scratch checkout before `change verified` runs. The recipe in `.agents/skills/verify-goodflows-cli/features/change-board.md` now runs `git remote set-head origin main` first.

## Close

`goodflows change validate add-change-state-commands --local` passed. This change makes `change validate` ask the server by default, and the configured production server does not serve `/changes/validate` or `/specs` yet, so close used `--local`. verify-qa-1 and verify-qa-3 drove the server path against goodflows_web c8a39a7. The full check gate (fmt, clippy, test and doc) passed locally after the round 3 repair, with the reporting credentials unset, so nothing was uploaded.

## Not verified

None. No check remains not_verified. verify-qa-1 drove all 10 Must scenarios against goodflows_web c8a39a7, and verify-qa-3 drove scenarios 5, 6, 7 and 10 again after the repair. Scenarios 7 and 10 now pass as written.
