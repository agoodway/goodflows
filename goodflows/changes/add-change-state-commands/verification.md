---
format: goodflows-verification/1
change: add-change-state-commands
base: 0cbebea9b910242970ad0fc8b7412d4c85b37133
deltas:
  "change-requests": 079dbcff1630e8830252fcec6ca7ca059085fa46416cb5da2bc84d7e068b9e03
  "change-validation": 61c8f6590a770284c511576caa687eb4b62b90603981f69ccf725266c0a0a6d7
  "goodflows-changes": 6c9dd65281a9627496a0086865da69761622a29a8c24585863829bac629cf1d7
  "qa-scenario-sets": 896aa3f8feafe51e21b141f43b105ba066879902ebc2273f44249a1f7539ef81
  "stored-changes": 976c903630896dd231bc8166956e9aa683b93b03018257423383815e87185fc6
files:
  ".agents/skills/verify-goodflows-cli/features/README.md": 294fcc4f51d5f830d00e74bdc14a4c4b962a143a6da5b16353a8a824b1ff160f
  ".agents/skills/verify-goodflows-cli/features/change-board.md": c4a575580b3a48fb192562abcd3310439b6d7d6e38cedabc6a791d6da8759043
  ".agents/skills/verify-goodflows-cli/features/stored-changes.md": cc1a6bf1d90fd79d41926dbe04804f6a078a606c1844b99e7706696c89384999
  "Cargo.lock": 650a4511f43d240a15b7e52773905707935480ca5bf3ffbd65a028ea5737fa0f
  "Cargo.toml": d63235ce07e9af5b644ee1399a8979cca1862948ad03691749aa96cb5178e2a6
  "README.md": 5f3fdebf9fd994e00c65a771d2bf15724a6238ce004d44fe836f302b0199227c
  "src/agents_guide.md": 09355addcad48162b995afc151a8336db315f15456f252f778e687cced819a4b
  "src/change_requests/board.rs": 8f6285101353ba78131b0a2eb4e78da4d3068ffc14f6aeaf8942936a37eb7cc8
  "src/change_requests/changes.rs": fa6fe426e6815ecb9629e68cdea01313212bd16aa09690a2ec5bba940492d31c
  "src/change_requests/git.rs": 3074dda5a5c705cf9d0816564f0bb27aa8c826878089a09346f358419fa7e7bc
  "src/change_requests/mod.rs": e29c520f9eaef8723a0ba1ba35838055fe4d7ae3d9fee91a1d5f6a9bad47389c
  "src/change_requests/stored.rs": 84460929665e63bafe70dbd3003d94931fe45a2c0ac04f51970a244545afe0fe
  "src/main.rs": a3f992d9e0935ea87a5a87d9ab38bfa9c684929920b3ab66740a61dbe82bd0a2
  "src/output.rs": b8e171b227dbfb41449a708dd9dc71617c8f03feabcd5905ba9685b43f20692a
  "src/output/change_requests.rs": 498edc307794acd01d73c7c9c0515bc15667d682f12c6150efc50fe0107f23b8
  "tests/change_requests.rs": 0bbbaff9c9a388179daee8b3b3888d3b353afbae6981977a5fc18db9b4ca0737
  "tests/schema.rs": 1200478ca318b020758d77785415671a9d0a036dfc6ed21266cf180e72be4635
  "tests/stored_changes.rs": 7c0674fb49f358ab26aa58ee380e22faf1e618417c181e878945df1542702b4b
open:
  - "The approving move names the synced version | question | .goodflows/build/add-change-state-commands/build-1.md | The sync check reads GET .../changes/<id> to tell behind or diverged from synced; does \"sends nothing\" allow that read? | Recommend: reword to \"sends no move or upload; it reads the change once to learn its latest version\""
  - "change specs push uploads the default branch's specs | question | .goodflows/build/add-change-state-commands/build-1.md | The spec does not name the exit 1 for a project with no default_branch, or one git rejects as a branch name; should it? Also (verify-bars-1 bars-2, a builder fix held behind this subject): specs push's own error for a non-UTF-8 or NUL spec file says --no-fetch uses the server's snapshot, which is untrue for specs push itself. And (verify-drift-1 drift-3): the snapshot silently skips goodflows/specs/<capability>/spec.md paths whose capability is not lowercase letters, digits and '-'; should the spec say so? | Recommend: add the default_branch sentence; let the build reword the specs push message to say fix the file on the default branch; add \"skipping paths whose capability is not a name change validate accepts\"; add \"A project whose default_branch the server does not name, or that is not a valid branch name, SHALL exit 1 and send nothing, saying to correct it on the server\""
  - "change set edits a change's work fields in one request | question | .goodflows/build/add-change-state-commands/build-1.md | --tags trims each name and drops empty names; should the spec say so? | Recommend: add \"each name trimmed, empty names dropped\""
  - "Upload reports the version or that it was already stored | question | .goodflows/build/add-change-state-commands/build-4.md | When approval was sent but the server's answer has no change_approval, should --json carry change_approval: null (as built) or omit the key? | Recommend: keep null, so the key's presence says approval was sent"
  - "change validate asks the server unless --local is given | question | .goodflows/build/add-change-state-commands/verify-review-1.md | A 500/502/504 for one change stops the whole run and drops the other results (review-1), while D28's why and the agents guide say a failed request keeps them; and the spec does not say 401/403/404 stop the command (drift-1, verify-drift-1.md). Treat every 5xx like an exhausted 503? | Recommend: yes: a 5xx reports that change as not validated naming --local and keeps the others; 401/403/404 stop the command with exit 1 and no change_validation; the requirement, D28 and the guide say so"
  - "Commands the server checks against the specs upload them first | question | .goodflows/build/add-change-state-commands/verify-drift-1.md | Two gaps: --no-fetch with --local exits 2 on validate and archive and no requirement says so (drift-4); and the automatic upload is last-writer-wins, so an agent that fetched an older tip can replace a newer snapshot (review-4, verify-review-1.md), which D9 (by: user) does not allow skipping | Recommend: add \"--no-fetch together with --local SHALL exit 2 and send nothing\"; leave the race as is for now (the next gated command re-uploads the newest tip)"
  - "scenario 7 | question | .goodflows/build/add-change-state-commands/verify-qa-1.md | Step 2 expects cr scenarios list to mark v1 approved, but goodflows_web c8a39a7 shows approved only when scenarios.require_approved_intent is true (default false); the server did record the change approval | Recommend: have step 2 set scenarios.require_approved_intent = true in setup"
  - "scenario 10 | question | .goodflows/build/add-change-state-commands/verify-qa-1.md | Step 2 removes [reporting] after change verified, which edits the tracked goodflows.toml, so archive --local refuses with \"goodflows.toml changed after it was verified\" (a check older than this change) | Recommend: reorder step 2 so [reporting] is removed before change verified runs"
---

# Verification of add-change-state-commands

This file records what each verifier checked on branch `add-change-state-commands`. The base is 0cbebea. The scope is that diff plus the new `src/change_requests/board.rs` and `.agents/skills/verify-goodflows-cli/features/change-board.md`. The reports are in `.goodflows/build/add-change-state-commands/`.

## Round 1

- verify-spec-1 read every ADDED and MODIFIED requirement of the five deltas against the code. Every requirement was built as written. It raised one suggestion: when `change_approval.recorded` was false with a reason the CLI did not know, the text gave no next step, and the known hints printed a literal `<id>`.
- verify-drift-1 listed each behavior of the diff that a user or another system would notice and looked for the requirement that states it. It found four rows. A 401, 403, 404 or 500 from the validate route stops the whole `change validate` run. The validate requirement did not name the conflict-marker check that validate runs. The specs snapshot skips spec paths whose capability name `change validate` rejects. `--no-fetch` with `--local` exits 2. Three of these went to the open list as questions, and the conflict-marker one was a spec fix for the builder.
- verify-bars-1 checked each decision, goal, non-goal and anti-goal, and each bar the change left to the builder. Every Must scenario has an integration test that a wrong implementation would fail. It found that the escaping tests fed only ESC, so a renderer that left C1 characters or tag names raw would pass. It also found that the `change specs push` error for a non-UTF-8 or NUL spec file gives `--no-fetch` advice that is untrue for `specs push` itself. That one is held with the specs push question.
- verify-qa-1 drove all 10 Must scenarios with verify-goodflows-cli against goodflows_web c8a39a7 running locally with a disposable key. It never used the production server. The run folder is `.verify/goodflows-cli/20261210T011435Z-a59287d/`. Scenarios 1 to 6, 8 and 9 passed. Scenario 9 validated 50 changes in a median of 1.19 s, under the 15 s bar. Scenario 7 failed at step 2: the server recorded the change approval, but `cr scenarios list` marks a version approved only when `scenarios.require_approved_intent` is true, and the scenario does not set it. Scenario 10 failed at step 2: the step removes `[reporting]` from `goodflows.toml` after `change verified`, so the archive refuses the edited file. That check predates this change. Both failures come from the scenario text, and each is a question in the open list.
- gs-review-1 ran the Correctness, Security, Architecture, Tests, QA execution and Fresh Eyes roles. Its verdict was "Fix first" with no blocker. verify-review-1 checked its six candidates against the checkout and goodflows_web c8a39a7: three confirmed, one plausible and two refuted. The confirmed ones were a 5xx other than 503 from the validate route dropping every other change's result, a 422 key such as `files.qa-scenarios.md.change` becoming a `path` that names no file, and no tests for the `state_derived` and `change_request_active` move refusals. The 5xx handling and the plausible specs upload race change a contract, so they are questions in the open list.
- fix-1 fixed the five rows of findings-1. It added a default next step for an unknown approval reason and dropped the `<id>` placeholder. It added D34 and named the conflict-marker check in the validate requirement. It made the escaping tests feed U+009B and U+0085 next to ESC and check tag names. It matched 422 keys against the paths that were sent. It added tests for the two move refusals. The spec-1 and review-2 tests were shown to fail with the fix broken on purpose.

## Round 2

- verify-repair-2 confirmed the five fixes against the code and the deltas. No user decision changed: change.md adds only D31 to D34, all `by: agent`. It found that no test ran server-mode `change validate` on a change with conflict markers.
- fix-2 added that test. It runs `change validate` without `--local` on a clean change and one with conflict markers, and checks exit 1, the error, one POST for the clean change only, and that the clean change's result is kept. The code already did this. The test failed both when the conflict-marker check was disabled and when the error stopped the whole run.

## Close

`goodflows change validate add-change-state-commands --local` passed. This change makes `change validate` ask the server by default, and the configured production server does not serve `/changes/validate` or `/specs` yet, so close used `--local`. verify-qa-1 drove the server path against goodflows_web c8a39a7. The full check gate (fmt, clippy, test and doc) passed locally with the reporting credentials unset, so nothing was uploaded.

## Not verified

None. verify-qa-1 drove all 10 Must scenarios against goodflows_web c8a39a7, which closed the earlier not_verified items for the real server and the 15 s bar of scenario 9. Scenarios 7 and 10 fail as written for the reasons held as questions in the open list.
