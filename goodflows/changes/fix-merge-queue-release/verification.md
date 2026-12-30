---
format: goodflows-verification/1
change: fix-merge-queue-release
base: 5014aab39eea4b3fc796d884986a93282b0e6f5a
deltas:
  "amp-plugin": 817196ed965577a9c5cfaa560e7abdd4a3474e5faff3aea1211347d8fcd5a9dd
  "change-merge": 7bd701a4e24aaae2d339fa89f234316dae9123911f4f35fcbe05f9668e63749d
  "merge-coordination": 2bf1de48caeb5c37eaca65f9a122d01ebb90cfc30bc0200c7f9fee3dab8a74e4
files:
  ".amp/plugins/goodflows.ts": 8aaeb54a4a5367e270e1689262cc9e6f2aa342e0491357e59fe292e810dc7644
  "cli/src/bundle.blood": 3320ac07068023d6114fd372f7691362705dfa102ee4f2305747b7ce52105fb2
  "cli/src/cr.blood": cb4f91fa6d87610d60f5fed12eb9c8aee9866454700150dcf7789f07378050a2
  "skills/gf-change-merge/SKILL.md": 86888eefcd94cf39b98810f572878319c66ccc9003f948bd60580f294559a70f
  "src/agents_guide.md": 54c5ba9576e36d7ebf5c7c1f1b0057aba262df7a2aec8d57cc4672011ee5f301
  "tests/agents.rs": fb5d816359a3f46f9cc333eddccf01a895378dde21a1a4ead65b843e5cfb6316
  "tests/amp-plugin.test.mjs": b478d18d7d35c9430e8b60c80236b9e776856642d0b56789564324f9ee72ca1c
  "tests/change_requests.rs": b6e6321c31a83eee47b0bf0bb78a72967f1ff68fff73321823265c6c693f3e05
open:
  - "Packaged handoff in two orbs | not_verified | .goodflows/build/fix-merge-queue-release/verify-qa-3.md | Scenario 5 (Should) has not been driven with two real Amp orbs and the packaged candidate; it needs a person to authorize the private test environment. | Recommend: authorize the live run once the corrected candidate SHA is sent"
---

# Verification: fix-merge-queue-release

The full check gate (`./cli/goodflows`, after `bash scripts/build.sh`) passed on this tree: lint, test and plugin. `node --test tests/amp-plugin.test.mjs` passed 110 of 110 after the last repair.

The plugin under test, `.amp/plugins/goodflows.ts`, is the fix-5 version byte for byte (sha256 `8aaeb54a…`). Fix-6 added a deletion of the webhook `add` returned when the save after it failed; round 7 found that this deletion could remove a webhook the thread already held, and fix-7 removed it again. Fix-7 kept three of fix-6's tests: a delivery to a store that becomes unreadable after load fails without a wake, a load registers no Amp webhook for the blocked store's owner, and a load that cannot write the cache logs one line per store. The reports below were written against the fix-5 plugin, so they describe the plugin as it stands.

## What each verifier checked

- **verify-spec (round 6, fix-5 plugin).** Each sentence of "A malformed watch container cannot swallow new registrations" holds in the code. Only an object with a map `threads` is accepted. Invalid JSON or an invalid container warns, starts empty and saves later writes. Any other read failure (EISDIR, EACCES, EIO) throws before any write, so the path is never deleted, renamed over or written, and `rm` is no longer imported. The tool says nothing was saved and names the path. Both watch tools read the store before `goodflows cr webhooks add`, so no GoodFlows webhook is created. Deliveries reject without a wake, and a load registers none of that store's watches. The one row, spec-1, noted a race: a path that turns unreadable between the pre-check and the save leaves a webhook on the server that the plugin never recorded. Fix-6 addressed it, and fix-7 took that repair back out after round 7 showed it could delete a webhook the thread still used. The race stays open, and the plugin rejects with the unsaved-path message in that case.
- **verify-drift (round 6).** Every behavior of the fix-5 code is stated by the amp-plugin requirement. D5 records the builder's edit to that requirement (`by: agent`, "Found while building:") and is cited on its Refs: line. No rows. Round 7's drift-1 described fix-6's deletion, which fix-7 removed.
- **verify-bars (round 6).** No `by: user` decision exists or changed. D4, D5 and D6 are `by: agent`. G3, N1, A1 and the person's constraint that an unreadable path is never written all hold. The read-failure tests fail on the mutations they target. The one gap, that no test asserted the delivery and load halves, is now covered by the tests fix-7 kept. `goodflows change validate` passed.
- **gs-review (round 6).** The reviewer found the fix-5 code correct in every case it drove. It asked for two tests, one for a load that cannot write the cache and one for a delivery to an unreadable store, and both are in the suite. Round 7's review covered only fix-6's deletion, which is gone.
- **verify-qa, scenario 4 (verify-qa-s4-3, fix-5 plugin).** This run used an isolated GoodFlows Web server (run `20261230T141449Z-1c567ea`) and passed all 20 cases: 8 damaged seeds for each store and 4 unreadable paths (a directory and a mode 000 file for each store). Unreadable paths kept their bytes, mode and inode. Their tools rejected, naming the path. The server got no webhook for the damaged store, and the other store stayed intact. After the path was removed, registration worked again. The marker never appeared in any output. verify-qa-s4-1 drove step 2's four concurrent registrations by two owners in one load, plus the deduplicated change request and change wakes, and passed. verify-qa-s4-4 ran the same cases against the fix-6 plugin and also passed.
- **verify-qa, scenario 2 step 1 (verify-qa-s2-1).** This run drove the real Blood CLI against a loopback 409 fixture. `not_open`, `not_mergeable`, `stale_head` and the unknown `something_new` each printed `cr acquire failed: conflict (HTTP 409):` followed by the server body, with exit 1 and no contention wording. The `slot_taken` control kept its contention message. Each command made one POST and did not retry.
- **verify-qa, scenarios 1 to 3 (verify-qa-1, verify-qa-2).** On the real server, scenario 1's holder-known, holder-unknown and stale-queue-entry messages matched the scenario. Scenario 2's release, heartbeat-after-expiry and resolution-after-release failures printed as server errors. Scenario 3 ran the installed heartbeat loop and its review checks: only the current lease's dedicated refusal routed to review, ordinary conflicts retried once or ended as a lost lease, and nothing was pushed.

## Not verified

- **Packaged handoff in two orbs (scenario 5, Should).** Nobody has driven it with two real Amp orbs and the packaged candidate, because a person has to authorize the private test environment first (held.md, verify-qa-3.md).
