---
format: goodflows-verification/1
change: run-gf-skills-on-server-changes
base: 3b5dbb7dcc561eae37e50574436883a8627a15e2
deltas:
  "change-skills": fef49135947ff0f3a6b8aac9b077680d06e4dde5bb562097468a892669265bbc
  "goodflows-changes": 1a1a30edd44a71d6e9b0ecd5fb8bd48d2d9f66638bd2b1de7864ff08587596c7
files:
  ".agents/skills/verify-goodflows-cli/SKILL.md": eba4f6ac823b368343423c4f283d691052154e0c047c8e939e711b0dec8f7f3c
  ".agents/skills/verify-goodflows-cli/features/README.md": cc287eda415a034194fbee0b72ee6b25975c1868c14b31d604b1ecebe9041234
  ".agents/skills/verify-goodflows-cli/features/skill-sessions.md": 8e1b357a0bc4a7b89846808033c1e8f667bf0dbebe9ca91af43f560cf5657288
  ".agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli": a010e7b940a42f5521c63278f7dd18209af256f607c6a886b18101ecf29f3fb5
  "skills/gf-change-build/SKILL.md": ad17cab8b1328b82d9dafb75877ab7d5906bdaaa4165bb4c4ea8f70ac0104206
  "skills/gf-change-build/close-prompt.md": 7c0cff0d95b36f3b2bbdd9a9408b703aa3b2e7b3457e36e0c78a0a6e45a64667
  "skills/gf-change-build/fix-prompt.md": a164b6ea2df4d0229b7b83815d39cc73108cd83f595995ebf51cfecbabd48573
  "skills/gf-change-build/preflight-prompt.md": 4bc02f7933e05f9a8b91f93083096854440fca078b81fc15228b5c9c22500902
  "skills/gf-change-build/ship-prompt.md": dd874d10e2151c53af1ce90672a04af9922bb11efb9c2f380dbf4ceb28b7d6ff
  "skills/gf-change-build/verify-prompt.md": c6d0209f5a32e7270b1d02bb8c3d03bd042b7ad9532a2028747fa7670a8b59d1
  "skills/gf-change-land/SKILL.md": 56aea6f421bc6f05bf6832da283a922247d3f37f1c11f59eabec9caf86949cce
  "skills/gf-change-merge/SKILL.md": 6f65308c9cab1b95c77b9f6dce58003c6477a2fe41c821cd47549a0c841c73b3
  "skills/gf-change-request/SKILL.md": 65d54d1f46c702ee64815a8a8aebdb02f195c3d91f4dda9d23bf794803becf06
  "skills/gf-change-write/SKILL.md": 30f6299802d612e929c990c3b51443dd45e1d567d4f1f718b510e91a180e0be1
  "skills/gf-change-write/review-check-prompt.md": 0ff3cbdb95ba12aadb7de1ee637fd0227e23683a244815c3c13d9777f6a771eb
  "tests/agents.rs": 95f20b3de18920fa536488512ccb85217ecdc60496aa15713f1ceface2971a18
open: []
---

## Round 3

- verify-spec-3 checked the fix-2 repair (rows G1 to G11) against the claims requirement and "The skills stop on an older goodflows". Every requirement the repair touched is built. It raised one suggestion: an untracked copy with found-while-building edits always made the pull refuse. Fix-3 repaired that as H2.
- verify-drift-3 matched each behavior the repair added to a requirement and found every build-made delta edit cited as D37 to D45 on a Refs: line. It found no rows.
- verify-bars-3 confirmed that only by: agent decisions D37 to D45 were added and no by: user decision changed, that N1 and A1 to A3 still hold, and that tests/agents.rs asserts the new text for G1 to G6. It found no rows.
- verify-qa-3 drove all 8 Must scenarios through verify-goodflows-cli's skill-session driver against goodflows_web 19854ca on loopback, with a disposable key per launch and the production URL and key unset. All 8 passed. The run folder is `.verify/goodflows-cli/20261210T204758Z-4a78dfb`, with scenario 7 in `run2/` and scenario 8 in `run3/`, and `cr validate` accepted it. Its suggestion about the skill-4 recipe was fixed as H3. Its suggestion about the gf-change-merge heartbeat pid was dropped, because that snippet predates this change, and it stays a follow-up.
- verify-review-3 found that check 4 could remove a live ship block of the same change before check 6 ran. Fix-3 repaired that as H1.

## Round 4

- verify-spec-4 read `change pull` in src/change_requests/stored.rs and confirmed that the new untracked path (restore FROM, pull, reapply the edits) lets the pull succeed when FROM is a server version. It found no rows.
- verify-drift-4 found that the requirement and D44 did not describe the reapply step. Fix-4 edited both as J1.
- verify-bars-4 confirmed the new blockers name the files and the next step, and that tests/agents.rs asserts step 11 comes after check 6. It found no rows.
- verify-review-4 showed in scratch repos that `git diff` without `--binary` cannot reapply an edited binary artifact, and that change-approved.md was copied after the edits were reapplied. Fix-4 repaired these as J2 and J3.

## Rounds 5 and 6

- verify-all-5 confirmed J1 to J3 are built and asserted. It showed in a scratch repo that a `git apply` refusal that is not a conflict applies nothing and leaves no markers, so the blocker's next step was wrong, and the requirement named only conflicts. Fix-5 repaired these as K2 and K1.
- verify-all-6 confirmed K1 and K2 are built, that D44 carries the same edit, and that tests/agents.rs asserts both blocker cases. It found no rows.
- Rounds 5 and 6 ran `cargo test --locked --test agents` (52 passed) and `change validate --local` (ok), and found the five installed `.agents/skills/gf-change-*` copies identical to `skills/`.

## Close

`goodflows change validate run-gf-skills-on-server-changes --local` passed. The production server does not serve the change routes yet, so close validated and archived with `--local`. The full check gate (fmt, clippy, test, doc) passed locally with GOODFLOWS_URL and GOODFLOWS_API_KEY unset, so nothing was uploaded. held.md is empty, so no question stays open.

## Not verified

No check reported not_verified. The QA scenarios were not driven again after fix-3, fix-4 or fix-5. Those fixes changed only the preflight text for an untracked copy that is behind and the recipe for skill-4. tests/agents.rs asserts that text, and the scratch git checks in rounds 4 to 6 exercised the git steps. Ship drives every Must scenario again at the pushed head.
