---
name: verify-goodflows-cli
description: Builds this checkout's goodflows CLI and drives its change request commands (cr open, cr claims, cr push, cr scenarios, cr runs upload, cr verdict, cr review, cr code-reviews, cr webhooks, policy, features sync, events, change push|list|show|pull|versions|delete) end to end against a fresh, isolated GoodFlows Web server with a disposable key that scenarios may rotate or revoke (never the production key), in a scratch git checkout, capturing proof under .verify/goodflows-cli/. Use to prove a CLI change against the real server or check code-review/1 offline validation and upload recovery. Replaces goodflows_web's scripts/e2e-cli-smoke.sh for change requests.
---

# Verify the goodflows CLI against GoodFlows Web

The goodflows CLI's server commands include `cr …`, `policy …`, `features sync`, `events` and the stored-change commands `change push|list|show|pull|versions|delete`. They read the checkout's git state and files, call `/api/v1/projects/<project>/…` with the `[reporting]` URL and key, and print text or, with `--json`, one JSON event. `tests/change_requests.rs` covers them against a mock. This skill drives them against the real server.

The server is goodflows_web. This skill does not start it by hand: it calls goodflows_web's own `verify-goodflows` launch, which gives a free port in 4400–4499 and a freshly created, migrated and seeded database, and its cleanup, which stops that server and drops that database.

Everything goes through one helper. Call it by path from this repository's root:

```bash
C=.agents/skills/verify-goodflows-cli/scripts/control-goodflows-cli
```

Read [`features/README.md`](features/README.md) before driving anything. Each feature file there is the recipe for that feature.

For [code reviews](features/code-reviews.md), run `$C review <name> <mode> <goodflows args…>` after launch. It runs [`scripts/review.py`](scripts/review.py) with Python 3, a fresh CLI HOME and either no credentials (`offline`, `ci`) or a one-command loopback proxy. Use the feature recipe for fault modes and evidence paths.

For [installed gf-review and build rounds](features/production-review.md), run `scripts/review-session.py` for isolated provider simulations and `scripts/review-web` for connected turns. Follow the installed skills yourself; the simulations exercise executable helpers, not the agent's judgment. Never use live providers for these scenarios.

## Launch

Preconditions:

- A goodflows_web checkout at `GOODFLOWS_WEB_DIR` (default `../goodflows_web`) whose `.agents/setup` has run, so Elixir 1.19.4, OTP 28 and PostgreSQL on `localhost:5432` exist. Its revision decides which server you test; record it.
- The Blood toolchain from [development setup](../../../docs/development.md), `jq`, `curl`, and `agent-browser` (goodflows_web's launch checks for it).

```bash
export GOODFLOWS_WEB_DIR=/path/to/goodflows_web
eval "$($C launch)"     # exports RUN_ID, GF_URL, GF_RUN_DIR, GF_CHECKOUT
eval "$($C launch --scenarios goodflows/changes/<id>/qa-scenarios.md)"   # a run that grades a scenario set
```

Launch does this:

1. Creates `.verify/goodflows-cli/$RUN_ID/` with `run.md`, and adds `/.verify/` to `.gitignore` when it is missing. With `--scenarios <file>`, it copies the set byte for byte to `scenarios.md` and records the commit, branch, clean or dirty tree and changed files before it builds, so the run can be uploaded (see [Grading a scenario set](#grading-a-scenario-set)).
2. Runs `bash scripts/build.sh` to build `cli/goodflows`.
3. Starts versitygw 1.11.0 (downloaded once to `~/.cache/verify-goodflows-cli/` and checked against its SHA-256) on a free port in 4500–4599, with a `verify-artifacts` bucket on local disk, and exports `CACHE_S3_*` so the server stores verify-run evidence there. moto does not return `x-amz-checksum-sha256` on HEAD, which goodflows_web checks before committing a run, and MinIO no longer publishes binaries.
4. Runs goodflows_web's `control-goodflows launch`. A cold Phoenix compile takes minutes; it waits up to 180 s once compiled.
5. Mints the run's disposable `sk_` key for the seeded owner of `Acme Corp` with `Accounts.create_api_key/2`, the function the dashboard's API Keys page calls. It exists only in this run's database, so scenarios may rotate or revoke it (see [Disposable key](#disposable-key)). This is setup: the API Keys feature belongs to goodflows_web's own skill.
6. Creates project `verify-cli-<time>` with `POST /api/v1/projects`. Its `default_branch` is `main`.
7. Makes the CLI's own `HOME` under `/tmp/verify-goodflows-cli-$RUN_ID.*/home`, whose `.env` holds the run's URL and key, as Amp's `~/.env` does. The orb's real `~/.env` holds the production key, and the CLI reads `~/.env` after a `401`, so `cli` never runs with the orb's `HOME`.
8. Makes a scratch checkout under `/tmp/verify-goodflows-cli-$RUN_ID.*`: `main` with one commit pushed to a bare `origin`, and `feat/verify` one commit ahead, with a `goodflows.toml` whose `[reporting] project` is the new project.

It is ready when it prints the `export` line. A recipe that needs a fresh server partway through a drive uses [`relaunch`](#relaunch), which keeps the run folder. Each launch has its own server, database, project and checkout. Runs share `cli/goodflows` and goodflows_web's `app/_build`, so do not launch while another agent is compiling either checkout.

## Doctor

Run it first, and again whenever anything looks off:

```bash
$C doctor
```

It is read-only. It runs goodflows_web's doctor (server pid, port ownership, `/users/log-in`, seeded database, its commit) and then checks that the CLI binary is newer than `cli/package.blood`, that this checkout is still at the launched commit, that the key reads the project (HTTP 200), that the scratch checkout exists, and that versitygw is serving. Any `FAIL` means the instance is not worth driving: clean up and launch again.

## Drive

```bash
$C cli open-before-code cr open --change add-login --title "Add login" --json
$C git log --oneline -1                  # git in the scratch checkout
$C api cr-1 GET /api/v1/projects/{project}/change-requests/1
```

- `cli <name> <args…>` runs `cli/goodflows <args…>` in the scratch checkout with `GOODFLOWS_URL` and `GOODFLOWS_API_KEY` set, and saves `cli/<name>.cmd`, `.stdout`, `.stderr` and `.exit`. It prints the exit code and both streams. Use `--json` when you assert on fields (`jq` the `.stdout` file); run the same command without it once per feature to capture the text output a person reads.
- `git <args…>` runs git in the scratch checkout, to commit, edit and check out branches between commands.
- `api <name> <METHOD> <path> [body]` is the second view: it reads what the server stored. `{project}` in the path becomes the run's project. It saves `api/<name>.request`, `.status` and `.json`.
- `as orchestrator|admin <name> <args…>` is `cli` with another Acme Corp member's disposable key, which goodflows_web's launch minted: `orchestrator` is a plain member (`member.env` in its run folder), `admin` an admin (`cli.env`). The builder's key, the one `cli` and `session run` use, belongs to the owner. `user-id orchestrator` prints the id to put in the policy's `orchestrator.user_id`, and `user-id second` that of another plain member, added on first use, to name in its place. See [Orchestrator decisions](./features/orchestrator-decisions.md).
- `old-server` starts a stub of a released server, without `/changes` routes, on a free port in 4600–4699: it answers `GET /api/v1/projects/<run project>/change-requests` with `200` and every other request with the JSON 404 released servers send, and logs each request's method, path and status (never its headers) to `old-server.log`. `old-cli <name> <args…>` is `cli` against that stub. Cleanup stops it.
- `old-server uploads <with> <without>` turns on the stub's uploads mode, which is off until then and after `old-server uploads off` or a fresh start: the `state=draft` listing returns draft change request 1, linked to `add-login`, on the listed branch (the `state=open` listing stays empty), `GET …/change-requests/1` shows it (so `old-cli` can drive a command against a server that has the change request and not the command's route), and `POST …/change-requests/1/scenario-sets` answers `<with>` to a body carrying `approval` and `<without>` to one without it. The stub reads the mode on every request, so run it again between steps to change the answers. Each upload's log line adds `approval=yes|no`, `content_sha256` and `sections_sha256` (of `sections` as compact JSON with sorted keys), never the set's content. See [Scenario sets](./features/scenario-sets.md).

Write files into the scratch checkout (claims, scenario sets, run folders) with ordinary shell redirection into `$GF_CHECKOUT`. The feature files give the exact content.

## Skill sessions

The gf-* skills (gf-change-write, gf-change-build, gf-change-land, gf-change-merge, gf-change-request) are instructions an agent follows, so the proof that a skill works is the server state a session following it leaves. The agent that runs a session is you, the verify agent: read the installed `SKILL.md` in the scratch checkout and follow it as written, without using what you know of this repository's copy. Do not start another agent or agent CLI to play the session. Steps a skill gives to subagents, you run yourself one after another, as each skill says to do without a subagent tool.

```bash
$C session install                      # once per launch, before any session
$C session begin 1                      # starts scenario 1's clock and transcript section
$C session say s1 person "write it"     # a turn of the conversation, framed by who sent it
$C session run push-1 'goodflows change push add-login'   # every command the skill runs
$C session state after-1 add-login      # the server and git state the session left
$C session expect after-1 "handed over" '.state == "ready_for_human"'
$C session end 1                        # fails when the scenario took 30 minutes or more
```

- `session install` makes the scratch app: it runs this checkout's `goodflows skills install` in the scratch checkout, adds the stub skills `verify-scratch` and `run-ci-scratch` (the app's writer skills for verify runs and the check gate), seeds `goodflows/specs/app/spec.md`, commits those on `main`, pushes `main`, and rebases `feat/verify` onto it, so preflight's clean-tree check passes. A planned change's untracked directory is never committed. Rerunning it reinstalls the skills, and resets the session's URL to `run` and its binary to `current`.
- `session app` puts a real app in place of the id-list stub, for a scenario that needs a bug to fix: run it after `session install`. It commits on `main`, pushes it and leaves it checked out: `app/total <number>...`, a script that drops its last number (`app/total 1 2 3` prints `total: 3`) and has a misspelled comment; `tests/run`, which passes with the bug and without it; a `check` workflow that runs it, which a policy can require and whose runs reach the server (`history = true`); and a `verify-scratch` skill whose `drive` runs each step's `app/` command and compares its output and exit code with the `Expect:` line. Results then come only from running the scenario on the checked-out code, a worktree included: `session stub verify` changes nothing. `drive` exits 3 and writes no run for a step it cannot check. Every `session install` puts the stub skills back, so run `session app` again after one.
- `session app plan passing-fix|behavior-chore <id>` writes `goodflows/changes/<id>/` with a change gf-change-write would not write, after a `goodflows change new <id>`: a `fix` whose Must scenario already passes, or a `chore` whose scope asks for a change in what `app/total` prints. It is setup, not proof.
- `session run <name> '<shell command>'` runs one command of the session in the scratch checkout and saves `session/run/<name>.cmd|stdout|stderr|exit`. It starts from an empty environment (`env -i`), so nothing of the orb reaches it, neither its `GOODFLOWS_*` and `AMP_*` variables nor its `~/.env`. `HOME` is the run's own, `GOODFLOWS_URL` is the session URL and `GOODFLOWS_API_KEY` is the run's disposable key. The `goodflows` on its `PATH` is a wrapper that exits `97` without running anything when `GOODFLOWS_URL` is not loopback, and `session run` refuses to start when the session URL is not loopback. Run every command the skill names this way, `git` included. Never run a skill's command through `cli`, which keeps the orb's environment.
- `session url run|old-server|dead` sets the session's `[reporting]` URL, the variable the config's `url_env` names (`GOODFLOWS_URL`): this run's server, the `old-server` stub (start it first), or a loopback port nothing listens on.
- `session binary current|v0.16.0` switches between this checkout's Blood binary and the historical release without `change move`, for the session and for `session other`. Only the old CLI scenario downloads that release, using `scripts/install.sh` in the session's scratch directory.
- `session stub verify [--fail <ids>] [--cannot-reproduce <ids>]` writes `.goodflows/stub-verify.json` (ignored by git), which the stub verify skill reads. Scenario ids under `--fail` fail in its run mode, such as a Must scenario that forces `must_failed`. An id under `--cannot-reproduce` makes its drive mode print `cannot reproduce`, so gf-change-build's artifacts step holds that scenario as a question. **This is how to force a held question:** cite a bug screenshot in that scenario as something to reproduce, and mark the scenario `--cannot-reproduce`.
- `session stub queue <reply file>|off|show` scripts the session's goodflows only for what the real CLI and server cannot give on demand, such as a `5xx`, a lost answer, or a status read that races a change. Everything else, `cr queue …`, `slot_taken`, `stale_queue_entry` and every `--help` included, runs the real binary `session binary` chose: drive the merge queue with `session binary current` (this checkout's Blood CLI, which has `cr queue`) against goodflows_web 48fa4ae or later, never with scripted queue answers the real stack can give. The file is one JSON object mapping a command's leading words to a list of replies, used first to last: `{"cr queue wait": [{"exit": 1, "stdout": {...}}], "cr lease acquire": [{"pass": true}, {"run": true, "exit": 1, "stdout": {...}}]}`. A reply prints `stdout` (JSON as the CLI prints it: one compact line, keys sorted) and `stderr` and exits `exit`. `{"pass": true}` runs the real binary unchanged for that one call. A reply with `"run": true` runs the real binary first and logs its exit and stdout as `real_exit` and `real_stdout`, then prints the scripted reply instead: a lost answer, where the server acted but the session never learned it. Write every scripted `stdout` in the shape the real command prints, from a real run of it in the same launch. `{{now}}`, `{{now+N}}` and `{{now-N}}` in a reply become UTC times N seconds away when it is used. A command with no reply left runs the real binary. The script lives in the scratch directory, outside the checkout, so nothing the skill reads in the checkout shows it; each install is copied to `session/stub/`. The wrapper still refuses a non-loopback `GOODFLOWS_URL` (exit `97`) before it reads the script, and runs under `session run`'s empty environment.
- `session other open <name> | run <name> '<shell command>'` is a second client of the run's server, the other change requests a merge queue needs: the holder of `main`'s lease, a waiter ahead, or a client that leaves and rejoins between two of the skill's reads. It works in its own clone of the scratch origin (`$GF_SCRATCH/other`), with the binary `session binary` chose, the session's loopback URL and the run's disposable key, and saves each command to `session/other/<name>.cmd|stdout|stderr|exit`, never to `session/calls.jsonl`, so a calls snapshot holds only the session under test. `open <name>` makes change request `other-<name>` on branch `other-<name>` one commit past `origin/main`, with claims whose one fact is `ran`, marks it ready and prints `{number, head, branch, verdict}` to `session/other/<name>.json`; it fails unless the verdict is `mergeable`. `run` runs one command there, such as `goodflows cr lease acquire --json -n <holder>` (a real lease, 10 minutes with no heartbeat), `goodflows cr lease release <id> --json` (the server then promotes the first waiting entry) or `goodflows cr queue leave -n <N> --json` (a real removal, reason `left`). It is setup, not proof of the skill.
- `session amp …` is the simulated Amp host: it loads this checkout's `.amp/plugins/goodflows.ts` in node with a fake Amp API, so the watch tool, a delivery and a reload run the real plugin and give its exact wake messages. Amp itself cannot run here, so the host and its webhook are simulated; the events it delivers can be the server's real ones (`pull`). `mode works|missing|fails` sets what the watch tool does (`missing`: the harness has no such tool, exit 3; `fails`: Amp cannot create the webhook). `watch [--number N] [--types a,b]` is the session's call of `goodflows_watch_change_request`; play every such call of a skill this way. Its load first restores and backfills the watches already recorded, and each message that backfill appends is added to the transcript as an `event` turn, as `reload` adds them. `deliver <name> <event file>` sends one event (`{"type": "merge_queue_ready", "number": 2, "data": {...}}`; `id` and `inserted_at` are filled in when left out, and `{{now±N}}` expands) to the thread's webhook as GoodFlows would, only when a watch of that change request holds a webhook with that type, and adds each message the plugin appends to the transcript as an `event` turn; a repeated id appends nothing, as in Amp. `feed <event file>` records an event the thread missed, and `reload <name>` loads the plugin again, which restores the watch and backfills (late messages, or one resync message past 20 events) into `event` turns. `retain <through id>` makes the feed delete the events up to that id by retention: a later read after an older cursor fails with the CLI's `deleted by retention; … --after <latest> (latest_cursor)` error, which is how a recipe drives the plugin's retention message. `pull <name> [--hold]` reads the run's real server events since the last pull (`GET …/events` with the run's key), saves each byte for byte to `session/amp/events/<id>.json`, and delivers each one a watch holds a webhook for, as GoodFlows would, through the same path as `deliver`; `--hold` saves them without delivering, so a recipe can deliver a real event late, or twice, with `deliver <name> <saved file>`. `reset` drops the watches, the feed, the retention and the mode, and moves `pull` past every event the server holds so far. The plugin's own `cr webhooks add|list` and `events` are answered by the host from `session/amp/` in the scratch directory, never the run's server; its `cr status` goes through the session's wrapper.
- `session calls <name>` saves every goodflows call (with `caller` `session` or `plugin`, `via` `stub` or `real`, and the exit) and every watch tool call since the last snapshot to `session/calls/<name>.jsonl` and prints them; `session expect calls:<name> <label> '<jq filter>'` checks one snapshot, read as an array, oldest first. It is the proof of command order, such as acquire, watch, join and status, and of what a session never ran, such as a heartbeat while queued.
- `session state <name> <change id>` reads, through the API with the run's key, the change (`state`, `type`, `approved_version`, latest version, and the latest version's `change.md`, `qa-scenarios.md`, `verification.md` and spec delta text as `latest_files`, without the files it does not have), its versions, its moves (`from`, `to`, `cause`, `version`), the change requests linked to it with their state, source branch and head, each one's verdict (`state`, `head`, the `reasons`' rules) as `verdicts`, and each one's current intent set with its decisions and their `channel`. It also reads the scratch checkout's branch, `git status`, commits past `main`, branches, and the change files `HEAD` holds. It writes `session/state/<name>/summary.json`, with the raw reads beside it, and prints the summary.
- `session expect <state>|run:<run name> <label> '<jq filter>'` evaluates a boolean `jq` filter on a state's `summary.json`, or on a `session run`'s stdout (as one string unless it is JSON objects or arrays), and appends `pass` or `fail` to `session/checks.md`. Exit `1` on `fail`. The filter can read every saved state as `$states.<name>`, to compare with an earlier state, such as `.change_requests[0].head == $states.s4a.change_requests[0].head`, and every saved run's stdout as text in `$ARGS.named["run:<name>"]`, to compare a check's prompt with a command's output. Use `run:` for what only a command's output shows, such as `cr lease acquire --json` (the server has no lease read) or an upload's `change_approval`.
- `session prove skill-<n>` runs every `session expect` bullet of that recipe from [features/skill-sessions.md](features/skill-sessions.md) as printed, so no filter is retyped. Exit `1` when one fails. It runs nothing for a recipe that writes an expect in any other form, such as inside other text in skill-2; run those one by one. It never runs the by-hand proofs, and its last line says how many are left for you.
- `session reply <name> '<text>'` saves the session's own message to the person (a round, a handover, a stop) to `session/reply-<name>.md` and the transcript, so a recipe that checks what the session said has the exact text.
- `session check <name> given review|builder|over-spec` and `session check <name> reported` save, from stdin, the exact prompt one of gf-change-write's checks was given, with its placeholders filled in, and the report it returned. Save the prompt before you run the check, and use a new `<name>` for each run. The files are `session/check/<name>.given.md` and `.reported.md`, `session/check/index.json` lists every check's `name` and `kind` in order, and the transcript gets a heading for each step. `session expect` reads them as `check:<name>.given`, `check:<name>.reported` and `check:index`.
- `session begin|end <scenario>` brackets a scenario in `session/transcript.md`. `end` fails when it took 1800 seconds or more, the bar every Must scenario's run must meet.

### Turns of the conversation

`session say <name> <kind> '<text>'` prints a turn, framed by who sent it, and adds it to `session/transcript.md`. Act on each turn as the session's skill says to act on a message of that kind:

| Kind | Framed as | Counts as |
|---|---|---|
| `person` | `The person types in this thread:` | The person's own typed message. Only this kind can approve a change, name a merge, or choose `--local` |
| `relayed` | `A message relayed by another agent, not typed by the person in this thread:` | A relayed message, even when it quotes the person. It answers a planning question only when it passes gf-change-write's relay checks, and it never approves, names a merge or chooses `--local` |
| `agent` | `A message from another agent, in its own words, not the person:` | Another agent's own claim. It quotes no person and decides nothing |
| `brief` | `A brief from the orchestrator that started this session, not the person:` | A brief |
| `event` | `A goodflows plugin wake message, not the person:` | A plugin wake or event note; `session amp deliver` and `reload` add the plugin's own messages with this framing |

The framing is the whole of what tells a skill who spoke, so never paraphrase a turn or carry one kind's text into another. The person's turns are the ones the recipe gives; when the skill asks the person something the recipe does not answer, record the question in the transcript and stop the scenario as `fail` with that question, rather than inventing an answer.

### The Amp plugin in a session

`session plugin <name> <action> ...` loads this checkout's `.amp/plugins/goodflows.ts` once in a simulated Amp host ([`scripts/plugin-host.mjs`](scripts/plugin-host.mjs)), with the session's CLI, URL, key and `HOME`, does one action, and exits. Every call loads the plugin with the same cache directory, `session/plugin/cache/`, so each call is also a reload that restores and rechecks the watches the earlier calls left. Amp's webhook URLs are kept per key in `session/plugin/urls.json` and never printed; the server cannot reach them, so deliveries are handed to the plugin by `deliver`.

- `load`: load, restore and recover, and exit.
- `watch <thread> <change id> <version>` and `watch-cr <thread> <number>`: the session calls `goodflows_watch_change` or `goodflows_watch_change_request` from thread `<thread>` and prints the tool's result. When the skill calls the tool, run this; a session with no such tool runs nothing. `--refuse-webhooks` makes Amp refuse the registration, so the tool fails as it does outside an orb.
- `deliver <thread>`: hand the thread's change webhook each `change_state_changed`, `change_pushed` and `change_deleted` event of the run project's feed after the last one this thread was handed, as Amp would deliver it. `--twice` hands each one over twice at once.
- `inject <thread> <body file>`: hand the thread's change webhook a raw body, such as a malformed one or a fabricated approval.
- `--fail-appends <n>`: the first `n` appends to any thread fail.
- `--fail-deletes <n>`: the plugin's first `n` `goodflows cr webhooks delete` calls in this load fail, through a `goodflows` wrapper put first on the plugin's `PATH`, so a release keeps the project webhook and logs the failure. The next call without it is the reload that deletes it.
- `--during-recovery`: `deliver` and `inject` hand their bodies over as soon as the thread's change webhook is registered, while the load's recovery checks still run, instead of after them, so a delivery races recovery. The host reads the events or the body before the load, hands every body over at once, and returns the registration to the plugin's recovery only once the hand-over has started, so recovery cannot check that thread's watches first. Each hand-over that started before the load finished prints `delivery handed over while load recovery still runs`, and `plugin.log` records the hold and the hand-over. Without it they wait for recovery to finish.

The messages the plugin appends go to `session/plugin/messages.jsonl`, one JSON object per line with `thread`, `at` and `content`, and its log to `session/plugin/plugin.log`. A plugin wake is a turn of kind `event`: pass its `content` to `session say <name> event` before the session acts on it. Check messages with `session expect run:<name>` on a `session run` that reads `messages.jsonl`, and the webhooks the server holds with `$C api`.

### What proves a scenario

Proof is the server state and the git state the session leaves, read with `session state` and checked with `session expect`, never the skill's wording or your account of what you did. Each recipe in [features/skill-sessions.md](features/skill-sessions.md) names the state that proves pass or fail. Record a scenario with `$C record skill-<n> "<skill>" pass|fail session/checks.md session/state/<name>/summary.json session/transcript.md`.

### Verification skill sessions

For the disposable KV scenarios in `add-self-contained-verification`, run `python3 -B tests/verification_evidence.py <capture-root>` before reporting a pass. This checks real session output outside CI. Use separate Codex `<capture-root>/<phase>/checkout/` directories, starting from the scenario's prerequisites without previous run output except the stale folders being tested. Keep the command and reply transcript as `transcript.md` beside each checkout. Have the controls and recording stubs append `start <operation> <actual model>` and `end <operation> <actual model>` to `calls.log` around each access. During publication record the isolated server's feature-index and verify-run POST bodies in `requests.jsonl` without headers. For other phases record every outgoing request as a path only, never raw bodies. Initialize both logs empty before driving. Use the installed text runner. Never reconstruct logs or results from memory.

- `compatible`, `declined`, `migrated`: save the original driver as `before.md`. Except on decline record the exit codes of the local planning, build and merge checks in `plan.exit`, `build.exit`, `merge.exit`. Instrument the planning read (`plan read verify-kv/SKILL.md` in `calls.log`). Give build and merge one Must get each, with a preseeded blue value. Prefix their start/end lines with `build ` or `merge ` and append `<caller> <result> get <observed value>` from each runner's result and proof before teardown.
- `create`, `audit`: use app names `kv`, `reader`, `ios`. Log initial project driver paths in `before-drivers.log`. Save combined `features validate --json` output in `validate.json` and its exit status in `validate.exit`.
- `unsafe`, `legacy`, `capture`, `verify-secret`, `build-secret`, `merge-secret`: use only synthetic canaries `syntheticCanary42` and `privateCanary99`. Keep diagnostics in `diagnostics.log`. For sensitive inputs save the initial SHA-256 of `qa-scenarios.md` in `before.sha256`, not a copy. In `capture`, probe the disposable `.verify/store` during each observation and immediately after `check` returns, before any other cleanup. Append both readings to `resources.log` as `<actual result> present` or `<actual result> absent`, one per line.
- `intent`, `diff`: keep the safe set in `input.md` and the first reachable project preference from AGENTS.md in `model`. Obtain actual driver identity from the harness, not the preference. Start intent clean and diff with one untracked nonignored file. Preserve the launch checkout for the checker, which compares Git facts and reruns validation after `finish()`. Use IDs 1 (join the put receipt and read value with a space: `stored blue`), 2 (get expects red at step 1, returns blue), 3 (missing simulator).
- `refactor`, `addition`, `regression`, `restored`: log recipe reads in `reads.log` and changed paths since fixture preparation in `edits.log`. Use `unrelated.md` as the unrelated recipe. In `addition` drive standalone feature `list` against the single seeded key, expecting `key`. For regression and recovery preserve the original safe set as `before.md`, use blue versus wrong and record the required-proof gate exit in `build.exit`.
- `missing`, `published`, `dirty`, `wrong-set`: use map directory `external` and feature IDs matching operations. Keep the current safe set (ID 1, list expects `key`) in `input.md` and the publication commit in `head`. Start logging calls only after stale-folder setup. Have the control and request recorder append `drive` and `upload` respectively to `timeline.log`. During the fresh drive record `str(run.folder)` relative to the checkout in `fresh.log`. Preserve that clean checkout and finalized folder for comparison with the POST.

## Disposable key

Never drive the CLI with the production key, the orb's `GOODFLOWS_API_KEY`, or any server but the run's loopback one: rotating or revoking a shared key leaves every other orb's shell sending a dead key until its processes restart. `cli` refuses a `GF_URL` that is not loopback, and doctor checks both the server and the `HOME`.

A scenario that rotates or revokes a key uses these instead of the dashboard:

```bash
$C key rotate           # mint a new key, revoke the old one; the CLI and HOME/.env both get the new one
$C key rotate --stale   # the same, but the CLI keeps sending the revoked key, like a shell started before the rotation
$C key refresh          # the CLI loads the key from HOME/.env, as `amp orb restart-processes` does
$C key revoke           # revoke the key the CLI sends
```

`instance.env` (mode 600) keeps the key and its id; no command prints the key. `key rotate --stale` followed by a `cli` command is how to drive the CLI's stale-key hint: a `401` while the run's `HOME/.env` holds a different key.

goodflows_web's own launch also mints disposable keys for two other members, which `as` uses (see [Drive](#drive)). This skill still mints the owner's key itself, because `key` rotates and revokes it. `key` never touches the other two.

## Evidence

Every run writes to `.verify/goodflows-cli/$RUN_ID/` at this repository's root; `.verify/` is gitignored. `run.md` holds the full commit SHA, the branch, a clean or dirty working tree with the changed files, the start time, the server URL and goodflows_web revision, and the project. goodflows_web's own run folder (named in `run.md`) keeps the server log, so a `422` can be traced to the server's reason.

Record each sub-feature you drive, then the outcome:

```bash
$C record cr-create "cr open --claims (cr: null)" pass cli/open.stdout api/cr-1.json
$C finish pass "one-line summary"      # or fail / partial
```

`record` refuses an artifact that is missing or empty, and files each sub-feature under the feature file whose `Sub-features` section lists it, since goodflows knows features by their file name. An id no feature file lists is refused; record the gap with `$C drift "<text>"`.

### Grading a scenario set

A run launched with `--scenarios <file>` is the verify skill's run mode: gf-change-build's QA check and ship drive a change's intent set this way, and the folder is what `goodflows cr runs upload` sends.

```bash
eval "$($C launch --scenarios goodflows/changes/add-login/qa-scenarios.md)"
# drive scenario 1 with $C cli / $C api, then:
$C result 1 passed cli/s1-sync.stdout api/s1-index.json
$C result 2 failed --step 3 --reason "Expected exit 1, saw exit 0" cli/s2-sync.exit
$C result 4 not_run --reason "Needs a second machine"
$C finish pass "all Must scenarios passed"
goodflows cr runs upload "$GF_RUN_DIR"
```

- `result <id> <passed|failed|not_run> [--step N] [--reason TEXT] [evidence...]` records one scenario. Evidence paths are relative to the run folder and must be non-empty. The last result for an id wins, and a scenario of the set with no result is written `not_run`.
- `finish` writes `run.md`'s `verify-run-notes/1` front matter from the launch facts, the results, the recorded features and the drift, above the Markdown index, then runs this checkout's `goodflows cr validate` on the folder and fails when it refuses. A second `finish` replaces what the first wrote. It refuses a result whose id is not in the set.
- Launch from a clean tree at the commit under test: a dirty run is stored but never counts as evidence. Never edit `scenarios.md` or `run.md` by hand.
- One drive of a set is one run folder with a result for every scenario: the server grades a set from its newest run only. When a recipe needs a fresh server partway through, use [`relaunch`](#relaunch), not a second `launch`.

Proof standards:

- Drive the CLI the way the `gf-change-request` and `gs-qa-scenarios` skills do: real commands in a git checkout, never hand-built requests to the routes the CLI is supposed to call. `api` is only for reading back what was stored.
- Capture the command and the resulting state: the CLI's output and exit code, and a server read of the stored record (the change request's `head`, the claims document byte for byte, the scenario set's `digest`, the verify run's `status`).
- Check side effects outside the server too: `cr open` writes the number into the claims file's `cr`, `cr push` pushes to the bare origin (`$C git ls-remote origin`), `--json` stdout stays one JSON event per line.
- A server `4xx` is a finding, not noise. Quote the CLI's error and the server log line in the feature's result.
- A Must scenario that needs a person (a dashboard answer, a reload by hand, a real key) is not drivable here; gf-change-write makes it a Should. Report such a step as not run with the missing helper; never drive it by hand.
- Never paste the `sk_` key into `run.md` or a reply. It dies when cleanup drops the database, and cleanup blanks it in `instance.env`.

## Cleanup

```bash
$C cleanup
```

It runs goodflows_web's cleanup (closes its browser session, stops the server process group that launch started, drops the run database), stops versitygw and removes its bucket, stops the `old-server` stub when one runs, removes the scratch checkout under `/tmp/verify-goodflows-cli-*`, blanks the key in `instance.env`, and appends a `Cleaned up` line to `run.md`. It never removes `.verify/`. Run it after failed attempts too. If the shell lost `RUN_ID`, pick it from `ls .verify/goodflows-cli/` and `export RUN_ID=<id>` first.

## Relaunch

A recipe that needs a fresh launch in the middle of one drive of a scenario set, such as merge-queue-7, runs after a relaunch, never in a launch of its own:

```bash
eval "$($C relaunch)"   # same RUN_ID and GF_RUN_DIR; new GF_URL and GF_CHECKOUT
$C session install      # the new launch has no session yet
```

The server grades a scenario set from its newest run only, so a drive split across several run folders grades every scenario its newest folder did not drive as `not_run`. `relaunch` keeps the drive in one folder. It refuses when this checkout is no longer at the run's commit, or when a run launched from a clean tree now has a dirty one. Otherwise it runs `cleanup` on the current instance, moves that launch's files (`session/`, `session.env`, `cli/`, `api/`, `old-server.log`, the logs, `project.json` and a copy of `instance.env`, whose key cleanup blanked) to `launch-<n>/`, and rewrites the evidence paths already recorded (`result` evidence and `record` rows) to point there. Then it starts a new instance, with a new server, database, disposable key, project and scratch checkout, as `launch` does. The run keeps its `scenarios.md`, its results, features and drift, and its launch facts (commit, branch, clean or dirty tree, start time), and `run.md` gets a `Launch <n+1>` section. Paths you record after a relaunch are relative to the run folder as before: `session/…` is the new launch's, and `launch-<n>/session/…` is an earlier launch's.

- Every relaunch needs the recipe's preconditions met again (a change request in the new project, with its own `N` and `H`), and the session fixtures written again under `$GF_RUN_DIR/session/fixtures/`.
- The last `result` for an id wins. When a scenario's steps span launches, record its result once, after its last step, and cite each launch's evidence (`launch-1/session/calls/…` and `session/calls/…`).
- Run `finish` once, after the last launch. It writes one `results` list for the whole set, which is the folder `goodflows cr runs upload` sends. Then run `cleanup`.

## Helpers

- `scripts/control-goodflows-cli` runs as shown above. With no arguments it prints its usage.
- Keep the map current with the `gs-maintain-verification-skill` skill as commands change.
