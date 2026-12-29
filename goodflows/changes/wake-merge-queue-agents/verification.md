---
format: goodflows-verification/1
change: wake-merge-queue-agents
base: 22b7ae6b072e85a12ed59c71c12a7d07419fd8e1
deltas:
  "amp-plugin": 4319da819c5943bdb3988d0a7ac080576a63dc9b8fc854fdfd62ec9bf695a208
  "change-merge": 9c706c7f2c54616049eabac3b05d4a161c26bc2bd21a0309bcbb2ecd66b3b707
  "change-skills": 1d1b8a5a099ce9a7c1f4de59eacb2807649a15970f5a19241764d35d11f07e2e
files:
  ".agents/skills/verify-goodflows-cli/SKILL.md": 646424dc46ec9c94f84916fffba9c6284d5cf5df8f0ceb74114389b76695f283
  ".agents/skills/verify-goodflows-cli/features/README.md": 91059d52063356fc5c37012dde38dc3e0e79decf571fdb9fb15b45ad6add00a3
  ".agents/skills/verify-goodflows-cli/features/skill-sessions.md": f51fe5102b7fc7dfd0b7a574513792e09f1e7250057297ea0f84d866221cf666
  ".agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli": d86c4480102aec2490187a766c9ac4b25c84cdf463192e61b032dcd0bdcc1b57
  ".amp/plugins/goodflows.ts": cdce9cf622cac21815a0782c67dca19160c260fdbe61a20b9543d11e09a777fc
  "docs/ampcode.md": 04b8df55fba1c1973a1d30940bc95d79c0d238a8295110f4c67f7537e89e9483
  "skills/gf-change-build/SKILL.md": 9ff733bb4e28617e898f2ff9d34396b3177cb54432e7ba955594d7cf2a0c8d58
  "skills/gf-change-land/SKILL.md": 321eb85581ff400b2e6619f95da2b5c37882e01ce705fca941062213c3c5184a
  "skills/gf-change-merge/SKILL.md": b4e812e7c2651b778d02ed44c5b1bc7261a07b03e2adc018eff5736d6473865f
  "tests/agents.rs": cc7c6b21cf6e4f180c954b21471208b43793aa4873c26490d272a9c3a7784318
  "tests/amp-plugin.test.mjs": 26ddbd36eef63a949646e35f242dfd4225d73a483b5267359d8bcd53d9d854da
open:
  - "scenario 9 | not_verified | .goodflows/build/wake-merge-queue-agents/build-1.md | Needs a real Amp orb that sleeps and a webhook-reachable disposable server; the simulated host cannot suspend or wake an orb | Recommend: none"
---

## What was verified

The spec check (verify-spec-1) walked every requirement in the amp-plugin, change-merge and change-skills deltas against the plugin and the three skills and found each one built. It also confirmed the installed skill copies match `skills/`.

The drift check (verify-drift-1) diffed each delta against version 4 and confirmed every edit is recorded as a cited decision. It walked the plugin and skill behavior back to the specs and raised three rows on how an ended or replaced attempt treats its queue entry.

The bars check (verify-bars-1) compared the code with decisions D1 to D6, the goals, non-goals and anti-goals, and the left_to_builder items. It found the decisions followed and N1 not built, and raised rows for missing test assertions, stops that did not name a next step, a missing scenario 2 recipe, and the deleted `attempt.json` after a merge.

The review check (verify-review-1) turned the gs-review report (gs-review-1, second opinion from a different vendor) into rows, spot checked the confirmed findings against the files, and routed three of them to a person: the default watch types on a server without the queue, an entry-scoped queue leave, and an owner for `attempt.json`.

Recheck 2 (verify-recheck-2) confirmed all 31 rows of the first findings fixed after fix-1 and raised one spec lag and three drift suggestions. Recheck 3 (verify-recheck-3) confirmed those four and the eight QA harness rows fixed after fix-2, with no rows left.

QA run 2 (verify-qa-2) drove Must scenarios 1 to 8 through the verify-goodflows-cli skill against isolated goodflows_web servers in three launches. All eight passed, and the run found eight recipe and harness defects. QA run 3 (verify-qa-3) drove the repaired recipes exactly as written. All eight passed again, with one recipe cleanup step left that failed with HTTP 404. QA run 4 (verify-qa-4) checked the fix-3 wording of that step against the recorded run evidence and found no rows.

The first server grade counted scenario 7 as not run, because the drive used three run folders for one intent set. The verify skill gained `relaunch`, so one drive is one run folder: it starts a new isolated instance in the same folder and keeps one results list. QA run 5 (verify-qa-5) drove Must scenarios 1 to 8 in one folder, `.verify/goodflows-cli/20261229T214641Z-3a8fb8e`, with two relaunches and one finish, and all eight passed.

The QA runs used scripted `cr queue` and claim replies from the verify session stub and the simulated Amp host, because the queue server and the `cr queue` CLI are built in parallel by add-merge-queue and add-merge-queue-cli. The plugin ran as real code inside the simulated host.

A read-only check against the real CLI at 9ed057d and Web at 48fa4ae found that the skill expected queue codes from `cr queue status` and acquire codes that the CLI reports as runtime messages. The skill now classifies by the real messages, treats a status of `data: null` as no entry (and as the consumed turn after a claim), and handles refused joins and unknown claim outcomes (D21 to D24). The verify harness now runs the real CLI against an isolated 48fa4ae server and scripts only races, lost answers and late events. QA run 6 (verify-qa-6) drove Must scenarios 1 to 8, all passed, in one run folder, `.verify/goodflows-cli/20261229T230224Z-a275e5d`, before the last small rule fixes (fix-6 and fix-7), which the next drive covers.

The full check gate passed at close: `cargo fmt --check`, clippy, the nextest suite, `cargo doc`, and `node --test tests/amp-plugin.test.mjs`.

## Not verified

Scenario 9 (Should) was not run. It needs a real Amp orb that sleeps and wakes and a webhook-reachable disposable project, and the simulated host cannot suspend or wake a thread.
