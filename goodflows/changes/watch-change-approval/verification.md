---
format: goodflows-verification/1
change: watch-change-approval
base: 1400ec611d339d8e254d495efc66b44536461d48
deltas:
  "amp-plugin": 1f2218dfdda26cd96140dc89a66ec91a384ecbef872c27e491759d92caf2110f
  "change-skills": 337c1277fc0b7ccda55b6c4432268cfaa348735002bb65bca124168d765af572
files:
  ".agents/skills/verify-goodflows-cli/SKILL.md": 4943568bc4afe2df7121c60929c756b15fe66b60a3a19fedec074d80ba516e40
  ".agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli": d863f93c0cddf5ab05718ddc43f11071bfb48054b741882ede463d8983174c66
  ".agents/skills/verify-goodflows-cli/scripts/plugin-host.mjs": a558c619dc1491be5358f4a0142e633c525d4d5fe4059bcba08ebd1163b4f263
  ".amp/plugins/goodflows.ts": fe18e555175cc1d20180436fa5061974d6fcdc7342a6eb30e23ec0680b3372a7
  "docs/ampcode.md": 329bbe5316901018e98d1eb31bf9104df2c9e14dfce1564fe5ff4258a04d214e
  "skills/gf-change-build/SKILL.md": b9963d9578fb708400ccf230f6c7fefc027dcd8730108ba9367831f68e45df1b
  "skills/gf-change-write/SKILL.md": 816f109c54f901ce823ef31d675658ad0a2860c93a4eadfaa4946ae1af409710
  "tests/agents.rs": e0bb250adf47a91f850e52da9410ec235d5ab4b578d29141ee6c5b29c99bbf87
  "tests/amp-plugin.test.mjs": effba39abfcff2aa0050642fd8cdd13d9df9b50f8f499b19278bbf3b2bc966ae
open:
  - "Only the person's typed approval makes the approving move | question | .goodflows/build/watch-change-approval/build-1.md | The last sentence of this durable change-skills requirement says that once another member approves, only the person's request starts the build. The new ADDED requirement starts the build on a verified wake in a watched thread. Should the durable text be modified to match? | Recommend: add a MODIFIED delta that ends \"the person's request to build starts it, or, when this thread watches that version, a verified wake does.\""
  - "Only a current approval wakes the owner to build | question | .goodflows/build/watch-change-approval/verify-review-1.md | When the plugin recovers a watch after the build already archived a newer version (state in_review or done), the requirement's text from D5 says it SHALL send a \"superseded, hand it off again\" notice, but \"Finished watches release their webhook\" and docs/ampcode.md say a started or finished build ends the watch quietly. Which wins? | Recommend: add \"unless the change is already in_progress, in_review or done, which retires the watch without a message\" to the superseded clause, and check settled states first in code"
---

# Verification of watch-change-approval

Round 4 of verification checked the repair in fix-3 against the five rows of findings-3. Each verifier reported no rows.

- Spec: the spec verifier traced each requirement fix-3 touched to the code. Every settled state now names a next action in the first-check result (`.amp/plugins/goodflows.ts:989-995`). Both skills treat a not-watched result as a failed call, with an exception for an approval already appended. The project-mismatch texts name how the old watch ends. Delivery ids in `plugin-host.mjs` no longer collide.
- Drift: the drift verifier matched every behavior fix-3 changed to a requirement. The only delta edit is D15, a by: agent decision. Against change-approved.md, change.md only adds lines.
- Bars: the bars verifier found D1 to D9, the goals, the non-goals, the anti-goals and left_to_builder unchanged, and fix-3 follows each by: user decision. A test fails if any changed behavior regresses. `goodflows change validate` passed.
- QA: the QA verifier drove all seven Must scenarios against a fresh, isolated goodflows_web server with a disposable key, and all seven passed. The run is `.verify/goodflows-cli/20261229T232108Z-4f326a8/`; its `session/checks.md` has 38 pass lines and no fail lines. The tree was dirty, so the run predicts the verdict and was not uploaded. No session received the early-approval or settled-state result through a skill. `tests/agents.rs` covers that skill text.
- Review: the review verifier ran the correctness and tests briefs of gs-review by hand over fix-3's code and dropped every concern as below the bar. gs-review did not run, so no second opinion exists for round 4.

The close ran the full check gate (`./target/release/goodflows`), and fmt, clippy, test and doc passed.

No check reported not_verified.

The two open items are questions held for the person and are not verified until answered.
