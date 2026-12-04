---
format: goodflows-verification/1
change: hold-push-for-held-questions
base: 5320a09d457bca4da6d953cffd975803048262f6
deltas:
  "goodflows-changes": 1aeef9f98746268d426a13a2dd17139acc832db9f9c3488bf7f1fb4fc324ac49
files:
  "skills/gf-change-build/SKILL.md": 5a8839c1cc13a58c942d1478fce2cda346b61a48da4525757e32087772304d19
  "skills/gf-change-build/fix-prompt.md": 688261605c853e8e0812717920b9ad84185270f321bd60fa9c1c6007f7b9493e
  "skills/gf-change-land/SKILL.md": e70a745930cb787cc61ea57ddf1bf6d590bf0bb8b7b6e89ae4cdb64009e430d1
  "tests/agents.rs": 0578c178a1c931404e6a3a67e1fbe2662bf5414e79e6edb5e15774d8b37ccb5b
open:
  - "scenarios 1, 2, 3, 4, 6 | not_verified | .goodflows/build/hold-push-for-held-questions/verify-qa-1.md | No harness runs an agent through gf-change-build; the scenarios passed with the verifier walking the installed skill text by hand against an isolated server | Recommend: run them once with a real agent driving the installed skills"
---

# Verification

## Spec to code (verify-spec-1)

The verifier read the change, the delta's four ADDED requirements and the QA scenarios. It checked each requirement against `skills/gf-change-build/SKILL.md`, `fix-prompt.md` and `skills/gf-change-land/SKILL.md`. No durable requirement in `goodflows/specs/goodflows-changes/spec.md` conflicts with the delta. Three requirements were built as stated. One gap was found. An answer that sent the change back to `proposed` never had its `question` line removed, so every later run held again (spec-1). A suggestion said step 9's older answer paragraph overlaps step 1 (spec-2).

## Code to spec (verify-drift-1)

The verifier mapped each behavior in the diff to the requirement that states it. It found no spec edits made during the build. It reported the same loop as spec-1 (drift-1). It also found that step 9 still offered `gf-change-land` with no condition while a question was held (drift-2).

## Decisions and bars (verify-bars-1)

`change.md` matched the approved text. The verifier checked that the code follows the `by: user` decisions D1, D2, D3, D11 and D12, the agent decisions, G1, A1, A2, N1 and N2. It ran trial merges against every remote branch that touches `skills/gf-change-*`. Only `add-intent-approval-from-change` conflicts, in the step 7 ship paragraph and `src/change_requests/stored.rs`, and that conflict also exists at the base. The verifier found that the exemption test asserted only the names of the exempt lines, not that they do not hold (bars-1). It found that the `qa-scenarios.md` wording will differ from `add-intent-approval-from-change` after the rebase (bars-3).

## QA scenarios (verify-qa-1)

The verifier ran Must scenarios 1, 2, 3, 4 and 6 against an isolated GoodFlows Web server with the real CLI. It acted as the orchestrator and applied the installed skill text by hand. All five passed. The evidence is in `.verify/goodflows-cli/20261204T111642Z-f2d9a93/`. Should scenario 5 was not run, because it needs a server-side `must_failed` on a scenario that passes locally.

## Review (gs-review-1)

The review had three parts: a correctness, accuracy and tests reviewer, a fresh-eyes reviewer, and a pass over the tests to remove. The second opinion came from a generic subagent, because this orb has no Codex, Grok or Claude CLI. The reviewers confirmed the back-to-`proposed` loop. They found that step 9's older paragraph lets answers ship without verify. They found that no test covered the before-archiving guard, and that a held run leaves close's commit only in the local checkout without saying so. The tests pass kept all four new tests.

## Fixes and repair checks

- fix-1 removed the answer's `question` line when the answer sends the change back to `proposed`, and ended that run before verify, close or ship. It turned off step 9's last two paragraphs while a question is held, and made the held report name close's commit and say the commit is local only. It also strengthened the exemption test and added tests for the before-archiving guard. Row 6, the rebase wording for `qa-scenarios.md` edits, waits on the rebase onto `add-intent-approval-from-change`, because `origin/main` does not have that branch's wording yet.
- verify-repair-2 confirmed rows 1 to 5. It found that the back-to-`proposed` answer was never written into the change (r2-1), and it found two behaviors that no requirement stated (r2-3, r2-4).
- fix-2 writes such an answer into `change.md`, the delta or `qa-scenarios.md` before setting `proposed`. It tightened two requirements and added agent decisions D13 and D14.
- verify-repair-3 confirmed those changes. It found that a trailing `fix` log line sent the run after re-approval to a re-verify scoped to the fix alone (r3-1).
- fix-3 added the `proposed | … | waiting on approval` log line. A run whose log ends with that line restarts at build and verifies everything since close's commit.
- verify-repair-4 confirmed the fix. It found that the line could be skipped when no other answer was given (r4-1).
- fix-4 now appends the line whether or not other answers were given.

Each repair check ran `cargo test --test agents` (19 passed) and `goodflows change validate`, and checked for conflicts with `git merge-tree`. No repair added a conflict.

## Full check gate

`./target/release/goodflows` passed for the default workflow: fmt, clippy, test and doc.

## Not verified

- Scenarios 1, 2, 3, 4 and 6 with a real agent. verify-goodflows-cli drives CLI commands only and cannot run an agent through gf-change-build or gf-change-land. The scenarios passed with the verifier following the installed skill text by hand, so whether an unattended agent obeys the hold is not verified.
- Scenario 5 (Should) was not run, because it needs a server-side `must_failed` on a scenario that passes locally.
- verify-repair-2 to verify-repair-4 walked the edited answer paths on paper. They did not run those paths against a server.
