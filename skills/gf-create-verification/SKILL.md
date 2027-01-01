---
name: gf-create-verification
description: Creates project verify-<app> skills, controls and feature journeys and exercises the whole selected application. Use to add verification, migrate a legacy driver with consent, or initialize several apps in a checkout.
---

# Create project verification

Use `gf-verify` for every drive, including exploratory probes. Read its safety rules before launching anything. Work locally from installed skills and project tools. No server account or separate skill collection is required.

## Choose controls

Find apps from manifests, workspaces, build targets, launchers, tests and documentation. Confirm ambiguous selections. Keep compatible `verify-<app>` skills. For an existing gap, show the proposed addition and preserve custom instructions, fixtures and helpers. Change an existing driver only with consent. Ask before adding application dependencies, external services, paid provisioning or charges. If permission or a prerequisite is missing, still write the controls and name exactly what is unavailable.

Create one project skill per selected app under the active project skills root, alongside the installed skills. Give `verify-<app>/SKILL.md` matching `name` and a description naming the app and when to use it. Include exact working directories and commands to prepare and verify an isolated target, seed and reset disposable data, launch, wait for readiness, interact, observe, filter output and clean up owned resources even on failure. Name the map directory and missing prerequisites. Put useful project-local fixtures or helpers next to the skill. Delegate execution, resume and results to `gf-verify`; when called by that runner supply controls directly rather than recursing.

For additive edits send `{"version":1,"action":"adopt","data":{"skills":".agents/skills","driver":".agents/skills/verify-app/SKILL.md","addition":"Run via gf-verify.","consent":false}}` on stdin to `goodflows skills run verify --json`. Set `skills` from the trusted active project installation of `gf-verify`, not from the proposed driver. Use project-relative paths for both fields. Substitute the reviewed addition (whole document for a new skill). Preview first. Only with consent repeat with `consent:true` to append missing content.

Choose any programmatic interface the app supports. Examples:

- Web: isolated browser profile, stable roles and names, rendered state after reload. API: local listener, status and allowlisted response fields, then a read-back.
- CLI: temporary home and store, arguments or stdin, exit status, filtered output and file effects. Library: a small consumer calling the public API in a disposable process, checking returns, errors and persisted state.
- Desktop: disposable profile and accessibility tree or native test hooks, window state after interaction. Native iOS: simulator and UI tests or accessibility automation. Android: emulator or disposable test device and instrumentation or UI automation. Verify backend routing before opening either mobile app; a simulator alone does not isolate effects. Never describe browser emulation as a native drive.

## Full inventory and proof

Use this section also for an explicit full audit. Work beyond the diff: enumerate routes, menus, commands and help, public exports, screens, roles, flags and integrations from source, existing tests, docs and live exploration. Reconcile the lists, including hidden and unavailable branches. Report discovery gaps and progress as you finish each app and journey. Run through the entire inventory without a cost-estimate pause; the permission rules still apply.

Read `goodflows schema show feature-file/1`. Write or reconcile a recipe per feature in `features/` or the project's named map. Keep stable IDs, unique across all apps, and relevant repository-relative source globs including shared code. Include each entry point, preconditions, concrete steps, observable outcomes and gotchas. Keep the expected behavior when the app fails. Follow `gf-maintain-verification`'s map discovery rule and validate all directories together, fixing errors and skipped journeys.

Have `gf-verify` attempt every journey, not a sample, using standalone mode. Compare the inventory to the results by ID, including unavailable apps. Return generated paths, progress totals, passes with evidence, observed failures, unverified journeys with the missing prerequisites and any areas you could not discover. Do not claim complete verification with gaps. Leave publication to the caller.
