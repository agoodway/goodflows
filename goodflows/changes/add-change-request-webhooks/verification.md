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
open:
  - "The plugin registers watched webhooks again when it loads | not_verified | .goodflows/build/add-change-request-webhooks/verify-spec-1.md | Which errors key the server's 100-webhook 422 uses could not be checked; the plugin ends a watch on a 422 naming change_request, types or url | Recommend: confirm against goodflows_web once add-project-event-webhooks ships"
  - "scenario 6 | not_verified | .goodflows/build/add-change-request-webhooks/verify-qa-1.md | The watch tool was not driven in a real Orb thread against a server with webhook routes (only the plugin test host passed) | Recommend: drive it by hand in an Orb once the server ships"
  - "scenario 7 | not_verified | .goodflows/build/add-change-request-webhooks/verify-qa-1.md | No real GoodFlows delivery woke a real Orb thread | Recommend: drive it by hand in an Orb once the server ships"
  - "scenario 9 | not_verified | .goodflows/build/add-change-request-webhooks/verify-qa-1.md | Key revocation, a real reload and re-registration were not driven against a deployed server | Recommend: drive it by hand in an Orb once the server ships"
  - "scenario 10 | not_verified | .goodflows/build/add-change-request-webhooks/verify-qa-1.md | Two watches in one real Orb thread were not restored against a deployed server | Recommend: drive it by hand in an Orb once the server ships"
  - ".agents/skills/verify-goodflows-cli/SKILL.md | not_verified | .goodflows/build/add-change-request-webhooks/verify-qa-1.md | CLI scenarios 1-5, 8 and 11 passed only against a D1 stub; the verify skill's launch needs a goodflows_web with add-project-event-webhooks | Recommend: rerun them with the skill's launch once the server ships"
  - "scenario_set_approval | verdict | .goodflows/build/add-change-request-webhooks/ship-1.md | Approve the intent scenario set (version 1, digest dc99d24e) | Recommend: approve"
  - "one_way_door | verdict | .goodflows/build/add-change-request-webhooks/ship-1.md | Accept the change as a one-way door (new public commands and wire contract) | Recommend: approve"
  - "open_items | verdict | .goodflows/build/add-change-request-webhooks/ship-1.md | The claims leave two questions and three risks open (they mirror the held questions and not_verified lines) | Recommend: answer the two questions, accept the risks until the server ships"
---

# Verification: add-change-request-webhooks

## What each verifier checked

- verify-spec-1 read every requirement in the three deltas (change-request-webhooks, project-events, amp-plugin) against the code and found each one built. It ran the CLI tests (35 passed), the unit tests (371 passed) and the plugin tests (36 passed), ran `events -n 0` and `cr webhooks add --all -n 3` by hand (both exit 2), and checked the plugin's Amp calls against Amp's plugin API reference.
- verify-drift-1 walked the code back to the spec. It found four behaviors that only a decision stated: the 1000-id duplicate window, the 8000-character event quote, clearing the merged time on reopen, and `--all` with `--number` on list. Fix 1 wrote each into its requirement (D16, D17, D18).
- verify-bars-1 checked every decision, goal and anti-goal and the left_to_builder bars. A mutation that kept the seen event ids in memory passed every plugin test. It also found stdin and list errors with no next step, a test that did not assert a single POST, no test for recording the id after the append, and a cut 422 body the plugin could not parse.
- verify-qa-1 drove CLI scenarios 1 to 5, 8 and 11 through the verify skill's helpers against a stub server built from D1, and all passed. It found that the quoted event ran past 8000 characters and that the verify skill had no webhooks feature.
- verify-review-1 ran the multi-role review. The CLI ignored Ctrl-C and SIGTERM while it waited on an open stdin, and the plugin rendered `task_created` as an answer. It raised the `verdict_changed` wake-up as a question for a person.
- verify-spec-2 and verify-bars-2 checked fix 1 row by row and ran mutations on the 422 fallback, the cached ids and the interrupt. They found that the requirement did not name the task line, that the hint always named `GOODFLOWS_URL`, that no test reopened a merged change request, that the 422 fallback matched nested keys, that the interrupt test could flake, and that a feature step could not be driven.
- verify-3 checked fix 2. Mutations confirmed the depth-1 key scan and the interrupt test. The only gap left was that no test covered an escaped quote in a cut 422 body.
- verify-4 checked fix 4 against the two requirements the person's answers changed. It ran the built binary at the 64 KiB boundary: 65,536 bytes of stdin passed the read, 65,537 bytes exited 2, and `yes |` exited 2 at once. A mutation that set the limit 100 bytes too low still passed every test. It also found that `docs/ampcode.md` promised a non-moving verdict "wakes nothing", which neither the code nor Amp's docs guarantee.

## The person's answers

The person answered both open questions, recorded as U6 and U7 in change.md, and both requirement texts changed to match.

- U6: a `verdict_changed` event whose `data.from` equals `data.to` appends nothing, and every wake-up message says the change request changed instead of saying a person acted. `verdict_changed` stays in the default types.
- U7: `cr webhooks add` refuses stdin that is not UTF-8 or longer than 64 KiB with exit 2 and sends nothing. It no longer cuts long input off and sends the rest.

## What was repaired

- Fix 1 closed 13 rows. It added the spec text for D16 to D18, raced the stdin read against the cancel signal, gave `task_created` its own line, bounded the quote to 8000 characters with a `[event truncated]` marker, added next steps to the errors, added tests for reload dedupe, a failed append and a single POST, and added `features/webhooks.md` to the verify skill.
- Fix 2 closed 6 rows. It named the task line in the spec (D19), made the hint name the configured `url_env`, added a merged, open, merged test, made the 422 fallback read only depth-1 keys of `errors`, made the interrupt test resend the signal until the child exits, and marked the no-filter events step as covered by a test rather than driven live.
- Fix 3 added a cut 422 case with an escaped quote. A mutation of the escape skipping fails it.
- Fix 4 applied U6 and U7. The plugin logs and skips a `verdict_changed` that did not move, and the message now opens with "The change request this thread is shipping changed." The CLI reads at most 64 KiB plus one byte and refuses anything longer. Tests cover the skip, the wording, input over 64 KiB and input that is not UTF-8. The `--help` text, README, `src/agents_guide.md` and `docs/ampcode.md` describe the new behavior.
- Fix 5 added a test that exactly 64 KiB of stdin is sent, which fails when the limit is set too low, and changed `docs/ampcode.md` to say a non-moving verdict appends nothing to the thread.

## Close gate

Both close runs passed, the second after fixes 4 and 5. `goodflows change validate` passed. The repository gate (`./target/release/goodflows`) passed fmt, clippy, test and doc. `node --test tests/amp-plugin.test.mjs` passed 37 of 37.

The open list also holds three verdict lines from the change request: approving the scenario set, accepting the one-way door, and the open items. A person decides these.

## Not verified

- The key that the real server's 100-webhook 422 puts its error under. No goodflows_web with add-project-event-webhooks exists yet, and the plugin assumes `webhooks`. If the server used `url`, `types` or `change_request`, the plugin would end the watch instead of retrying it.
- Scenarios 6, 7, 9 and 10. They need a real Orb thread and a deployed server with webhook routes, so they ran only in the plugin test host. This includes whether Amp wakes an idle thread for a delivery whose handler appends nothing.
- CLI scenarios 1 to 5, 8 and 11 against the real server. The verify skill's launch needs goodflows_web, so they passed only against the D1 stub.
- The release-scripts CI job, in the close gate. `scripts/test-release-scripts.sh` failed in this orb because its git has no `subtree` command. The branch changes nothing under `scripts/`.
