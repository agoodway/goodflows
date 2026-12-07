---
format: goodflows-verification/1
change: build-on-change-approval
base: a981bffb03a7b5df9bf7e80d9e5eb76f8b94ca71
deltas:
  "change-skills": b7888a4ee9fb3964923384bf262955190244abb9815ef9d21814ccca7542e532
files:
  "skills/gf-change-build/SKILL.md": ce21cbf1f7edd6ed898ff794d2123b03e9d660f518759d592d78d0922ce1f3c3
  "skills/gf-change-land/SKILL.md": 6c4f914639d69e492c27f139fa74917d8e74e0d96770154cfed5a5e4a09baabb
  "skills/gf-change-merge/SKILL.md": c626d51d54cd235771cb262bb1871ae940f0ea086d5def1b79961c5540c405b2
  "skills/gf-change-write/SKILL.md": bef3b8464a2955934d1ffd88359a590de14ba9e56a3479f3a871d55816f482f0
  "tests/agents.rs": b5a6bd5bc1394c511ab490db25ab6226652ab493dde6083fa5584ad747cb7ed8
open: []
---

Three rounds of verification covered the whole branch, then the fix for the round 1 findings, then the fix for the round 2 findings.

- Spec to code: each added and modified requirement is built in the four skills. gf-change-write builds an approved change in the same session, holds only on an explicit hold, offers "Approve and build" with no merge reply, and refuses to build an unapproved change. gf-change-land runs gf-change-build without offering and takes a merge named at approval as the merge yes. gf-change-merge accepts that yes at the first head brought to mergeable. Round 2 found two places where the requirement text was looser than the skill (spec-1, spec-2). Round 3 found none.
- Code to spec: round 2 found that the branch rule and the approval-time yes's lapse rule were not in the delta (drift-1, drift-2). The delta now states both, recorded as D20 and D21, both by: agent "Found while building:" entries. Round 3 found no drift. No by: user decision, goal, anti-goal or qa-scenarios.md changed since approval.
- Decisions and bars: round 1 found that the scenario 2 test checked one exact merge reply (bars-1) and that the scenario 4 test matched an older rule's sentence (bars-2). Round 2 found the widened scan still missed the rules line and typographic quotes. The test in tests/agents.rs now scans the whole installed gf-change-write skill for quoted replies that name a merge. Round 3 found each of the five Must scenarios pinned by a test that fails if the skill text is removed.
- Production risk: round 1 found that the approval-time yes could lapse when the intent-set approval appeared (review-1), that a build handed to a build thread committed on the default branch (review-2), and that a topic branch with unrelated commits would carry them into the change request (review-3). Round 2 found that a new build branch from the default tip dropped a stacked change's dependency (review-1). The skills fix all four. Round 3 found nothing.
- QA: all five Must scenarios passed in each round (.verify/goodflows-cli/20261207T214844Z-a981bff and later run folders, the last 20261207T221720Z-a981bff). The scenarios read installed skill text, so the runs installed the skills into a scratch directory and used no GoodFlows Web server. The harness could not select the AGENTS.md driver models (DeepSeek V4.1 Flash, GPT-6 Luna, Gemini 4 Neon), so Claude Opus 5.5 drove every QA run.
- Close: the full check gate (fmt, clippy, test, doc) passed.

Not verified: no check was reported not_verified.
