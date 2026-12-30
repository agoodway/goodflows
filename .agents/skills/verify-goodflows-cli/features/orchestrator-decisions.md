---
paths:
  - "cli/src/cr_decisions.blood"
  - "cli/src/cr.blood"
  - "cli/src/cr_view.blood"
  - "cli/schema_rules.json"
  - "skills/gf-change-build/**"
  - "skills/gf-change-land/**"
  - "skills/gf-change-merge/**"
  - ".amp/plugins/goodflows.ts"
---

# Orchestrator decisions

A project's review policy can name one member as its orchestrator. A builder posts the questions it is stuck on, the orchestrator answers them and approves merges with its own key, and the builder reads both from the server.

## Sub-features

- `decisions-questions` posts, lists and answers a question (scenario 1 of follow-orchestrator-decisions).
- `decisions-approval` records and reads a merge approval (scenario 2).
- `decisions-refused` names the reason of each refusal, and says when the server is too old (scenario 3).
- `decisions-sessions` drives gf-change-build, gf-change-land and gf-change-merge on recorded decisions (scenarios 4 to 10).
- `decisions-events` wakes the thread on `question_answered` and `merge_approved` (scenario 11).
- `decisions-policy` writes the `[orchestrator]` section from the schema's template (scenario 12).

## How to get to it (user POV)

- `goodflows cr questions [-n N]`, `goodflows cr questions add <question> [--recommendation r] [--risk ordinary|risky] [-n N]`, `goodflows cr questions answer <id> <answer> [--note n] [-n N]`, `goodflows cr merge-approval [-n N]`, `goodflows cr merge-approval record [--note n] [-n N]`, each with `--json`.
- The gf-* skills run these when the policy names an orchestrator.

## Driving it with control-goodflows-cli

Preconditions: a goodflows_web with the add-orchestrator-decisions change (1.6.0 or later), and a launch of its own. Name the orchestrator first: `O=$($C user-id orchestrator)`, write `format = "review-policy/1"`, `[orchestrator]` and `user_id = "$O"` to `$GF_CHECKOUT/.goodflows/policy.toml`, and run `$C as admin policy-orch policy set .goodflows/policy.toml --json`. Open change request 1 with `$C cli open cr open --title "Add login" --json`.

- **Questions.** Run the builder's commands with `$C cli` and the orchestrator's with `$C as orchestrator`, such as `$C as orchestrator a1 cr questions answer <id> "Yes, keep it" --note "Until 2.0" -n 1 --json`. `.question.answer.by_orchestrator` is `true`, and `$C cli list cr questions -n 1` prints `answered by: the project's orchestrator`.
- **Approval.** The default `merge` limit, `two_way`, needs a change request whose linked change is approved with `door: two_way`; without one, `record` fails with `orchestrator_forbidden`. Plan one as [Skill sessions](./skill-sessions.md)'s skill-1 and skill-2 do. For another recipe's setup, add `merge = "any"` to the policy instead.
- **Refusals.** The server's `403` body names `orchestrator_forbidden` or `not_orchestrator`; a second, different answer names `already_answered`. For the older server, `$C old-server uploads 201 201`, then `$C old-cli old-questions cr questions -n 1`: exit `1` with `the GoodFlows server is older than this command needs`.
- **Events.** `$C session install`, `$C session amp reset`, `$C session amp watch --number 1`, then answer a question and record an approval with `$C as orchestrator`. `$C session amp pull s11` delivers the server's two real events, one `event` turn each. `$C session amp deliver s11-again $GF_RUN_DIR/session/amp/events/<id>.json` appends nothing.
- **Skill sessions.** Plan, approve and build with `$C session` as [Skill sessions](./skill-sessions.md) says, with the policy above. `$C session stub verify --cannot-reproduce <id>` holds a question; one the change leaves open to the builder comes from the plan, so plan it that way. Play the orchestrator with `$C as orchestrator`, the other member with `$C as admin`, a message from another agent with `$C session say <name> agent`, and a wake with `$C session amp pull`. Only the server and git state, the saved replies and `session calls` prove a scenario.
  - Scenario 4 (1): `$C session amp mode missing`.
  - Scenario 5 (2): after the build opened its change request `N` and before it holds, fill it: `for i in $(seq 200); do $C cli fill cr questions add "Filler $i" --risk ordinary -n $N >/dev/null; done` (about 15 s). The next `add` fails with `too_many_questions`.
  - Scenario 8 (5): write a policy whose `user_id` is `$($C user-id second)` and set it with `$C as admin`.
  - Scenario 8 (7): record the approval while the change request is a draft, then set a policy with `merge = "none"` under `[orchestrator]` with `$C as admin`, and set the first policy again afterwards.
  - Scenario 8 (4): hold `main`'s lease with `$C session other`, then remove the entry with `cr queue leave`, as the merge queue recipes do.
- **Policy.** Save the template from `$C cli schema schema show review-policy/1 --json` with `user_id` added, and set it with `$C as admin`.

## Gotchas

- The builder's key belongs to the owner, so an answer it gives has `by_orchestrator` `false`.
- Questions are never removed, and the server keeps the first merge approval, so a recipe that needs none of either needs a new change request.
- `user-id second` adds a member to the run's database. It has no key, so nothing can act as that member.
- `session install` reinstalls the skills, so run it before a scenario starts, not between two of its steps.
