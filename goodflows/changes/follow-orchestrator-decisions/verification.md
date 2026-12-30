---
format: goodflows-verification/1
change: follow-orchestrator-decisions
base: 5014aab39eea4b3fc796d884986a93282b0e6f5a
deltas:
  "amp-plugin": 2a1bf69703017fb6312e2cba4f5fefb43cbad45ce20cee093a4c6eb117c71f1e
  "change-skills": a9eab4478828d9d0f0bb24e4f690772541d35eab2519b1cd46d92b2cdf0b1324
  "file-schemas": a44028c1655707be2e5a4237abbf1bd4b80b787009dd1de9602c4c4c474dcea7
  "orchestrator-decisions": 1cfd739567cd0530e46d4c65939e2f2c7e11422cb9723fe7c70d94ce9e65387f
files:
  ".agents/skills/verify-goodflows-cli/SKILL.md": f4c079708169c6ba82437fbaa44b717523b310322b46b017a18ff2fdf061f24d
  ".agents/skills/verify-goodflows-cli/features/README.md": c4b291cc1b2c4824cacbde624458c6015901a303e70b4f89d51689451f7cd854
  ".agents/skills/verify-goodflows-cli/features/orchestrator-decisions.md": fa8d388e9d5a831c850d753e0c8427206dc477c4a49ee81ce68e6dcaca6e4b79
  ".agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli": 801a4f050e4af5ca2339b90c84d7c17120c8df00e03ace8ff7f9c84e8d599562
  ".amp/plugins/goodflows.ts": 84fe09ed624d6602fb710912075ef33eab22079786310ad62b1e72ca85643c56
  "README.md": 8ceecf11250213c01f6646d89173afe80abcb39843b58e02471ce6e42e013514
  "cli/README.md": aa4a0bd10861b6568d9a2b828abf303c7b7d616fb64c861c61b9aeda8ffd39f7
  "cli/check_completions.py": 01e3479c808332aa29aac555f6112607102728aef410efa9cd672beeeed54f8b
  "cli/schema_rules.json": 26ef210c84108d21b905ed42dc614bfd8e68817324b0f13e105102481c8fbe71
  "cli/src/bundle.blood": 3ed7feba5ab98c954705b38f3d6ab8481fa0c0a14e9b545bf04f1bf44fa8cdb1
  "cli/src/catalog.blood": 3dc26cdcfd4952bf665370926ba4fce04f6f972139579da4157ae4396982ebcf
  "cli/src/completions.blood": b601bc1c7f089b069a116783c013e24fef3fd12bbbff03504f619cde1317f443
  "cli/src/cr.blood": 40f7e72a57398e6394b2738d88192370a522340b2e882c604060598909cfd9d1
  "cli/src/cr_decisions.blood": 3490d779d96dbfbdb74fac120d797c16c531cef8c039a3b22c11717cdb2cbeb7
  "cli/src/cr_view.blood": 4918960d4b1b55243264d4ab3e42caa06fc9050bf5b9d2cf319c2abe9aabbbaa
  "cli/src/history_client.blood": a6bbce94226a4904d7c62fa00ab4e89a7cd8b4b2e41e32ed43db246d5ab1b036
  "cli/src/main.blood": 9393c798f0c480ec6bbdbd78ca9a156353add7f03f822be47f306cb97adde9d3
  "docs/ampcode.md": 63b607ebd75b04e016655087b0ab47e6c5fefb0d27583e0ec5f7e6646f9e4c54
  "skills/gf-change-build/SKILL.md": 08bad0c8b3de0e26b6dee7a28f90746812bc22e4c5131f5bf2008e6775fa0b4a
  "skills/gf-change-build/fix-prompt.md": c3f1660b04dd020e5d6a0fc76afff426992639b827c7ac06a788ac3896120caa
  "skills/gf-change-land/SKILL.md": ac87ad5b1233b5d39ae1d7a03263f8ed7914d629afddefb624e4f591b6287398
  "skills/gf-change-merge/SKILL.md": 3b654089c1080ed0491ca69a7fc4c68bdea880bb3a6253d199b4da1c57d7ff73
  "skills/gf-change-write/SKILL.md": 6238948e3f2451b07cfadc94cd1256d60b19168c34b4073dbbeb70b4ac026d45
  "src/agents_guide.md": 10dab721e5cbfbfa34dc388d5b3c05676237aed3c93408b830ad7819f2fdb04e
  "tests/agents.rs": 8631c859a053cc2042a2c744b5be1efb197e58d71e8ffeacb0167efe6c2c15e1
  "tests/amp-plugin.test.mjs": 7fd931ba333e596a513d594808c4c5d64b203923f001d9e3e6da0e429f419efe
  "tests/change_requests.rs": a13cae1ee2c99feaaedadfd6b5b091c3d8b7ed054f273144924c932297b9bdb7
  "tests/schema.rs": 319618d11fbe2aa20f4283b7ff03fb5c170be8dfb47d8f52ec5ee56b6cdec66a
open:
  - "A recorded merge approval is a merge yes | question | .goodflows/build/follow-orchestrator-decisions/verify-review-1.md | (a) Should a recorded merge approval stop counting when the change's approved door or the policy's orchestrator.merge limit no longer allows that merge? (b) Should it stop counting when the change request was retargeted after the approval, other than to its merged parent's target? Text for both is in rows review-1 and review-5. | Recommend: yes to both"
  - "gf-change-land shows a held build's questions | question | .goodflows/build/follow-orchestrator-decisions/verify-drift-1.md | The durable requirement still says a held build runs again only when the person answers. Update it to include answers recorded on the server, as this change already decided? Text is in row drift-1. | Recommend: yes"
  - "Only the current authorized turn can acquire | question | .goodflows/build/follow-orchestrator-decisions/verify-drift-1.md | The durable requirement still says a merge attempt comes only from the person's request. Update it to include a recorded merge approval, as this change already decided? Text is in row drift-2. | Recommend: yes"
  - "cr questions add posts one question | question | .goodflows/build/follow-orchestrator-decisions/verify-drift-1.md | The CLI refuses a question or answer that starts with \"-\". Write that into the two requirements? Text is in row drift-7. | Recommend: yes"
---

# Verification

Four questions wait for the person, listed under `open`, so the change is not archived. Two rounds of checks ran. Round 1 found 17 separate problems that needed no person, and fix 1 repaired them. Round 2 checked that repair and found one more, which fix 2 repaired.

## What each check covered

- **Spec to code.** Round 1 compared every requirement of the four deltas with the code, and ran the new commands against a mock server. It found that questions from a blocked ship were never posted, and that the risk rule missed the built-in `goodflows.toml` rule. Round 2 found nothing.
- **Code to spec.** Round 1 compared the diff with the deltas and the durable specs. Four gaps became delta edits, recorded as decisions D24 to D27. Three others are in the open list. Round 2 found nothing.
- **Decisions and bars.** No decision, goal or non-goal of the person changed. Round 1 removed skill sentences and broke the CLI's escaping in a scratch copy, and found rules no test covered. In round 2, six deliberate breaks of the repaired CLI each failed a test, and each skill sentence the repair asserts was found once in its skill.
- **QA.** Round 1 passed all 12 Must scenarios on an isolated goodflows_web at ff29636. Round 2 passed scenarios 1, 2, 3, 4, 8, 9, 11 and 12 after fix 1.
- **Production risk.** gs-review raised 15 findings and kept 12, none a blocker. Two of them, about when a recorded merge approval stops counting, are the first open question. Round 2 compared 5016 argument lists between main's CLI and this one and found no regression. It also found that a held report said nothing was pushed when an earlier ship had pushed. Fix 2 repaired that.
- **Check gate.** `./cli/goodflows` passed lint, test and plugin on the files recorded above. It ran without server credentials, so the run history was not uploaded.

## Not verified

No check reported `not_verified`. These limits remain:

- Round 2 recorded scenarios 5, 6, 7 and 10 as `not_run`, because that run was limited to what fix 1 could affect. All 12 are due again at the clean pushed head.
- No verifier ran after fix 2, which adds one sentence to gf-change-build and its test assertion. Only the check gate covers it.
- The verify agent played every skill session itself, with stub verify and check-gate skills in the scratch app. The other session in scenario 8.6 was the same agent and checkout.
- The Amp host was simulated. The real plugin handled the server's real events, except the second wake in 8.4, which was a copy with a new id.
- Scenario 3.4 used a stub for the older server.
- Every merge driven was a fast-forward. No merge commit was driven.
- The review had no second opinion from another vendor's model.
- rustfmt is not installed here, so nobody checked the formatting of the Rust tests.
