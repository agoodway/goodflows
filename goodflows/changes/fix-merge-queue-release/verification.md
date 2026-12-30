---
format: goodflows-verification/1
change: fix-merge-queue-release
base: 5014aab39eea4b3fc796d884986a93282b0e6f5a
deltas:
  "amp-plugin": 8d6422ae2c71caf0411bdbc21e33236346e8f2e93d1f9accf215dced5f39cf16
  "change-merge": 7bd701a4e24aaae2d339fa89f234316dae9123911f4f35fcbe05f9668e63749d
  "merge-coordination": 2bf1de48caeb5c37eaca65f9a122d01ebb90cfc30bc0200c7f9fee3dab8a74e4
files:
  ".amp/plugins/goodflows.ts": 7341b0c53cae6dbf27c128185b812e6cc8334459ec04ea465a3beb1aa79669e5
  "cli/src/bundle.blood": 994cfdb39005b025d753778ad09f080b064fa861894c2cd1767a5a0da73c7abc
  "cli/src/cr.blood": cb4f91fa6d87610d60f5fed12eb9c8aee9866454700150dcf7789f07378050a2
  "skills/gf-change-merge/SKILL.md": 86888eefcd94cf39b98810f572878319c66ccc9003f948bd60580f294559a70f
  "src/agents_guide.md": 54c5ba9576e36d7ebf5c7c1f1b0057aba262df7a2aec8d57cc4672011ee5f301
  "tests/agents.rs": fb5d816359a3f46f9cc333eddccf01a895378dde21a1a4ead65b843e5cfb6316
  "tests/amp-plugin.test.mjs": 160d0baa774c44bd9a0ac8d7ff4a7b989dba641cfb590881a546ff992a65b8e5
  "tests/change_requests.rs": b6e6321c31a83eee47b0bf0bb78a72967f1ff68fff73321823265c6c693f3e05
open:
  - "The resolution reasons are handled before the push | question | .goodflows/build/fix-merge-queue-release/verify-drift-1.md | Durable change-merge requirement (spec.md:33) still says a loop heartbeat failing \"with a message naming needs_review\" is written to heartbeat-failed without retry; the skill now retries anything but the current lease's dedicated refusal. MODIFY it (adds a MODIFIED requirement to the delta, plus a covering Must scenario, so the change goes back for re-approval)? | Recommend: yes, last sentence: \"When a heartbeat in its loop fails with the review refusal that 'Only the current lease's dedicated heartbeat failure names review' defines, the loop SHALL write that output to heartbeat-failed and exit without retrying.\""
  - "The lease is checked right after the gate | question | .goodflows/build/fix-merge-queue-release/verify-drift-1.md | Durable requirement (spec.md:39) routes \"a failure naming needs_review\" to the needs_review stop; the skill now stops only on the current lease's dedicated refusal and treats a quoting refusal as a lost lease. MODIFY it? | Recommend: yes, replace \"a failure naming needs_review\" with \"the review refusal for the current lease, on either try or in heartbeat-failed,\""
  - "No merge lease is held while waiting on a person | question | .goodflows/build/fix-merge-queue-release/verify-drift-1.md | Durable requirement (spec.md:18) says \"when the failure names needs_review, gf-change-merge SHALL stop and route the person to gf-change-land\"; the skill now stops only for the dedicated refusal. MODIFY it? | Recommend: yes, replace with \"when the failure is the current lease's dedicated review refusal\""
  - "test tests/amp-plugin.test.mjs::watch recovery: a change request store with a number of threads warns, starts empty, and keeps new registrations across reload | question | .goodflows/build/fix-merge-queue-release/gs-review-1.md | gs-review marks it a duplicate of the string-of-threads case. Delete it? | Recommend: none (cheap to keep)"
  - "test tests/amp-plugin.test.mjs::watch recovery: a change store with a number of threads warns, starts empty, and keeps new registrations across reload | question | .goodflows/build/fix-merge-queue-release/gs-review-1.md | gs-review marks it a duplicate of the string-of-threads case. Delete it? | Recommend: none (cheap to keep)"
  - "Other acquire failures print as server errors | not_verified | .goodflows/build/fix-merge-queue-release/verify-qa-1.md | Scenario 2 step 1 (409 something_new) cannot be driven: verify-goodflows-cli has no fixture answering acquire with an arbitrary 409 body; the mock test in tests/change_requests.rs covers it. Accept the mock test as evidence, or add a fixture? | Recommend: accept the mock test"
  - "A malformed watch container cannot swallow new registrations | not_verified | .goodflows/build/fix-merge-queue-release/verify-qa-1.md | Scenario 4 step 2's concurrent two-owner registration in one host and change request store wakes cannot be driven by plugin-host.mjs; tests/amp-plugin.test.mjs covers it. Accept the test as evidence, or extend the verify skill? | Recommend: accept tests/amp-plugin.test.mjs"
---

# Verification: fix-merge-queue-release

The full check gate (`./cli/goodflows`, after `bash scripts/build.sh`) passed on this tree: lint, test and plugin.

## What each verifier checked

- **verify-spec (round 4).** The repaired read-failure sentence in "A malformed watch container cannot swallow new registrations" matches `.amp/plugins/goodflows.ts`. A read failure other than ENOENT or a SyntaxError warns without quoting the contents, starts the store empty, and removes only that store's cache path, a directory included, before the rename. The EISDIR tests for both stores (`tests/amp-plugin.test.mjs:2283` and `:2324`) assert this. The watch recovery tests passed 19 of 19.
- **verify-drift (round 4).** Every behavior of the repaired code has a requirement that states it. The builder's edit to the read-failure sentence is recorded as D5 (`by: agent`, "Found while building:"), and the requirement cites D5 on its Refs: line.
- **verify-bars (round 4).** The build changed no `by: user` decision. It added D4, D5 and D6, all `by: agent`. G3, N1 and A1 hold. The EISDIR tests would fail if the store rethrew, logged its contents, left the directory in place or touched the other store. `python3 cli/refresh_bundle.py --check` exited 0.
- **verify-qa (round 3).** The verifier drove scenario 4 against an isolated GoodFlows Web server in run `.verify/goodflows-cli/20261230T132829Z-9f7bbb3/`. That run added an EISDIR store case. Damaged stores logged one warning and never logged the marker. Sequential registrations survived reload, and approval and change request wakes reached their owners once. Earlier runs hold the evidence for scenarios 1 to 3: `20261230T124735Z-9f7bbb3` for 1 and 2, and `20261230T131521Z-9f7bbb3` for 3. Scenario 5 needs real Amp.
- **gs-review (round 3).** The verdict was Ship. The reviewer raised five candidates against the recursive `rm` and its test, covering transient read errors, symlinks, write ordering, two hosts and a test that passes without the fix. Each was refuted with a scratch run or a code reference.

## Not verified

- **Other acquire failures print as server errors, scenario 2 step 1.** The verifier could not drive a 409 `something_new` response. The real server never sends it, and verify-goodflows-cli has no fixture that answers acquire with an arbitrary 409 body. Only the mock test in `tests/change_requests.rs` covers it.
- **A malformed watch container cannot swallow new registrations, scenario 4 step 2.** The verifier could not drive two owners registering at once in one host process, or change request wakes delivered to two owners. `plugin-host.mjs` runs one action per process and delivers no change request events, and `session amp` serves one thread. `tests/amp-plugin.test.mjs` covers it.
