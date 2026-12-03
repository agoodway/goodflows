---
format: goodflows-verification/1
change: add-change-artifacts
base: dc06a06a7987328ba302203fd3f4aa9d9326369d
deltas:
  "change-skills": 22c4c6639d22fd53896ebb10b62daf68a91fb23d56dfd4a35b4e688847de7ab6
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
  "skills/gf-change-land/SKILL.md": c37156343dcd938ee59be580c5f056952ebcf9c2626e63aa609bcea9822c5291
  "skills/gf-change-write/SKILL.md": 0a53ac17ade3354ebfda89bf44662334d43d7afface3063f8123af406719ce3d
  "src/agents_guide.md": 5faeb82de65c12d574d4a7442acb5b29e8d5d77410b7907e25c11216fd1211b6
  "src/change_requests/api.rs": 1c2437d4ae96766601226f78fc2dca5bde5dc5b08fa0bc547f9f06f397f7e7f6
  "src/change_requests/changes.rs": d5f784b22ecc75087514421a98239e38419ae9abdb9808bac590d4af735bcaf7
  "src/change_requests/mod.rs": a98793967bef5ddb446c645580a6ab955167014b2cebddaaaf635eda262a71f1
  "src/change_requests/stored.rs": 7e5cc2d970648cc02004bb9436adfce9671f512f7c5110b2088e8844267ce525
  "src/change_requests/verify_run.rs": 9230afe3405e4db43f7b6602281cc75a426af5575b7c86e9c150eaacf1daa168
  "src/output/change_requests.rs": 736037251c824fe82b0533cb71982fcf3b8f902552c14de10bedd36a0bfe13c8
  "src/skills.rs": 963175d0b68c767f51202696e06295505234b75ef1a67cad10b619551a911899
  "tests/agents.rs": 5c1cc1bff458b9043ffd5c6677a64b57494449547f7dd4956c7771785c82bd2f
  "tests/stored_changes.rs": 74b235bde4415443433756a820394bfe4c5487b4b0ced74b5f06169cfdede71d
open:
  - "scenario 16 | not_verified | .goodflows/build/add-change-artifacts/verify-qa-1.md | Not driven: needs the ship step given artifact-checks.md with a failed scenario and a verify run that passes it | Recommend: a person drives it (tbrewer, item 4); the skill-text test covers the prompt"
  - "scenario 16 | question | .goodflows/build/add-change-artifacts/verify-4.md | Scenario 16 drives only the failed case; should it gain a step for a run that passes a scenario the QA check held as not_verified (needs qa-scenarios.md edited and the intent set approved again)? | Recommend: none; the skill-text test covers it"
  - "gf-change-build ship never uploads a pass the artifact check failed | question | .goodflows/build/add-change-artifacts/verify-4.md | The requirement's name still says only \"failed\" though its text now covers \"could not check\"; rename it and scenario 16's covers entry? | Recommend: none"
  - "scenario 17 | not_verified | skills/gf-change-land/SKILL.md | Not driven: needs gf-change-land run on a change request whose intent set cites artifacts and waits for approval | Recommend: a person drives it; installed_gf_change_land_shows_cited_artifacts_before_the_intent_set_is_approved covers the skill text"
---

# Verification: add-change-artifacts

Seven verifier reports, the production-risk review and two close gates cover this change. Nothing in them is still open except the held items above. D60, its gf-change-land requirement and scenario 17 came after those reports, at tbrewer's request; no verifier has read them.

## What each verifier checked

- **Spec, round 2** (`verify-spec-2.md`). Read the requirements that D54 to D57 changed, plus every requirement a findings-1 row named, against `stored.rs`, `api.rs` and the tests. Link refresh after 10 minutes or after `expires_at`, the clock-ahead flag, a resend answered 201 or 200, the size and SHA-256 checks in `version_artifacts`, and the redirect errors match the text. The four builder decisions stay within the builder's authority. It found no gaps.
- **Drift, round 2** (`verify-drift-2.md`). Walked the code that fix-1 changed back to the requirements. It found three behaviors no requirement stated: an `artifacts` field that is not a list, `show --file` refusing the whole version for one bad listing, and a 2xx answer from the download route. fix-2 added each one to the spec as D57 (widened) and D58.
- **Bars, round 2** (`verify-bars-2.md`). Checked that no `by: user` decision, goal or anti-goal changed and that D51 to D57 are recorded and cited. It confirmed each round-1 test would fail on a wrong implementation. It ran `cargo test` for `stored_changes`, `agents` and the binary's 376 unit tests, and all passed. One error message, for a 2xx download answer, did not name the artifact. fix-2 fixed it.
- **QA, round 2** (`verify-qa-2.md`). Drove Must scenarios 1 to 12 and Should scenario 15 through the verify-goodflows-cli skill against a real GoodFlows server, a versitygw object store and a misbehaving stub. All passed. It also probed the fix-1 behaviors: a resend answered 201, a local clock ahead of the server, a commit answered 503 forever, and downloads one byte longer or shorter. The run folder is `.verify/goodflows-cli/20261130T200033Z-7ae923e/`.
- **Review, round 2** (`verify-review-2.md`). The repair reviewer covered correctness, tests and fresh eyes over fix-1 and found nothing.
- **Verify 3** (`verify-3.md`). Checked fix-2: the widened D57, the new D58, the 2xx branch of `Api::redirect` and the new test cases. All match, and the 31 `stored_changes` tests pass. Its one suggestion was a stale doc comment on `Api::redirect`, and the comment now describes the 2xx error.
- **Verify 4** (`verify-4.md`). Checked the repair for D59. The owner answered the question held in round 1 (D59, by: user): ship also refuses a run that passes a scenario the local QA check could not check because it could not view the cited artifact or its capture. Step 4 of `ship-prompt.md` reads the artifact checks before any `goodflows cr validate` or `goodflows cr runs upload` call. When the run passes a scenario that file lists as failed or not_verified, ship uploads nothing and returns blocked with that scenario held as a question. The diff of `change.md` against `change-approved.md` only adds decisions, so no `by: user` decision, goal or anti-goal changed. The new test `installed_gf_change_build_ship_refuses_a_pass_the_artifact_check_did_not_give` fails when the upload moves ahead of the check or when the check reads only failed. `cargo test --test agents` passed 14 of 14, and clippy and fmt were clean. It raised two questions for a person, about scenario 16 and the requirement's name. Both are held above.
- **Production-risk review** (`gs-review-1.md`). A multi-role review found five should-fix items and no blockers. They covered link refresh against the 15-minute upload URLs, an endless resend when the local clock runs ahead, a blocked artifacts step skipped on resume, missing tests for the memory bound and the size cap, and no guard for scenarios 13, 14 and 16. fix-1 handled all five, and the spec, drift and bars round-2 reports confirmed them. A generic subagent gave the second opinion, because no reviewer from another vendor was reachable.
- **Close gates.** In both rounds `goodflows change validate` passed and the full check gate (`fmt`, `clippy`, `test`, `doc`) passed. In round 2 the `test` job took 3m20s and included `tests/remote_cache.rs`.

## Checked by skill-text tests

The owner accepted the skill-text tests as the check for scenarios 13 and 14. No agent drove them.

- **Scenario 13.** gf-change-build shows the builder every artifact and reproduces a cited bug first. `installed_gf_change_build_shows_the_builder_every_artifact_and_reproduces_bugs_first` checks it.
- **Scenario 14.** gf-change-build's verify step compares a built page with a cited mockup. `installed_gf_change_build_verify_compares_captures_with_cited_artifacts` checks it.

## Not verified

- **Scenario 17.** gf-change-land shows the artifacts the intent set cites before the person approves it. No agent drove it. Only `installed_gf_change_land_shows_cited_artifacts_before_the_intent_set_is_approved` checks the skill text. Adding it changed `qa-scenarios.md`, so the intent set needs approval again.

- **Scenario 16.** The ship step refuses to upload a pass that the artifact check failed or could not give. A person still has to drive it, with an agent run of the ship step given a failed `artifact-checks.md`. Until then only `installed_gf_change_build_ship_refuses_a_pass_the_artifact_check_did_not_give` checks the prompt. The scenario's steps cover only the failed case, so the not_verified case rests on that test alone. Whether to add a step for it is one of the held questions.
