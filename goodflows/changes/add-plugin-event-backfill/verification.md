---
format: goodflows-verification/1
change: add-plugin-event-backfill
base: cea4a33e2af0f208e832d18fb748f428343c24e1
deltas:
  "amp-plugin": a6642affb75b53b3396b0420571d9960abc826b66deef320a61faf8c58594085
files:
  ".amp/plugins/goodflows.ts": 0e03b027199136bb1854a755c86d837ba9ebf99aae9ebe65707b76f3f286c7d8
  "tests/amp-plugin.test.mjs": 3bb3b0b13dd2526d394b58901ff551c297064a3b130b3cc286affae01d4fe5c7
open:
  - "A long gap appends one resync message | question | .goodflows/build/add-plugin-event-backfill/verify-review-1.md | If the webhook stayed active while the orb was down, GoodFlows' pending live retries of events a resync message already covered each wake the thread again after it. Should the live handler skip events inside a range a resync message covered? That adds an exception to the durable requirement \"A delivery wakes the owning thread once per event\". | Recommend: yes, keep the covered id range per watch and have live delivery skip events in it"
  - ".agents/skills/verify-goodflows-cli/features/README.md | question | .goodflows/build/add-plugin-event-backfill/verify-qa-1.md | The verify skill's feature map has no feature for the plugin's load-time restore and backfill. Add one now, or in the separate feature-paths change that was already deferred? | Recommend: defer to the separate feature-map change"
  - "scenario 1 | not_verified | .goodflows/build/add-plugin-event-backfill/verify-qa-1.md | Steps 1-3 need a revoked sk_ key, a dashboard answer and a reload in a real Orb thread; only stand-ins ran | Recommend: drive by hand in this Orb once the change request is open"
  - "scenario 2 | not_verified | .goodflows/build/add-plugin-event-backfill/verify-qa-1.md | Steps 1, 2 and 4 need plugin reloads in a real Orb thread and a dashboard answer; only stand-ins ran | Recommend: drive by hand in this Orb once the change request is open"
  - "scenario 4 | not_verified | .goodflows/build/add-plugin-event-backfill/verify-qa-1.md | Step 1 needs cr webhooks delete, a dashboard answer and a reload in a real Orb thread; only a stand-in ran | Recommend: drive by hand in this Orb once the change request is open"
  - "2000-run cap on a watch's appended ids | question | .goodflows/build/add-plugin-event-backfill/verify-review-3.md | After more than 2000 separate stretches of live deliveries on one change request between two loads, interleaved with other change requests' events, a later load can count the newest as missed and send a false resync message (3100 interleaved live events gave a false \"100 events\" at load 3). State that bound in the requirement, or drop the cap and keep the plugin's state unbounded until the next load prunes it? | Recommend: state the bound in \"A long gap appends one resync message\" and record it with D13"
  - "D15 duplicate over stall | question | .goodflows/build/add-plugin-event-backfill/verify-repair-5.md | D15 lets a backfill take over another backfill's claim after 60 s, so a disposed instance's stuck append that later lands appends the event twice, which anti-goal A2 names. The only alternative found is a watch that stalls until the process restarts. Accept the rare duplicate? | Recommend: yes, accept a rare duplicate over a permanent stall"
---

# Verification: add-plugin-event-backfill

The full check gate passed on the final tree: fmt, clippy, test and doc (`./target/release/goodflows`, 4 passed). `goodflows change validate add-plugin-event-backfill` reported ok.

## What each verifier checked

- **Spec to code (verify-spec-1).** Read `restore`, `restoreOne`, `backfill`, `deliver`, the webhook handler and the watch tool against the four ADDED `amp-plugin` requirements and the three durable ones. Checked the retention regex against the CLI message in `src/change_requests/mod.rs`. The plugin suite passed 50 of 50.
- **Code to spec (verify-drift-1).** Mapped each behavior in the diff to the requirement that states it. It found one partly stated behavior, events before the webhook's `inserted_at` being passed over, which the build later added to the requirement text.
- **Decisions and bars (verify-bars-1).** Checked decisions U1 to U8 and D1 to D10, the goals, non-goals and anti-goals against the code. Confirmed that `change.md` differs from `change-approved.md` only by agent decisions.
- **QA (verify-qa-1, verify-qa-2, last run `.verify/goodflows-cli/20261202T111558Z-cea4a33/`).** Drove the scenarios in the plugin test host and its fake server. Round 1 also ran a stand-in for scenario 1 against an isolated goodflows_web. In the last run, scenarios 3, 5, 6 and 7 passed, and the builder's suite passed 62 of 62.
- **Production review (verify-review-1, verify-review-2, verify-review-3).** Ran the gs-review steps in this session, with no second model available. Probe tests run against the real plugin and the real `goodflows` binary confirmed each finding. The reviews found duplicate wakes, lost state writes between plugin instances, an overflowing per-watch id list, and false resync messages. Fix rounds 1 to 3 repaired them.
- **Repair checks (verify-repair-2 to verify-repair-6).** Checked each fix round against its findings with probes and mutants. Each new test fails on the mutant it guards against. Repair 6 found every row fixed. Its six probes all passed, and the suite passed 69 of 69. No requirement body and no `by: user` decision changed, and `qa-scenarios.md` kept sha256 44ec2e02...6d80.

## Not verified

- **Scenario 1**, steps 1 to 3. They need a revoked `sk_` key, a person answering on the dashboard and a plugin reload in a real Orb thread. A test-host stand-in passed.
- **Scenario 2**, steps 1, 2 and 4. They need plugin reloads in a real Orb thread and a dashboard answer. Every step driven in the test host passed, step 3 included.
- **Scenario 4**, step 1. It needs `cr webhooks delete`, a dashboard answer and a reload in a real Orb thread. Step 2 and a test-host stand-in for step 1 passed.

The open list also holds four questions for a person: whether live delivery should skip events a resync message covered, where the verify skill's feature for the backfill goes, the 2000-run cap, and D15's choice of a rare duplicate over a stall.
