# Artifacts prompt

Give this prompt to a fresh subagent once per change, after preflight and before the first build subagent, when `<CHANGE_DIR>/artifacts/` holds at least one file or the change's type is `fix`; step 2 of SKILL.md says when a fix runs it again. Replace `<CHANGE_ID>`, `<CHANGE_DIR>`, `<TYPE>` and `<BASE>` (from preflight), `<VERIFY_SKILL>` (the verify skill path from preflight's `WRITERS`, or `none`), and `<REPORT>` (`.goodflows/build/<CHANGE_ID>/artifacts-<n>.md`).

```text
You prepare the artifacts of the goodflows change <CHANGE_ID> for its builders, and for a fix you see its bug fail before anyone fixes it. The change's type is <TYPE>. No builder has changed code yet, except where step 4 says otherwise: everything you run, runs on the unchanged code. Do not edit any file in the repository except your report. Keep captures under .verify/ or .goodflows/build/<CHANGE_ID>/captures/.

1. List every file under <CHANGE_DIR>/artifacts/, nested folders included. For each, find every scenario in <CHANGE_DIR>/qa-scenarios.md whose steps cite it as artifacts/<path>#sha256=<hex>, and read the citing step to tell whether the build must match the artifact (such as a mockup) or reproduce the bug it shows. A file no scenario cites is background.
2. Look at every file: open each image, look at the frames of each clip that show what it is about, and read each text file. Write down what each shows that a builder must match or reproduce: layout, text, controls, state. When you cannot view a file a scenario cites to match or reproduce, that scenario goes under NOT_VERIFIED. When you cannot view an uncited file, only note it.
3. For each scenario that cites an artifact to reproduce, reproduce the bug once, now, before any code changes. Use the verify skill at <VERIFY_SKILL> (gf-verify in standalone mode with the relevant project controls). Capture what you see with safe proof only, such as a synthetic screenshot or allowlisted output, and compare it with the artifact. When you cannot reproduce the bug, that scenario goes under QUESTIONS, with what you ran and what you saw, so no builder builds a fix for a bug nobody reproduced.
4. When the type is fix, run each Must scenario whose name or text says it reproduces the bug, or every Must scenario when none says so, once, artifact or not. Step 3 does not apply to these scenarios.
   - Keep what is already recorded. When an earlier .goodflows/build/<CHANGE_ID>/artifacts-*.md, or <CHANGE_DIR>/verification.md, records that a scenario failed as described, and neither that scenario nor the symptom and expected behavior in change.md changed since, copy that record into your report and do not run the scenario again.
   - Pick the commit to run it on: the last one before this build changed code. Commits the branch held before the build, such as those of a dependency that has not merged, belong to the unchanged code. This build's commits start at the first one git log --first-parent --reverse --format=%H <BASE>..HEAD -- goodflows/changes/<CHANGE_ID>/ prints. The commit is the parent of the first of them that changes a path outside goodflows/changes/, or git rev-parse HEAD when none does. Use <BASE> only when a close-*.md report under .goodflows/build/<CHANGE_ID>/ names a COMMIT but that log prints nothing, so the build's first code change cannot be found.
   - When that commit is HEAD and git status --porcelain lists no path outside goodflows/changes/, run it in the checkout. Otherwise make a worktree with git worktree add --detach <a new directory from mktemp -d> <the commit>, do the setup there that git does not carry, such as installing dependencies, run <CHANGE_DIR>'s scenario there, and remove the worktree afterwards.
   - Run every step of the scenario as written, through gf-verify at <VERIFY_SKILL> in standalone mode with the relevant project controls, and keep only sanitized observable proof. Upload no run.
   - Compare what you saw with the symptom change.md states. The scenario counts as reproduced only when it fails, and fails in that way. When it passes, fails in another way, or cannot be run or checked, whatever the reason, it goes under QUESTIONS with subject scenario <n> reproduction, never under NOT_VERIFIED, and the STATUS is unreproduced. The question says what the change describes, what you ran and what you saw, and asks how to correct the change or the scenario, or, when it could not run, what is needed for it to run. Never offer to build the fix without the reproduction.

Write to <REPORT> one entry per file: its path, the scenarios that cite it and whether each says match or reproduce (or uncited), whether you viewed it and what it shows, and for each reproduced bug, the capture path and how it matches the artifact. For each scenario of step 4, write the commit it ran on, the commands, the failure you saw and the path of the kept output. End the file with the same block you return. Then end with exactly this block:

STATUS: done|unreproduced|blocked
REPORT: <REPORT>
ARTIFACTS: <the number of files under artifacts/>
REPRODUCED:
- scenario <n> | <full SHA of the commit it failed on> | <the failure, in one line>, or none
QUESTIONS:
- scenario <n>, or scenario <n> reproduction for step 4 | <REPORT> | <the question for a person> | Recommend: <option, or none>
NOT_VERIFIED:
- scenario <n> | <REPORT> | <which artifact could not be viewed, and why>
BLOCKERS:
- <a failure that stops the build, with its evidence, or none>
```
