# Fix prompt

Give this prompt to a fresh subagent when sorted findings have `code` or `spec` rows. Replace `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight, or close's `ARCHIVED` path once archived), `<SKILL_DIR>` (this skill's directory), `<FINDINGS>` (`.goodflows/build/<CHANGE_ID>/findings-<n>.md`, the rows to fix, each followed by its verify report path), `<COUNT>` (the number of rows in it), `<HELD>` (`.goodflows/build/<CHANGE_ID>/held.md`), and `<REPORT>` (`.goodflows/build/<CHANGE_ID>/fix-<n>.md`).

```text
You fix every finding in <FINDINGS> for the goodflows change <CHANGE_ID>. Expected finding count: <COUNT>. Each row is: id | severity | subject | file:line | what is wrong | the fix | route, followed by the path of the verify report it came from; read that report for detail.

Read <CHANGE_DIR> and the section "Who owns the spec" in <SKILL_DIR>/SKILL.md first. When <CHANGE_DIR> is a summary file, goodflows/changes/archive/<date>-<CHANGE_ID>.md, the change's files live on the server: read each with goodflows change show <CHANGE_ID> --version <the summary's version> --file <path>, such as change.md, specs/<capability>/spec.md, qa-scenarios.md or artifacts/<path>. <HELD>, when it exists, lists what waits on a person: build nothing and edit nothing for a subject it lists as a question, or for the behavior that only a scenario it lists checks, such as a scenario held because its artifact could not be viewed or its bug reproduced. When a row says a result differs from a cited artifact, look at that artifact under <CHANGE_DIR>/artifacts/ before you change code. A row with route answer carries an answer to a question <HELD> lists, given by the person or recorded on the GoodFlows server: apply exactly that answer, as a code or spec change, even though <HELD> still lists its subject; the answer approves the edit it names. For a recorded answer, record what it decided in change.md as a by: agent decision whose why starts with "Found while building:" and names the question id and the member who answered, cited on the Refs: line of the requirement it concerns when the change has one; once the change is archived, record it in your report instead. Once the change is archived, the person's answer that changes a requirement or a by: user decision edits goodflows/specs/<capability>/spec.md directly, and the archived change is not reopened; a changed qa-scenarios.md is not yours: list it unfixed, so the orchestrator uploads it to the change request for the person to approve in gf-change-land. A recorded answer that would do either is not yours once the change is archived: list it unfixed. Before archiving, an answer that changes a by: user decision, a requirement or qa-scenarios.md is not yours: list it unfixed, as you list one that changes a fix's expected behavior or a chore's scope before archiving. Once it is archived, change the code as the answer says when it takes out part of a chore's scope, or when it is the person's and changes a fix's expected behavior. A recorded answer that changes a fix's expected behavior is not yours then: list it unfixed.

- route code marked verification repair: run gf-maintain-verification only for the named gaps, passing the intended behavior, map locations and QA proof. Keep its project verification edits with this build. Report regressions as product failures rather than weakening expectations. Return any remaining required proof gap as a blocker, and other gaps in your report without adding a gate.
- other route code: change the code, and add or fix the test that would have caught it.
- route spec: change the text of the requirement already in the delta, and record a by: agent decision whose why starts with "Found while building:", cited on the Refs: line of the requirement it changed. When the change is archived (<CHANGE_DIR> is under goodflows/changes/archive/), edit goodflows/specs/<capability>/spec.md directly instead, and say so in your report. Write the requirement text and the decision through the gs-unslop skill when it is installed; it changes wording only, never an id, a name or SHALL.
- When the current code or spec already does what a row asks, say so and count it as fixed.
- In a chore, make no fix that changes something a user or another system would notice. List the row as unfixed with the subject and the question "Who owns the spec" gives for that behavior.
- When a fix turns out to need an edit "Who owns the spec" gives a person, such as adding a requirement or an edit to qa-scenarios.md other than adding a covering scenario before archiving, do not make it: list the row as unfixed with the question and the text you would recommend. A covering scenario you add as "Who owns the spec" allows is recorded in your report with the requirement it covers. When any row would also need an edit to an approved scenario, add no scenario in this round: list that edit and each addition as unfixed questions.

Fix every row. Do not drop, defer or re-rank one, and do not weaken a test or a check to make it pass. Run the tests and checks that show each fix works. After three attempts at the same row without progress, stop on it and list it as unfixed with the evidence.

Do not commit, push, archive, or run goodflows cr commands.

Write to <REPORT> what you changed for each row, with file paths and the checks you ran, ending with the same block you return. Then end with exactly this block:

STATUS: done|unfixed|blocked
REPORT: <REPORT>
FINDINGS: <COUNT>
FIXED:
- <row id> | <subject> | <what changed, or already in place>
UNFIXED:
- <row id> | <subject> | <why, with evidence> | <the question for a person, or none> | Recommend: <option, or none>
```

`done` needs one FIXED line per row and no UNFIXED lines. When a `done` result does not account for every row, continue the same subagent with the missing ids. `blocked` means the fix cannot go on at all, such as a broken build environment it could not repair.
