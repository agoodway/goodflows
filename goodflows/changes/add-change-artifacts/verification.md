---
format: goodflows-verification/1
change: add-change-artifacts
base: e5a143f760ef8b366e0f2ed8f3ce4460ccb9432a
deltas:
  "change-skills": b91c1324fdf4b22207d1725c89d3ea3bb1128e6b80856e2080c00b217102b710
  "change-validation": 432c4f17f49b03470bf767b3867d3078ac2e8c7ba6eaa2a75f661baf84e7b588
  "stored-changes": 9165354f86e613eedf96ee1ee6db4d003b7f1646bb4fc5853df937a25c75fb63
files:
  "README.md": 808e9c85e5ba9deb2ccf50c38fb35c5bbb94d723e59755fde42c60b45de9600e
  "skills/gf-change-build/SKILL.md": 965a836c7ac5033fe0d8230ecfc84daffe6a90c70ea7cd577c50228b82d0e0c4
  "skills/gf-change-build/artifacts-prompt.md": 4c88f9f060de6ac6f9f0c2617708407ccb58f02939599915c0367d0d8af0fafb
  "skills/gf-change-build/build-prompt.md": 610cabd6b18621a90d6e841f7afa78872c98494045925c4f52b0a4ce2b38ff2f
  "skills/gf-change-build/fix-prompt.md": f6e269c5af17fade99c39d1fb1d0a276b94495773dee4e19cc53eefcd59dc709
  "skills/gf-change-build/ship-prompt.md": 610e5ed364c9e7649cd15ae4b260c6ddab54c80216b3c70cd215342af27a59aa
  "skills/gf-change-build/verify-prompt.md": 5c5fa966e453848791d244eebc8edc0f49aaec276b301b1c41ad6833c21313db
  "skills/gf-change-write/SKILL.md": 58122d58d9619f9b13543ecf96f2c860135b97ba0672f52615799c9813b6e97f
  "src/agents_guide.md": 5c2581e31cd26522b8c4ab8b18880df3493f2c0271bf66ceba894f18d51001c6
  "src/change_requests/api.rs": caa82999d635dd84e2573e75cfe887fce8dc40109eff557eb80a4da61ba46eb0
  "src/change_requests/changes.rs": d5f784b22ecc75087514421a98239e38419ae9abdb9808bac590d4af735bcaf7
  "src/change_requests/mod.rs": 3a7c5000987d533a5c8496413eccb8d9b54a8b24cbe8a5add75d52351ad1057c
  "src/change_requests/stored.rs": 7e5cc2d970648cc02004bb9436adfce9671f512f7c5110b2088e8844267ce525
  "src/change_requests/verify_run.rs": 9230afe3405e4db43f7b6602281cc75a426af5575b7c86e9c150eaacf1daa168
  "src/output/change_requests.rs": 38a6f4e2e9f95adde2d0c16913227c0c31c8685c173f78c55f887d2045cce0de
  "src/skills.rs": 18c8cc381c66695e8cc30ce9b8d420c88d2d2e96bd12b3660df758e34f9b7c76
  "tests/agents.rs": ea39f57d7fbf30a8453b2589dd0ba52dd58bb4e763ea6d05bc46e4b88db1ea7c
  "tests/stored_changes.rs": 74b235bde4415443433756a820394bfe4c5487b4b0ced74b5f06169cfdede71d
open:
  - "gf-change-build ship never uploads a pass the artifact check failed | question | .goodflows/build/add-change-artifacts/build-3.md | Should ship also refuse to upload a run that passes a scenario the local QA check held as not_verified because it could not view the cited artifact? | Recommend: add \"or could not check because it could not view that artifact\" to the requirement"
  - "scenario 13 | not_verified | .goodflows/build/add-change-artifacts/verify-qa-1.md | Not driven: needs an agent to run gf-change-build on a fixture change with a cited mockup, a cited bug screenshot and an uncited artifact, and a fixture app with a UI | Recommend: a person drives it, or accepts the skill-text test as the check"
  - "scenario 14 | not_verified | .goodflows/build/add-change-artifacts/verify-qa-1.md | Not driven: needs gf-change-build's verify step to judge a built page against a mockup | Recommend: a person drives it, or accepts the skill-text test as the check"
  - "scenario 16 | not_verified | .goodflows/build/add-change-artifacts/verify-qa-1.md | Not driven: needs the ship step given artifact-checks.md with a failed scenario and a verify run that passes it | Recommend: a person drives it, or accepts the skill-text test as the check"
---

# Verification: add-change-artifacts

Six verifier reports, the production-risk review and the close gate cover this change. Nothing in them is still open except the four held items above.

## What each verifier checked

- **Spec, round 2** (`verify-spec-2.md`). Read the requirements that D54 to D57 changed, plus every requirement a findings-1 row named, against `stored.rs`, `api.rs` and the tests. Link refresh after 10 minutes or after `expires_at`, the clock-ahead flag, a resend answered 201 or 200, the size and SHA-256 checks in `version_artifacts`, and the redirect errors match the text. The four builder decisions stay within the builder's authority. It found no gaps.
- **Drift, round 2** (`verify-drift-2.md`). Walked the code that fix-1 changed back to the requirements. It found three behaviors no requirement stated: an `artifacts` field that is not a list, `show --file` refusing the whole version for one bad listing, and a 2xx answer from the download route. fix-2 added each one to the spec as D57 (widened) and D58.
- **Bars, round 2** (`verify-bars-2.md`). Checked that no `by: user` decision, goal or anti-goal changed and that D51 to D57 are recorded and cited. It confirmed each round-1 test would fail on a wrong implementation. It ran `cargo test` for `stored_changes`, `agents` and the binary's 376 unit tests, and all passed. One error message, for a 2xx download answer, did not name the artifact. fix-2 fixed it.
- **QA, round 2** (`verify-qa-2.md`). Drove Must scenarios 1 to 12 and Should scenario 15 through the verify-goodflows-cli skill against a real GoodFlows server, a versitygw object store and a misbehaving stub. All passed. It also probed the fix-1 behaviors: a resend answered 201, a local clock ahead of the server, a commit answered 503 forever, and downloads one byte longer or shorter. The run folder is `.verify/goodflows-cli/20261130T200033Z-7ae923e/`.
- **Review, round 2** (`verify-review-2.md`). The repair reviewer covered correctness, tests and fresh eyes over fix-1 and found nothing.
- **Verify 3** (`verify-3.md`). Checked fix-2: the widened D57, the new D58, the 2xx branch of `Api::redirect` and the new test cases. All match, and the 31 `stored_changes` tests pass. Its one suggestion was a stale doc comment on `Api::redirect`, and the comment now describes the 2xx error.
- **Production-risk review** (`gs-review-1.md`). A multi-role review found five should-fix items and no blockers. They covered link refresh against the 15-minute upload URLs, an endless resend when the local clock runs ahead, a blocked artifacts step skipped on resume, missing tests for the memory bound and the size cap, and no guard for scenarios 13, 14 and 16. fix-1 handled all five, and the spec, drift and bars round-2 reports confirmed them. A generic subagent gave the second opinion, because no reviewer from another vendor was reachable.
- **Close gate.** `goodflows change validate` passed, and the full check gate (`fmt`, `clippy`, `test`, `doc`) passed.

## Not verified

- **Scenario 13.** gf-change-build shows the builder every artifact and reproduces a cited bug first. This needs an agent to run gf-change-build on a fixture change with a UI app. Nobody drove it. Only the skill-text test `installed_gf_change_build_shows_the_builder_every_artifact_and_reproduces_bugs_first` checks it.
- **Scenario 14.** gf-change-build's verify step compares a built page with a cited mockup. This needs an agent run of the verify step. Nobody drove it. Only the skill-text test `installed_gf_change_build_verify_compares_captures_with_cited_artifacts` checks it.
- **Scenario 16.** The ship step refuses to upload a pass that the artifact check failed. This needs an agent run of the ship step with a failed `artifact-checks.md`. Nobody drove it, and no test covers it. The held question above about this requirement is also unanswered.
