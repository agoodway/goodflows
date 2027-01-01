# goodflows CLI verification map

This directory is the maintained source for verifying the goodflows CLI's server commands against a real GoodFlows Web server. Read this index before driving, then use the matching feature file as the recipe.

## Baseline preconditions

- Launch with `eval "$(.agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli launch)"` from this repository's root, with `GOODFLOWS_WEB_DIR` naming a set-up goodflows_web checkout. This exports `RUN_ID`, `GF_URL`, `GF_RUN_DIR` and `GF_CHECKOUT`.
- `C=.agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli` is set in the shell.
- `$C doctor` prints only `ok` lines.
- The project is new: no change requests, no review policy (version 0), no feature index, no verify runs.
- The scratch checkout is on `feat/verify`, one commit (`add login`, adding `lib/login.ex`) ahead of `main`, and `main` is pushed to `origin`.
- Never drive a server this run did not launch, and never with the production key. Rotate or revoke only the run's disposable key, with `$C key` (see SKILL.md).

## Driving conventions

- Start each recipe from the baseline unless it says it builds on another. Recipes that build on [Change request lifecycle](./change-request-lifecycle.md) say so; drive that one first in the same run.
- To drive the whole map, use three launches. In the first, drive in this order: Change request lifecycle through **Status and verdict**, Scenario sets, Verify runs, Review policy except **Calibration**, Review and events through **Lease**, Change request webhooks, Review policy's **Calibration**, Review and events' **Merged**, then lifecycle's **Parent and retarget**. Calibration and Merged both merge change request 1, and Calibration needs `cr ready` first, so it goes before Merged. Drive Diff-only change requests and Stored changes in their own launches.
- Run the CLI through `$C cli <name> …` or the recipe's isolated `$C review <name> <mode> …`, git through `$C git …`, and server reads through `$C api …`.
- Treat every command and file body as literal. File bodies are written into `$GF_CHECKOUT` with `cat >… <<'EOF'`; substitute `$HEAD` (the output of `$C git rev-parse HEAD`) where a recipe names it.
- Assert on `--json` output with `jq` on `$GF_RUN_DIR/cli/<name>.stdout`; capture the same command's text output once.

## Proof and skip reporting

- CLI proof is the saved command, stdout, stderr and exit code.
- Every mutation also needs a second view: an `api` read of the stored record, a file in the checkout, or `git ls-remote`.
- Record each driven sub-feature with `$C record <id> "<entry point>" <pass|fail> <artifacts...>`; in a run launched with `--scenarios <file>`, also record each scenario with `$C result <id> <passed|failed|not_run> [evidence...]`. Then run `$C finish`, which writes the `verify-run-notes/1` front matter and validates the folder.
- When the server refuses a request, record `fail` with the CLI's message and the matching line from the server log in goodflows_web's run folder. Do not change the recipe's files to get past it.
- Report an unreachable path with the attempted command and the unmet precondition. Do not report a skipped entry point as verified through another path.

## Feature entry contract

Each feature file starts with `paths` front matter (the source globs `features sync` maps to it, per `feature-file/1`), then an H1 title and one paragraph describing the behavior a user (usually a coding agent) sees. It then has exactly four H2 sections in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with control-goodflows-cli`, and `Gotchas`.

## Features

- [Production review](./production-review.md) covers the installed gf-review coordinator and gf-change-build rounds, with synthetic providers and an isolated Web project. Use a fresh launch for the linked draft.
- [Native skill operations](./native-skills.md) covers upgrade, review, recovery, staged resume and offline replay in disposable Git repositories. No Web launch needed.
- [Code reviews](./code-reviews.md) covers reviewer preferences, offline `code-review/1` validation and `cr code-reviews upload|list|show`, including lost replies and restricted reads. Drive it in its own launch because it advances the head and closes the draft.
- [Change request lifecycle](./change-request-lifecycle.md) covers `cr path`, `cr validate` of a claims file, `cr open` before code and from a claims file, `cr claims`, `cr push`, `cr ready|draft|close|reopen`, `cr status`, `cr verdict`, `cr parent` and `cr retarget`.
- [Scenario sets](./scenario-sets.md) covers `cr validate` of a set and `cr scenarios upload|approve|reject|diff` for an intent set approved before code.
- [Diff-only change requests](./diff-only.md) covers a change request with no linked change under `scenarios.diff_only = "weakening"`: the default diff set path, `cr scenarios list`, `cr scenarios diff --source diff` against the baseline, accepting a weakened diff set through `cr answer`, and a docs-only push. Drive it in its own run.
- [Verify runs](./verify-runs.md) covers `cr validate` and `cr runs upload` of a `.verify` run folder, with and without evidence files.
- [Review policy](./review-policy.md) covers `policy get|set|history`, `features validate|sync`, how a policy version changes the verdict, and `cr defect` with `policy calibration`.
- [Stored changes](./stored-changes.md) covers `change new|push|list|show|versions|pull|delete` on a server with the stored-changes and change-state routes, a change's `links` of tickets and threads, and `change push|list` against `$C old-server`, a stub of a server without them. Drive it in its own run: it links change request 1 to `add-login`.
- [Change board](./change-board.md) covers `change move|set|tags|moves|specs push`, `change list`'s work-field filters, and `change archive` validating through the server, on a goodflows_web main checkout with the change-state routes. Drive it in its own run.
- [Review and events](./review-and-events.md) covers `cr review`, `cr answer`, `cr reapply`, `cr tasks`, `cr wait`, `events` with and without `-n`, `cr lease` and `cr merged`.
- [Orchestrator decisions](./orchestrator-decisions.md) covers `cr questions` with `add` and `answer`, `cr merge-approval` with `record`, their refusals, the two events through the plugin, the policy's `[orchestrator]` section, and the setup for driving the gf-* skills on recorded decisions (follow-orchestrator-decisions). Drive it in its own run.
- [Change request webhooks](./webhooks.md) covers `cr webhooks add|list|delete` with the URL on stdin, and the one-time signing secret, on a server with the webhook routes.
- [Skill sessions](./skill-sessions.md) covers driving the gf-* skills (gf-change-write, gf-change-build, gf-change-land, gf-change-merge, gf-change-request) end to end with `$C session`, one recipe per Must scenario of run-gf-skills-on-server-changes (skill-1 to skill-8) skill-9 for a refused relayed planning answer, and skill-10 to skill-12 for gf-change-write's over-spec checks and its handover of warnings, proved by the server and git state each session leaves. Recipes 2 to 6 build on 1 in one run; drive 7, 8 and 9 each in their own run, and 10 to 12 together in one. It also holds gf-change-merge's merge queue recipes for wake-merge-queue-agents (merge-queue-1 to merge-queue-8; recipe 7 and recipe 8 (3) each in a launch of their own), which script the queue commands with `session stub queue` and play the Amp plugin with `session amp`, proved by the `session calls` log, the transcript and the remote's refs. Its change type recipes (change-type-3 to change-type-7, one per skill scenario of support-change-types) run on the scratch app of `session app`, a script with a real bug; 3, 4 and 7 each need an instance of their own, and 6 follows 5.
