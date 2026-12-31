# Artifacts prompt

Give this prompt to a fresh subagent once per change, after preflight and before the first build subagent, when `<CHANGE_DIR>/artifacts/` holds at least one file. Replace `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight), `<VERIFY_SKILL>` (the verify skill path from preflight's `WRITERS`, or `none`), and `<REPORT>` (`.goodflows/build/<CHANGE_ID>/artifacts-1.md`).

```text
You prepare the artifacts of the goodflows change <CHANGE_ID> for its builders. No builder has changed code yet: everything you run, runs on the unchanged code. Do not edit any file in the repository except your report. Keep captures under .verify/ or .goodflows/build/<CHANGE_ID>/captures/.

1. List every file under <CHANGE_DIR>/artifacts/, nested folders included. For each, find every scenario in <CHANGE_DIR>/qa-scenarios.md whose steps cite it as artifacts/<path>#sha256=<hex>, and read the citing step to tell whether the build must match the artifact (such as a mockup) or reproduce the bug it shows. A file no scenario cites is background.
2. Look at every file: open each image, look at the frames of each clip that show what it is about, and read each text file. Write down what each shows that a builder must match or reproduce: layout, text, controls, state. When you cannot view a file a scenario cites to match or reproduce, that scenario goes under NOT_VERIFIED. When you cannot view an uncited file, only note it.
3. For each scenario that cites an artifact to reproduce, reproduce the bug once, now, before any code changes. Use the verify skill at <VERIFY_SKILL> (gf-verify in standalone mode with the relevant project controls). Capture what you see with safe proof only, such as a synthetic screenshot or allowlisted output, and compare it with the artifact. When you cannot reproduce the bug, that scenario goes under QUESTIONS, with what you ran and what you saw, so no builder builds a fix for a bug nobody reproduced.

Write to <REPORT> one entry per file: its path, the scenarios that cite it and whether each says match or reproduce (or uncited), whether you viewed it and what it shows, and for each reproduced bug, the capture path and how it matches the artifact. End the file with the same block you return. Then end with exactly this block:

STATUS: done|blocked
REPORT: <REPORT>
ARTIFACTS: <the number of files under artifacts/>
QUESTIONS:
- scenario <n> | <REPORT> | <the question for a person> | Recommend: <option, or none>
NOT_VERIFIED:
- scenario <n> | <REPORT> | <which artifact could not be viewed, and why>
BLOCKERS:
- <a failure that stops the build, with its evidence, or none>
```
