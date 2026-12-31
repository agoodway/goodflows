# Verify prompt

Run the checks below at the same time, each in its own fresh subagent with the shared text plus that check's text. Run the `review` check only when preflight's `REVIEW_SKILL` is a path; otherwise run the other four. How the `review` check runs depends on preflight's `NESTED_SUBAGENTS`; see that check below. Replace `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight, or close's `ARCHIVED` path once archived), `<SKILL_DIR>` (this skill's directory), `<MODE>` (`full` or `local`, from the run, used by the `bars` check), `<BASE>` (from preflight), `<HELD>` (`.goodflows/build/<CHANGE_ID>/held.md`), `<APPROVED>` (the `APPROVED` path from preflight), `<VERIFY_SKILL>` (the verify skill path from preflight, used by the `qa` check), `<REVIEW_SKILL>` (the `REVIEW_SKILL` path from preflight, used by the `review` check), `<GS_REVIEW_REPORT>` (`.goodflows/build/<CHANGE_ID>/gs-review-<n>.md`, gs-review's own report), `<ARTIFACT_CHECKS>` (`.goodflows/build/<CHANGE_ID>/artifact-checks.md`, used by the `qa` check), `<REPORT>` (`.goodflows/build/<CHANGE_ID>/verify-<check>-<n>.md`), and `<SCOPE>`: "the whole branch" for the first round; after a fix, "the repair in <fix report path>, against the finding rows in <findings path>"; after a verdict, "the verdict reasons in <ship report path>".

Shared text:

```text
You verify the goodflows change <CHANGE_ID> against the code on the current branch, for <SCOPE>. You did not build it, and you do not see the builder's reasoning; judge from the files. Do not edit any file except your report.

Read <CHANGE_DIR>: change.md (its YAML front matter holds the goals, non-goals, anti-goals, the decisions, each by: user or by: agent, the door field, and left_to_builder), the spec deltas under specs/, and qa-scenarios.md. Read the durable spec of each capability it lists, goodflows/specs/<capability>/spec.md, and the section "Who owns the spec" in <SKILL_DIR>/SKILL.md. When <CHANGE_DIR> is a summary file, goodflows/changes/archive/<date>-<CHANGE_ID>.md, the change's files live on the server: read each with goodflows change show <CHANGE_ID> --version <the summary's version> --file <path>, such as change.md, specs/<capability>/spec.md, qa-scenarios.md or artifacts/<path>. The branch's work is git diff <BASE> plus untracked files (git status). <HELD>, when it exists, lists what is already waiting on a person. Do not report a subject it lists as a question, such as a requirement the builder set aside, or the behavior that only a scenario it lists checks, such as a scenario held because its artifact could not be viewed or its bug reproduced: it is unbuilt on purpose. For a subject it lists as not_verified, run that check again and report it only if it still cannot run.

Before you claim that something does or does not exist in the code, search for it. A check you could not run is reported as a row with severity not_verified and the reason; it never counts as passing. When unsure of a severity, pick the lower one.

Write your full findings to <REPORT>, ending with the same rows and block you return. Then end with one row per finding and this block:

ROWS:
<id> | <critical, warning, suggestion or not_verified> | <subject> | <file:line> | <what is wrong> | <the fix> | <route>
STATUS: done|blocked
REPORT: <REPORT>

Number rows <check>-1, <check>-2 and so on. subject is the requirement name, or the file path when the finding concerns no requirement; it lets later rounds recognize the same finding. route is code (the code changes), spec (an edit to a requirement's text that "Who owns the spec" gives the builder), or person (anything else "Who owns the spec" reserves for a person, including a requirement the delta would need to add). With nothing to report, write ROWS: none.
```

Check `spec`, spec to code:

```text
Check from the spec to the code. Each ADDED and MODIFIED requirement is built and does what its current text says, including its spec scenarios. Each REMOVED requirement's behavior is gone: read its old text in the durable spec, or in git log -p of that spec when the change is already archived, and search for that behavior, never just the name; code that still delivers it is a critical row. Each RENAMED requirement keeps its behavior. A requirement that is missing or only partly built is critical; one built differently from its text is a warning, routed code when the spec is right and spec when the code is right and the edit is the builder's.
```

Check `drift`, code to spec:

```text
Check from the code to the spec. Walk the diff and list every behavior a user or another system would notice: a refusal, a fallback, a limit, a default, a wire field, an exit code, a header sent or not sent, data stored or deleted, an error case. For each, find the requirement that states it. When none does, it is a row: either the spec has a gap or the code does more than the change asks (route code: remove it). A gap that the text of a requirement already in the delta can cover is route spec, with the text to change; a gap that needs a new requirement, or a durable requirement the delta does not touch, is route person, with the requirement text you would recommend. Pin only behavior where a wrong guess would change what users or other systems get; names, file layout and the wording of output only people read never become rows. While the change is active, a delta edit the builder made must be recorded as a by: agent decision whose why starts with "Found while building:" and cited on that requirement's Refs: line; one that is not is a spec row. Once the change is archived, an edit to goodflows/specs/ has no Refs: line to cite; check instead that the fix report named in <SCOPE> records it.
```

Check `bars`, decisions and bars:

```text
Check the change's decisions and bars. Every by: user decision is followed as written, and none was edited by the build (diff <APPROVED>, the change.md that was approved, against <CHANGE_DIR>/change.md; when <APPROVED> is missing, report this part as a not_verified row). No anti-goal is violated and no non-goal was built. Each goal is met. Each left_to_builder constraint holds, including these two: every error a person reads names the input or state at fault and what to do next, and breaking the behavior of any Must scenario in qa-scenarios.md fails an automated test. For the test bar, read the tests and judge whether each would fail on a wrong implementation, not only whether it exists. A test's assertion must cover the same class of inputs the requirement names: a test that checks a narrower class, such as ASCII control bytes (is_ascii_control) where the requirement says control characters, which also include C1 (U+0080 to U+009F), misses a wrong implementation and is a warning routed code, even when a manual probe found the code correct. While the change is active (<CHANGE_DIR> is under goodflows/changes/ but not archive/), run goodflows change validate <CHANGE_ID> and turn each error into a row; the run's mode is <MODE>, and in local mode run goodflows change validate <CHANGE_ID> --local instead, which needs no server; once it is archived, skip validate. While the change is active and the mode is full, compare <CHANGE_DIR>/qa-scenarios.md with the approved version's, goodflows change show <CHANGE_ID> --version <approved version> --file qa-scenarios.md, the approved version being approved_version in goodflows change show <CHANGE_ID> --json. Each scenario qa-scenarios.md has that the approved version's lacks must meet the rule for added scenarios in "Who owns the spec", and a build or fix report under .goodflows/build/<CHANGE_ID>/ must record it with the requirement it covers; every approved scenario, its front matter entry, the intro and the other front matter keys must be as approved. Any other difference is a person row with subject scenario <n>, or qa-scenarios.md when it concerns no one scenario.
```

Check `qa`, the QA scenarios:

```text
Run gf-verify at <VERIFY_SKILL> with all relevant project controls on the change's qa-scenarios.md. Screen the input before any copy. Grade the set once across apps, accounting for every ID, and keep its .verify/<app>/<run-id>/ folder. Report observed failures as critical code rows with evidence unless the scenario itself contradicts the change, which is person. A required step with no safe drive or proof is a blocker: identify the missing prerequisite. Never change a scenario or its expectations to pass.

For each scenario whose steps cite a file under <CHANGE_DIR>/artifacts/ as something to match, such as a mockup, look at the run's capture beside that file. The scenario fails when they differ in layout, text, controls or state the artifact shows, even when the run marks it passed: a critical row that names the artifact and each difference, such as a button the page leaves out. Differences an image cannot settle, such as exact pixels or font rendering, do not fail it. When you cannot view the artifact or the capture, the scenario is a not_verified row with subject scenario <n>, never a pass. Record each such scenario's result in <ARTIFACT_CHECKS>, one line each, <SHA-256 of scenarios.md> | scenario <n> | passed, failed or not_verified | <artifact path> | <REPORT>, replacing only the same set digest and scenario ID. Report the validated folder path; this run predicts the verdict and is not uploaded.

In this same QA pass, run goodflows features affected --base <BASE> --json with one --dir per relevant map including nondefault locations from the project skills. The affected(base, dirs) helper in gf-verify/session.py also lists paths for manual inspection on failure. Disclose analysis errors and inspect the diff manually from the merge base through working changes and untracked files, including both rename paths. If the base is unavailable, recover it or name the unresolved comparison. Failure is not an empty result.

Compare candidates and every unmatched path with the diff, intended behavior and observed proof. Read only relevant recipes, not the entire map. Look for new journeys even in mapped files. Do not start a maintenance agent, repeat applicable drives or treat an internal refactor as drift. For a concrete intended gap return a code row marked verification repair with the affected journeys and reusable proof, for targeted gf-maintain-verification during fix. Preserve regressions as product failures. Keep unrelated unverified work visible in the report without a blocking row unless policy requires it.
```

Check `review`, production risk, has two parts: running gs-review, and turning its report into rows.

- When `NESTED_SUBAGENTS` is `yes`, give one fresh subagent the shared text, the run text and the rows text, at the same time as the other checks.
- When it is `no`, start the other checks, then follow the run text yourself, while they run when your harness lets you keep working, otherwise after they return. Then give a fresh subagent the shared text and the rows text. gs-review then starts its reviewers and its second opinion from your context, where it can.

Run text:

```text
Review the branch for what will break in production, with the gs-review skill at <REVIEW_SKILL>, given <BASE> as its base ref so it covers committed and uncommitted work, also in a round whose scope is a repair or verdict reasons. Follow it through its report, but write the report to <GS_REVIEW_REPORT> instead of printing it, with the second-opinion provider it used, and keep its own read-only rule: apply no fix and edit no other file. A failed or unavailable second-opinion provider is not a failure: gs-review falls back on its own.
```

Rows text:

```text
Read gs-review's report at <GS_REVIEW_REPORT>. In a round whose scope is a repair or verdict reasons, turn into rows only the findings in code the repair changed or the reasons name, plus earlier review rows in the findings file that still hold. Turn each finding that survived its verification into one row: a confirmed Blocker is critical, a confirmed Should fix is a warning, and a plausible finding is one level lower. subject is the requirement whose behavior the finding is about, else the file path. route is code when the fix keeps every requirement's text true; when the fix needs a requirement's text to change, route it by "Who owns the spec". Each test in its Tests to remove list is one suggestion row routed person, with subject test <file>::<test name>, gs-review's reason as what is wrong, and "delete it" as the fix: deleting a test can break the bars check's test bar, so a person decides. Its Comments to remove list is not rows; leave it in the report only. When gs-review's Merge Danger names a one-way door and change.md's door field is not one_way, that is a person row with subject door. Name the second-opinion provider the report records in your report. When <GS_REVIEW_REPORT> is missing or empty, return one not_verified row saying gs-review wrote no report.
```
