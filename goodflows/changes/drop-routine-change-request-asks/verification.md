---
format: goodflows-verification/1
change: drop-routine-change-request-asks
base: cd6f5a7a46ef87969a96c50bdb859eaf58daa8b9
deltas:
  "change-skills": 4d701104f17beb18ac494732abdc36efd3283a61c4b81ca4c7f0e608ee4ed949
  "file-schemas": 3855bed39b4322f3a011762c424e65510ca088026110950a76115384296c351f
files:
  "README.md": ce83260fcee8fa3d3ec07dafb2f8137869a8e35d71dce787c3bab3e59405dc19
  "docs/ampcode.md": 9c6f3cf14b2462e7b5b27ce31db45dc38491e18c241ad4cb5f0953175e190cd5
  "skills/gf-change-build/SKILL.md": bbec07fd954cd80aeb6fe5f8557beb06a3d990e8411da146bde0406fbbf0e55f
  "skills/gf-change-land/SKILL.md": a3fa285e8d3c8904ad39e8c926dced923eb494522512e1396b299b497cc0a3b6
  "skills/gf-change-merge/SKILL.md": 417091ce59e6fec647a72ad8cc8013ee49c010154dabaedd3c95d3520f516c47
  "skills/gf-change-write/SKILL.md": 23cce5719a4d9f7fe19233eef3171ae486fe5609c72f8278bf2e3b1c0d245569
  "src/skills.rs": efe827c2e633a939d0abc2f6e2bab9584da36d72698f8602fada36880ed6fdae
  "tests/agents.rs": 809c3f5c7c35eef9846b1ef5ba5d7f48f06deccca01986d625ff4eb4044346cf
open:
  - "An approved change authorizes the steps up to the verdict | question | .goodflows/build/drop-routine-change-request-asks/verify-bars-4.md | After three fix rounds, the scenario 2 test (tests/agents.rs asks_before_a_routine_step) still misses some paraphrased asks, such as \"Never push without asking the person first.\" or \"Get a yes from the person before pushing.\"; English paraphrase is unbounded, so a word-list test cannot catch every wording. Accept the current test as the automated guard for scenario 2, with the verify and review checks reading the skill text each build? | Recommend: yes, accept it; the current skill text has no such ask, and every wording the checks named so far is a self-check except the last round's"
---

# Verification

Five checks ran on the branch (`git diff 5320a09` plus the change directory). Spec, code and qa ran three or four rounds, and bars and review ran four, one after each repair (fix-1 to fix-3).

- **spec:** read each ADDED requirement in change-skills and file-schemas against the skill text, `src/skills.rs`, README.md and docs/ampcode.md, and ran QA scenarios 10 to 14 against the binary. Round 1 found that `create_dir_all` ran before the linked-`.amp` check, so a `.amp` that links out got a `plugins/` directory created in its target. Fix-1 moved the check first. Rounds 2 and 3 reported no rows.
- **code:** traced each behavior in the diff to a requirement and probed the binary in scratch directories: linked, dangling and non-directory `.amp` and `.amp/plugins`, update with and without skills, and harness detection. Round 1 found that a link inside the directory was refused with a false "out of this directory" error, and that a plugin failure skipped the AGENTS.md formats block. Fix-1 fixed both. Rounds 2 to 4 reported no rows.
- **qa:** drove all 14 scenarios (13 Must, 1 Should) through `target/debug/goodflows` in scratch directories with the harness variables cleared. All passed in every round, and `goodflows cr validate` accepted each run folder under `.verify/goodflows-cli/`.
- **bars:** checked that no `by: user` decision changed (only D26 and D27, both `by: agent`, were added), that goals, non-goals and anti-goals hold, and the error and test bars. Each round found wordings of an ask before a routine step that the scenario 2 test (`asks_before_a_routine_step` in tests/agents.rs) does not flag. Fix-1 to fix-3 widened the matcher. Round 4 still found unflagged paraphrases, and that row is held for a person (see `open`).
- **review:** ran gs-review each round. The second opinion was the host fallback, because no Codex tool, `grok` or `claude` was available. It found the README merge wording (fixed in fix-1), the update exit code for a linked-out `.amp` with no plugin (settled by D27 and the README in fix-2), and the same scenario 2 matcher gaps as bars.

Full check gate: `goodflows` (fmt, clippy, test, doc) passed on the final tree.

Not verified: the qa check did not start a GoodFlows Web server, because this orb has no goodflows_web checkout. No scenario talks to a server, so every scenario still ran. The scenario 2 test cannot catch every English paraphrase of an ask, so the check that no skill asks before a routine step also relies on the verifiers reading the skill text.
