---
format: goodflows-verification/1
change: add-merge-queue-cli
base: 22b7ae6b072e85a12ed59c71c12a7d07419fd8e1
deltas:
  "merge-coordination": 95273e2e353d880abcc6a847b4aff965bf65669c22706259bb92f5499e1c38fb
files:
  "README.md": 4c62eb2fb7120f059effa6bfc3144834d4a1c2bc2ea11f8ca6091e0bfaadb594
  "src/agents_guide.md": d129df59fdd7e1af9dc40b4e7d15aff3e10736efbeb92e2676bf897326dfdbe7
  "src/change_requests/mod.rs": 3e25fb7bb7c3fc03b7c2caa4776e69959dd3c594b0c9ec528168bf267cd1eaef
  "src/change_requests/stored.rs": a516ef2b900db5c5689b30153c8cdff0fd5f2d9a3cb11d4ca2b5185d5c6e1af8
  "src/main.rs": f5e2b8c8b44677d0b1110aee830b2632d859adbbc6831f07333d70acde4e935b
  "src/output/change_requests.rs": f1f3c9eacea59036d368c65d8598a0c6c9cc7f715dc430cde5be71454a87a1f8
  "tests/change_requests.rs": 906d513b3cd63bdb50b9f4d44b89305c1269f66f21a9c76d26e4aee526b25771
open:
  - "Queue commands report the server's turn | question | .goodflows/build/add-merge-queue-cli/build-1.md | Without -n, queue join/leave/status/wait use the current branch's one draft or open change request, as other cr commands do; should the requirement say so? | Recommend: add \"without it they use the one draft or open change request of the current branch, as other cr commands do\""
  - "Wait confirms the original turn against current status | question | .goodflows/build/add-merge-queue-cli/build-1.md | Which code ends a wait whose bound entry_id comes back with a different head or target_branch? The build uses queue_replaced | Recommend: add \"A status entry with the bound entry_id but a different head or target_branch is a replacement too.\""
  - "scenario 1 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Isolated goodflows_web 19d8469 has no merge-queue routes (POST change-requests/1/merge-queue -> 404 NoRouteError); needs a server with add-merge-queue | Recommend: none"
  - "scenario 2 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Isolated goodflows_web 19d8469 has no merge-queue routes (GET merge-queue, GET/DELETE change-requests/2/merge-queue -> 404) | Recommend: none"
  - "scenario 3 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Isolated goodflows_web 19d8469 has no merge-queue or merge_queue_ready support (GET change-requests/2/merge-queue -> 404) | Recommend: none"
  - "scenario 4 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Isolated goodflows_web 19d8469 has no merge-queue routes; removal, absence, replacement unreachable | Recommend: none"
  - "scenario 5 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Isolated goodflows_web 19d8469 has no merge-queue routes and rejects queue_entry on merge-lease (HTTP 422 unknown field) | Recommend: none"
  - "scenario 6 | not_verified | .goodflows/build/add-merge-queue-cli/verify-qa-1.md | Step 1 passed; step 2 join while leased -> 404 NoRouteError on goodflows_web 19d8469 | Recommend: none"
  - "Wait confirms the original turn against current status (removal reason) | question | .goodflows/build/add-merge-queue-cli/verify-drift-2.md | When the matching merge_queue_removed event has no reason, the CLI's queue_removed error leaves reason out; the requirement says only \"(include reason)\". Should the requirement say so? (door is one_way, so this wire-field wording is yours) | Recommend: change \"(include `reason`)\" to \"(include the removal event's `reason`, and leave `reason` out when that event has none)\""
---

# Verification of add-merge-queue-cli

Round 3 of the verifiers ran after fix-2, against `git diff 22b7ae6b072e85a12ed59c71c12a7d07419fd8e1`. Rounds 1 and 2 found the issues that fix-1 and fix-2 repaired.

## What each verifier checked

- verify-spec compared each requirement in the merge-coordination delta (6 ADDED, 2 MODIFIED) with the code. Every requirement is built. `cr queue join`, `leave`, `status`, `list` and `wait` behave as the spec says, and `cr lease acquire --queue-entry` sends `queue_entry` only when the flag is given and explains a 409 `stale_queue_entry` without retrying. It ran `cargo test --locked --test change_requests -- queue lease_acquire slot` (12 passed) and `cargo test --locked --bin goodflows -- claim_passes every_command_help` (2 passed). It reported no rows.
- verify-drift checked the code against the spec over the whole branch. Decisions D8 and D9 record the only delta edits, and a requirement states each behavior fix-2 added or changed. It reported no rows.
- verify-bars checked the decisions, goals and test bars. The `by: user` decisions D3, D5 and D6 match the approved change byte for byte. No goal, non-goal or anti-goal is violated. Every Must scenario has a test that fails on a wrong implementation. It reported no rows.
- gs-review round 2 reviewed the fix-1 repair. All six round-1 findings are fixed. Its one new finding was that the wait help promised a removal `reason` the server may not send. fix-2 fixed the help text and the agents guide, and the spec wording is held for a person.
- verify-qa drove the six Must scenarios in qa-scenarios.md against an isolated goodflows_web server through the verify-goodflows-cli skill.

The full check gate (`./target/release/goodflows`: fmt, clippy, test, doc) passed at close.

## Not verified

The QA run left scenarios 1 to 6 not verified. The isolated goodflows_web checkout at 19d8469 has no merge-queue routes, so every `cr queue` request got a 404 `NoRouteError`, and its merge-lease endpoint rejects `queue_entry` with HTTP 422. Scenario 6 step 1 (a taken slot names its holder) passed. Its step 2 hit the same missing route. Running these scenarios needs a server with goodflows_web's add-merge-queue work.

## Open

The open list holds three spec-wording questions for a person and the six not-verified scenarios above.
