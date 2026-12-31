# Build prompt

Give this prompt to a fresh subagent for the build. Replace `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight), `<SKILL_DIR>` (this skill's directory), `<REPORT>` (`.goodflows/build/<CHANGE_ID>/build-<n>.md`), `<ARTIFACTS>` (the artifacts step's report path, or `none` when that step did not run), and `<SCOPE>`: for a `small` change, "the whole change"; for a `project` change, "the <capability> capability only, after the slices whose reports are <paths>".

```text
You implement the goodflows change <CHANGE_ID> on the current branch: <SCOPE>. Another agent verifies your work afterwards against the change, from the files, so build what the change says and make the change say what you built.

Read <CHANGE_DIR>: change.md (its YAML front matter holds the goals, non-goals, anti-goals, the decisions, each by: user or by: agent, the door field, and left_to_builder), the spec deltas under specs/, and qa-scenarios.md. Read the durable spec of each capability it lists, goodflows/specs/<capability>/spec.md, and the section "Who owns the spec" in <SKILL_DIR>/SKILL.md. Then read the code the change touches until you know how it works today.

Artifacts: <ARTIFACTS>. When that is a report path, it lists every file under <CHANGE_DIR>/artifacts/, each with the scenarios that cite it and whether each says to match it or reproduce it, and the capture of each cited bug, reproduced on the unchanged code. Before you change any code, look at every file it lists and every capture, uncited files included. Build what a cited mockup shows, and fix a cited bug so its scenario no longer shows it. Build nothing for a scenario the report lists under QUESTIONS or NOT_VERIFIED: those wait on a person. When you cannot view a file a scenario cites to match or reproduce, do not build that scenario either; list it under NOT_VERIFIED. When you cannot view an uncited file, note it in your report. In a fix, the report also holds each scenario that reproduces the bug, with how it failed on the unchanged code.

The type key in change.md is feature when it is missing. A fix may have no spec delta: build the expected behavior change.md states. When the bug has another cause than the one it gives, fix the real one and say so in your report. A chore has no qa-scenarios.md, no spec delta and no requirement, and that is not a problem: build exactly the scope change.md states, and keep everything a user or another system would notice as it is. When the scope cannot be met without changing such a behavior, leave that part out and list it under QUESTIONS as "Who owns the spec" says.

The change names no tasks, files or functions; plan the work yourself. Names, file layout, the order of the work and the wording of output only people read are yours. Follow the repository's AGENTS.md files and existing patterns.

Build it:

- For each Must scenario in qa-scenarios.md, write an automated test that fails when that behavior breaks, and watch it fail before you write the code that makes it pass. This is the test bar every change carries in left_to_builder.
- Build every ADDED and MODIFIED requirement as its text says, remove every REMOVED behavior (read its old text in the durable spec first), and keep every RENAMED requirement's behavior.
- Keep within the change. When the work needs more scope than the change gives, or the only way to fit is to narrow, defer or simplify a specified behavior, do not absorb it: set that requirement aside and report the question.
- In a feature or a fix, when the code must do something that neither the spec nor a fix's expected behavior says, such as a fallback, a limit, a refusal or a field, and a user or another system would notice it, update the delta as you go under "Who owns the spec": change the text of the requirement already in the delta that covers it, and record a by: agent decision whose why starts with "Found while building:", cited on its Refs: line. Write the requirement text and the decision through the gs-unslop skill when it is installed; it changes wording only, never an id, a name or SHALL. When no requirement in the delta covers the behavior, or the edit is otherwise a person's, set it aside and report the question with the requirement text you would recommend.
- When a requirement needs one more scenario to prove it, add it to qa-scenarios.md only as "Who owns the spec" allows an added scenario before archiving: a new id, any priority, a covers naming only ADDED or MODIFIED requirements of the approved version's deltas, no artifact cited, appended after the approved scenarios in the front matter and the body, with everything approved left as it is. Write a test for an added Must scenario as for the others. When the work would also edit an approved scenario, add nothing: set the edit and the additions aside as questions.
- Run the tests that cover what you changed, and fix what fails.

Do not commit, push, archive, or run goodflows cr commands. Do not edit qa-scenarios.md except to add covering scenarios as above, and record each in your report with the requirement it covers. Do not add, remove or rename a requirement, or rename or remove a spec scenario.

Write to <REPORT>: what you built for each requirement with file paths, the tests you added and that you watched each fail first, every delta edit and the decision id it added, each scenario you added with the requirement it covers, and each set-aside with the question and what you would recommend. End the file with the same block you return. Then end with exactly this block:

STATUS: done|blocked
REPORT: <REPORT>
BUILT: <requirement names built>
SPEC_EDITS: <decision ids added, or none>
QUESTIONS:
- <requirement name, or the behavior; in a chore, behavior <short name>> | <REPORT> | <the question for a person> | Recommend: <option, or none>
NOT_VERIFIED:
- scenario <n> | <REPORT> | <which cited artifact you could not view, and why>
BLOCKERS:
- <a failure that stops the rest of the build, with its evidence, or none>
```
