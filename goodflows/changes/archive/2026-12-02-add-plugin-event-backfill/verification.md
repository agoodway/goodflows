---
format: goodflows-verification/1
change: add-plugin-event-backfill
base: cea4a33e2af0f208e832d18fb748f428343c24e1
deltas:
  "amp-plugin": 3ed78ca45520f58aadff893595676e73e4d0a4a1ae7a42d914f58120a45c6b41
files:
  ".amp/plugins/goodflows.ts": 0e03b027199136bb1854a755c86d837ba9ebf99aae9ebe65707b76f3f286c7d8
  "tests/amp-plugin.test.mjs": 3bb3b0b13dd2526d394b58901ff551c297064a3b130b3cc286affae01d4fe5c7
open: []
---

# Verification: add-plugin-event-backfill

The full check gate passed on the final tree: fmt, clippy, test and doc (`./target/release/goodflows`, 4 passed). `node --test tests/amp-plugin.test.mjs` passed 69 of 69. `goodflows change validate add-plugin-event-backfill` reported ok.

## What each verifier checked

- **Spec to code (verify-spec-1).** Read `restore`, `restoreOne`, `backfill`, `deliver`, the webhook handler and the watch tool against the four ADDED `amp-plugin` requirements and the three durable ones. Checked the retention regex against the CLI message in `src/change_requests/mod.rs`.
- **Code to spec (verify-drift-1).** Mapped each behavior in the diff to the requirement that states it. It found one partly stated behavior, events before the webhook's `inserted_at` being passed over, which the build later added to the requirement text.
- **Decisions and bars (verify-bars-1).** Checked decisions U1 to U8 and D1 to D10, the goals, non-goals and anti-goals against the code. Confirmed that `change.md` differs from `change-approved.md` only by agent decisions.
- **QA (verify-qa-1, verify-qa-2, last run `.verify/goodflows-cli/20261202T111558Z-cea4a33/`).** Drove the scenarios in the plugin test host and its fake server. Round 1 also ran a stand-in for scenario 1 against an isolated goodflows_web. In the last run, scenarios 3, 5, 6 and 7 passed.
- **Production review (verify-review-1, verify-review-2, verify-review-3).** Ran the gs-review steps in this session, with no second model available. Probe tests run against the real plugin and the real `goodflows` binary confirmed each finding. The reviews found duplicate wakes, lost state writes between plugin instances, an overflowing per-watch id list, and false resync messages. Fix rounds 1 to 3 repaired them.
- **Repair checks (verify-repair-2 to verify-repair-6).** Checked each fix round against its findings with probes and mutants. Each new test fails on the mutant it guards against. Repair 6 found every row fixed, and its six probes all passed.

## Scenarios 1, 2 and 4

tbrewer chose to run every acceptance scenario in the plugin test host, so `qa-scenarios.md` now writes scenarios 1, 2 and 4 for it. They no longer need a revoked key, a dashboard answer or a real reload. Each step has a test in `tests/amp-plugin.test.mjs`, and all of those tests pass:

- Scenario 1 runs in "backfill scenario 1". The webhooks are disabled, and the answer_recorded and task_created events each get one late message at the next load. The answer_withdrawn event gets none.
- Scenario 2, steps 1 to 3, run in "backfill scenario 2". Step 4 runs in step 2 of "backfill scenario 5: a long gap appends one resync message, once", which calls the watch tool with other types and finds no second resync message.
- Scenario 4 runs in "backfill scenario 4". With the webhook of 42 deleted and 43 merged, no message is appended and the server gets no events read for either.

No check is left not_verified.

## Questions answered

tbrewer answered the four open questions:

- Live delivery skipping events a resync message covered is deferred to a follow-up change (N5).
- The verify-skill feature for the backfill goes in the separate feature-map change (N7).
- The 2000-run bound on a watch's appended ids is deferred to a follow-up change (N6).
- D15's rare duplicate is accepted over a stall (U9, cited on two Refs: lines).
