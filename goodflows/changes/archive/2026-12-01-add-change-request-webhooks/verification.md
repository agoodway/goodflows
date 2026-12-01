---
format: goodflows-verification/1
change: add-change-request-webhooks
base: 52ad6b31783e7fce97c7c7c10e3c596394383e4a
deltas:
  "amp-plugin": 00aba2730e4b0378a7404a659c6c55f49518f05f49b590c79476c1c338b90b59
  "change-request-webhooks": 8569c7ecb0de1585f94360dd9c5fc192081c84ec7145990ca78d43ca49d0317c
  "project-events": 92c643f0ec4d1d300d0a7dc39754e4bd16a913054be062b22811d223823ae5a9
files:
  ".agents/skills/verify-goodflows-cli/SKILL.md": fbc3264f5dcb3d0d7eb3099e2a083df4af776f9d83dd87b6bfeb411a181ca8ea
  ".agents/skills/verify-goodflows-cli/features/README.md": 81b3503bc653c28c9fb04aa4b8132c69492b54dd476c332a585449294b29198e
  ".agents/skills/verify-goodflows-cli/features/review-and-events.md": 18133cb6b6de62f0f76662f55f2403b3b2d5939c935a655e0dc4104e27828cb8
  ".agents/skills/verify-goodflows-cli/features/webhooks.md": e2a56b7fdba04245f09226eb163f96c8213f0248dfa1b7a1bcc496838e66ac6c
  ".amp/plugins/goodflows.ts": d1a84b37275a9bdda16bb09765e4392d86f62f02679b4ac7f20c3fb7c2eb7eb1
  "README.md": 9ff237ce2ad9cd060fe871ac4c52ad2f95e84eca68ed2dcdd81701b2cabf660f
  "docs/ampcode.md": c63bef5d3f904830042820cb72157dd7f87e023df3a8b2247e866d2e94f28693
  "src/agents_guide.md": 1b70f84ea808c888f3f57a5519cd43fc2bc811723d5dd900f6d803be711a4f8f
  "src/change_requests/api.rs": 29cbe08b9520a904a534b687f3471aa36678ab0ea5607721f574515a85e96bca
  "src/change_requests/mod.rs": 5d1b33bf4627ea8f38f8ab259f6dc305440b56185aec7565527f69577259e74f
  "src/main.rs": 4ec92b453eba510e22d43193ebbb3d12a2aa3108b75f0f65d04c46281b322f86
  "src/output/change_requests.rs": a8c9b4b2e5db5f9d2850af2957d437c2fe52e45f18ee163aa91c499d0a822bbb
  "tests/amp-plugin.test.mjs": 4791fd30d670a25aabee4fec2a4b06c10cb47aaee3806317f63c64ba3307b42a
  "tests/change_requests.rs": 3d12e10df070cbd8fde0a799d80e5d5a4bca66e0170dbf6d573aee5c5b9d6f4a
open: []
---

# Verification: add-change-request-webhooks

## What each verifier checked

- verify-spec-1 read every requirement in the three deltas (change-request-webhooks, project-events, amp-plugin) against the code and found each one built. It ran the CLI, unit and plugin tests, ran `events -n 0` and `cr webhooks add --all -n 3` by hand (both exit 2), and checked the plugin's Amp calls against Amp's plugin API reference.
- verify-drift-1 walked the code back to the spec. It found four behaviors that only a decision stated: the 1000-id duplicate window, the 8000-character event quote, clearing the merged time on reopen, and `--all` with `--number` on list. Fix 1 wrote each into its requirement (D16, D17, D18).
- verify-bars-1 checked every decision, goal and anti-goal and the left_to_builder bars. A mutation that kept the seen event ids in memory passed every plugin test, and it found errors with no next step and untested parts of D14 and the cut 422 body. Fix 1 closed these.
- verify-qa-1 drove CLI scenarios 1 to 5, 8 and 11 against a stub server built from D1, and all passed. It found that the quoted event ran past 8000 characters and that the verify skill had no webhooks feature.
- verify-review-1 ran the multi-role review. The CLI ignored Ctrl-C and SIGTERM while it waited on an open stdin, and the plugin rendered `task_created` as an answer. It raised the `verdict_changed` wake-up as a question for a person.
- verify-spec-2 and verify-bars-2 checked fix 1 row by row and ran mutations on the 422 fallback, the cached ids and the interrupt. Fixes 2 and 3 closed what they found: the task line in the spec (D19), the hint naming the configured `url_env`, a test that reopens a merged change request, a 422 fallback that reads only depth-1 keys of `errors`, an interrupt test that cannot flake, and an escaped quote in a cut 422 body.
- verify-4 checked fix 4, which applied the person's answers. It ran the built binary at the 64 KiB boundary: 65,536 bytes of stdin passed the read, 65,537 bytes exited 2, and `yes |` exited 2 at once. Fix 5 added the missing test that exactly 64 KiB is sent and corrected `docs/ampcode.md` to say a non-moving verdict appends nothing to the thread.

## The person's answers

The person answered both open questions, recorded as U6 and U7 in change.md, and both requirement texts changed to match.

- U6: a `verdict_changed` event whose `data.from` equals `data.to` appends nothing, and every wake-up message says the change request changed instead of saying a person acted. `verdict_changed` stays in the default types.
- U7: `cr webhooks add` refuses stdin that is not UTF-8 or longer than 64 KiB with exit 2 and sends nothing.

## Live runs at 3dde90e

- Verify run `.verify/goodflows-cli/20261201T145500Z-3dde90e` combines two runs. CLI scenarios 1 to 5 and 8 passed through the verify skill's launch against an isolated goodflows_web at 175ba5b, so they no longer rest on the D1 stub.
- Scenarios 6, 7 and 9 were driven by hand in a real Orb thread against the deployed GoodFlows server. The watch tool registered a webhook for #4 with the three default types and no URL in its result. An answer and a task woke the idle thread with one message each, and a `verdict_changed` from blocked to blocked was delivered and appended nothing. After a key rotation and a plugin reload, the webhook stayed active with the same URL hash and a later approval woke the thread. A narrowing to `verdict_changed` survived a reload, read from the server. A deleted webhook was not registered again over two reloads.
- Scenario 10 was driven by hand after the run: the thread watched #4 and #5, and after a reload both webhooks were active with the three types.
- The 100-webhook 422 key is settled. goodflows_web's `webhook_controller_test.exs:215-238` asserts that the 101st webhook gets a 422 whose only `errors` key is `detail`, which the plugin retries.

## Close gate

`goodflows change validate` passed. The repository gate (`./target/release/goodflows`) passed fmt, clippy, test and doc. `node --test tests/amp-plugin.test.mjs` passed 37 of 37.

## Not verified

- Scenario 7 step 2, a second delivery of the same event. The server delivered each event once with a 200, and the plugin holds the webhook URL, so a redelivery could not be forced. The dedupe across redelivery and reload rests on `tests/amp-plugin.test.mjs`.
- Scenario 9 step 4, a merged change request. No change request was merged for a test. The 7-day drop rests on `tests/amp-plugin.test.mjs`.
- Scenario 9 step 3's "no POST" check. The deployed server's request log is not visible, so it rests on the empty webhook list after each reload and on the plugin log.
- Scenario 10's reload ran without a second key rotation. Scenario 9 step 1 drove the rotation through the same reload path.
- Scenario 11. No server without the events filter exists, so it was not run. `events_number_refuses_a_page_of_another_change_request` in `tests/change_requests.rs` covers the refusal.
- The release-scripts CI job. `scripts/test-release-scripts.sh` fails in this orb because its git has no `subtree` command. The branch changes nothing under `scripts/`.
