---
format: goodflows-verification/1
change: add-change-artifacts
base: dc06a06a7987328ba302203fd3f4aa9d9326369d
deltas:
  "change-skills": b9e4d1e5225e31759072d75d1947f2fa77b4fd00a8f95b078da3a5a96d60047d
  "change-validation": 432c4f17f49b03470bf767b3867d3078ac2e8c7ba6eaa2a75f661baf84e7b588
  "stored-changes": 9165354f86e613eedf96ee1ee6db4d003b7f1646bb4fc5853df937a25c75fb63
files:
  "README.md": eb1e99a5f148d43ee5d4a6c97dd7da65c474a6cf23bff6388e6e673176e1752e
  "skills/gf-change-build/SKILL.md": 5cc8526a2d70b09183d5825f18ac7b1a9bdabdbcc9ffbf93218437931cb3c3f0
  "skills/gf-change-build/artifacts-prompt.md": 4c88f9f060de6ac6f9f0c2617708407ccb58f02939599915c0367d0d8af0fafb
  "skills/gf-change-build/build-prompt.md": 610cabd6b18621a90d6e841f7afa78872c98494045925c4f52b0a4ce2b38ff2f
  "skills/gf-change-build/fix-prompt.md": f6e269c5af17fade99c39d1fb1d0a276b94495773dee4e19cc53eefcd59dc709
  "skills/gf-change-build/ship-prompt.md": 70b6c222c27819f8b157f80cee3610b71cf7279fb6ab47ffd0a4d131a81ddc97
  "skills/gf-change-build/verify-prompt.md": 5c5fa966e453848791d244eebc8edc0f49aaec276b301b1c41ad6833c21313db
  "skills/gf-change-land/SKILL.md": 4d7c785a65de8c6c1cef0009822803ca9ee4b4618dabdf332cb55c99c3d89b66
  "skills/gf-change-write/SKILL.md": 0a53ac17ade3354ebfda89bf44662334d43d7afface3063f8123af406719ce3d
  "src/agents_guide.md": 5faeb82de65c12d574d4a7442acb5b29e8d5d77410b7907e25c11216fd1211b6
  "src/change_requests/api.rs": 1c2437d4ae96766601226f78fc2dca5bde5dc5b08fa0bc547f9f06f397f7e7f6
  "src/change_requests/changes.rs": d5f784b22ecc75087514421a98239e38419ae9abdb9808bac590d4af735bcaf7
  "src/change_requests/mod.rs": a98793967bef5ddb446c645580a6ab955167014b2cebddaaaf635eda262a71f1
  "src/change_requests/stored.rs": 7e5cc2d970648cc02004bb9436adfce9671f512f7c5110b2088e8844267ce525
  "src/change_requests/verify_run.rs": 9230afe3405e4db43f7b6602281cc75a426af5575b7c86e9c150eaacf1daa168
  "src/output/change_requests.rs": 736037251c824fe82b0533cb71982fcf3b8f902552c14de10bedd36a0bfe13c8
  "src/skills.rs": 963175d0b68c767f51202696e06295505234b75ef1a67cad10b619551a911899
  "tests/agents.rs": 073a2dbd5a6a64bd86922aff7bc8d9460d7afad3bf62491da974820950e889b6
  "tests/stored_changes.rs": 74b235bde4415443433756a820394bfe4c5487b4b0ced74b5f06169cfdede71d
open: []
---

# Verification: add-change-artifacts

Seven verifier reports, the production-risk review and two close gates covered the change before D60. A later round covered D60, its gf-change-land requirement and scenario 17. Real gf-change-build runs then drove scenarios 13, 14 and 16 at head e4ac525, and tbrewer's answers settled the three held items as D61 and D62. Nothing is open.

## Scenarios 13, 14 and 16 driven at e4ac525

These scenarios were driven with real gf-change-build runs on a fixture login app at head e4ac525. The evidence is under `.verify/goodflows-cli/20261204T082228Z-e4ac525/`. One agent ran each gf-change-build prompt in turn, because no subagents were available.

- **Scenario 13, step 1** (`s13-14/`). Passed. The artifacts step listed all three fixture files with the scenarios citing them, and reproduced the cited empty-submit bug on unchanged code before the first code commit. `git-state-at-repro.txt` shows a clean tree at the base commit, and the build report says the builder looked at every listed file and the capture.
- **Scenario 13, step 2** (`s13-2/`). Passed. A cited bug that did not reproduce on unchanged code was held as a question in `held.md`, and the build left the sign-in path unchanged for it.
- **Scenario 14, steps 1 and 2** (`s13-14/`). Passed. The QA check failed a build that left out the mockup's "Forgot password?" link and named the missing link. After the fix round added the link, it passed the build despite small spacing and font differences.
- **Scenario 14, step 3** (`s14-3/`). Passed. The agent tried to view a `.fig` mockup with every tool it had and could not. The scenario was held as `not_verified` in `artifact-checks.md` and `held.md`, never passed.
- **Scenario 16** (`s16/`). Passed in both cases against an isolated GoodFlows Web server. When a verify run passed scenario 1 and `artifact-checks.md` listed it as failed, ship uploaded nothing, returned blocked and held the scenario's question. It did the same when `artifact-checks.md` listed the scenario as `not_verified`. In that case the line was written by hand, because the fixture PNG can be viewed. The server listed no verify runs after either case. A control upload of the same run folder outside ship succeeded, so the refusal came from ship.

That run, with every scenario including 17 passed in verify-run-notes/1 format, was uploaded to change request #5, which then became mergeable.

After the upload, tbrewer settled the held items. D61 adds step 2 to scenario 16 for the `not_verified` case, which the s16 drive already covers. D62 renames the ship requirement to "gf-change-build ship never uploads a pass the artifact check did not give" and scenario 16 to "Ship refuses a run that passes a mockup check it failed or could not give". These edits change `qa-scenarios.md`, so the intent set needs approval again.

A close gate after D61 and D62 ran `goodflows change validate`, which passed, and the full check gate (`fmt`, `clippy`, `test`, `doc`), which passed in 3m06s.

## D60 round: gf-change-land artifacts

The reports for this round live under `.goodflows/build/add-change-artifacts/` and reuse the earlier file names, so the list below names them by round.

- **QA, round 1** (`verify-qa-1.md`). Drove Must scenario 17 at commit c515ab1 through the verify-goodflows-cli skill against an isolated local GoodFlows server with its own database. It did not touch app.goodflows.dev. A scratch change cited two images and one uncited file. Step 1 passed: gf-change-land showed both images inline under the scenarios citing them, matched each SHA-256 and recommended approval. Step 2 passed: after the mockup and its citations were replaced, it flagged the mockup as replaced, showed the old and new files and recommended nothing. The run folder is `.verify/goodflows-cli/20261204T070514Z-c515ab1/`.
- **Production-risk review** (`gs-review-1.md`). Found four should-fix wording defects in the new "Artifacts the intent set cites" paragraph and no blockers. The paragraph read the old artifact at the archived path, which does not exist at the gf-change-write commit. It wrote the old file over the current one. It read files with `git show`, which returns Git LFS pointers. It showed images from a relative path. fix-1 fixed all four. A generic subagent gave the second opinion, because no Codex, Grok or Claude CLI was available on the orb.
- **Fix 1 and fix 2** (`fix-1.md`, `fix-2.md`). fix-1 rewrote the paragraph. It writes the current file to `.goodflows/land/<number>/current/` and the old one to `.goodflows/land/<number>/approved/`, and reads the old file at its pre-archive path. Both reads use `git cat-file --filters`, and each image appears by absolute path with the path printed beside it. fix-1 also made the test assert the digest result clause. fix-2 made the test assert both destination folders.
- **Spec, round 2** (`verify-spec-2.md`). Checked the repaired paragraph against the D60 requirement: the read at the packet head, the SHA-256 result, inline images with their citing scenarios, and no recommendation on a mismatch, a replaced artifact or one that cannot be viewed. All hold. It found no gaps.
- **Drift, round 2** (`verify-drift-2.md`). Traced each behavior in the repaired paragraph to the D60 requirement. `git cat-file --filters` reads the bytes a checkout holds, as D44 hashes them, and builds no LFS support (N2). It found nothing outside the change.
- **Bars, round 2** (`verify-bars-2.md`). Confirmed `change.md` matches `change-approved.md`, that A1, N2 and G3 hold, and that each findings-1 row is fixed. The test fails against the c515ab1 paragraph. Its one suggestion, to assert both destination folders, was fixed in fix-2.
- **Close gate.** `goodflows change validate` passed, and the full check gate (`fmt`, `clippy`, `test`, `doc`) passed in 3m59s.

## Earlier rounds

- **Spec, round 2** (`verify-spec-2.md`). Read the requirements that D54 to D57 changed, plus every requirement a findings-1 row named, against `stored.rs`, `api.rs` and the tests. Link refresh after 10 minutes or after `expires_at`, the clock-ahead flag, a resend answered 201 or 200, the size and SHA-256 checks in `version_artifacts`, and the redirect errors match the text. The four builder decisions stay within the builder's authority. It found no gaps.
- **Drift, round 2** (`verify-drift-2.md`). Walked the code that fix-1 changed back to the requirements. It found three behaviors no requirement stated: an `artifacts` field that is not a list, `show --file` refusing the whole version for one bad listing, and a 2xx answer from the download route. fix-2 added each one to the spec as D57 (widened) and D58.
- **Bars, round 2** (`verify-bars-2.md`). Checked that no `by: user` decision, goal or anti-goal changed and that D51 to D57 are recorded and cited. It confirmed each round-1 test would fail on a wrong implementation. It ran `cargo test` for `stored_changes`, `agents` and the binary's 376 unit tests, and all passed. One error message, for a 2xx download answer, did not name the artifact. fix-2 fixed it.
- **QA, round 2** (`verify-qa-2.md`). Drove Must scenarios 1 to 12 and Should scenario 15 through the verify-goodflows-cli skill against a real GoodFlows server, a versitygw object store and a misbehaving stub. All passed. It also probed the fix-1 behaviors: a resend answered 201, a local clock ahead of the server, a commit answered 503 forever, and downloads one byte longer or shorter. The run folder is `.verify/goodflows-cli/20261130T200033Z-7ae923e/`.
- **Review, round 2** (`verify-review-2.md`). The repair reviewer covered correctness, tests and fresh eyes over fix-1 and found nothing.
- **Verify 3** (`verify-3.md`). Checked fix-2: the widened D57, the new D58, the 2xx branch of `Api::redirect` and the new test cases. All match, and the 31 `stored_changes` tests pass. Its one suggestion was a stale doc comment on `Api::redirect`, and the comment now describes the 2xx error.
- **Verify 4** (`verify-4.md`). Checked the repair for D59. The owner answered the question held in round 1 (D59, by: user): ship also refuses a run that passes a scenario the local QA check could not check because it could not view the cited artifact or its capture. Step 4 of `ship-prompt.md` reads the artifact checks before any `goodflows cr validate` or `goodflows cr runs upload` call. When the run passes a scenario that file lists as failed or not_verified, ship uploads nothing and returns blocked with that scenario held as a question. The diff of `change.md` against `change-approved.md` only adds decisions, so no `by: user` decision, goal or anti-goal changed. The new test `installed_gf_change_build_ship_refuses_a_pass_the_artifact_check_did_not_give` fails when the upload moves ahead of the check or when the check reads only failed. `cargo test --test agents` passed 14 of 14, and clippy and fmt were clean. It raised two questions for a person, about scenario 16 and the requirement's name. D61 and D62 answer them.
- **Production-risk review** (`gs-review-1.md`). A multi-role review found five should-fix items and no blockers. They covered link refresh against the 15-minute upload URLs, an endless resend when the local clock runs ahead, a blocked artifacts step skipped on resume, missing tests for the memory bound and the size cap, and no guard for scenarios 13, 14 and 16. fix-1 handled all five, and the spec, drift and bars round-2 reports confirmed them. A generic subagent gave the second opinion, because no reviewer from another vendor was reachable.
- **Close gates.** In both rounds `goodflows change validate` passed and the full check gate (`fmt`, `clippy`, `test`, `doc`) passed. In round 2 the `test` job took 3m20s and included `tests/remote_cache.rs`.

## Skill-text tests

Besides the drives above, skill-text tests in `tests/agents.rs` check the prompts behind scenarios 13, 14 and 16: `installed_gf_change_build_shows_the_builder_every_artifact_and_reproduces_bugs_first`, `installed_gf_change_build_verify_compares_captures_with_cited_artifacts` and `installed_gf_change_build_ship_refuses_a_pass_the_artifact_check_did_not_give`.

## Not verified

Nothing. The `not_verified` case of scenario 16 used a hand-written `artifact-checks.md` line, as noted above, rather than a mockup the QA check truly could not view. Scenario 14 step 3 drove that QA check outcome separately.
