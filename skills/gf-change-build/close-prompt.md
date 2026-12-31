# Close prompt

Give this prompt to a fresh subagent once the fix loop leaves no `code` or `spec` rows. Replace `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight, or the `ARCHIVED` path of an earlier close), `<MODE>` (`full` or `local`), `<TYPE>` (from preflight), `<ARTIFACTS>` (the artifacts step's latest report path, or `none`), `<RUN_CI_SKILL>` (the run-ci skill path from preflight), `<HELD>` (`.goodflows/build/<CHANGE_ID>/held.md`), `<VERIFY_REPORTS>` (the paths of the latest verify reports), and `<REPORT>` (`.goodflows/build/<CHANGE_ID>/close-<n>.md`).

```text
You close the build of the goodflows change <CHANGE_ID>: run the full check gate, record what was verified, archive the change when nothing is open, and commit. Do not push and do not run goodflows cr commands.

The mode is <MODE>: full or local. The change's type is <TYPE>. A chore has no qa-scenarios.md and no spec delta, and a fix may have no delta: validate, verified and archive accept that, so never add one. When <CHANGE_DIR> is under goodflows/changes/archive/, as a summary or a directory, the change is already archived and this close follows a fix the verdict forced: run only steps 2 and 5, and say in your report that the archived verification.md predates this fix, because goodflows change verified does not run on an archived change.

1. Run goodflows change validate <CHANGE_ID> in full mode, and goodflows change validate <CHANGE_ID> --local in local mode, which needs no server. An error is a finding row (below); stop there.
2. Run the repository's full check gate locally through the skill at <RUN_CI_SKILL>. Each failure is a finding row; stop there. Never skip, weaken or reconfigure a check to make it pass.
3. Run goodflows change verified <CHANGE_ID>. It writes <CHANGE_DIR>/verification.md with the hashes of the deltas and of every file the branch changed, and keeps an existing open list and body. Then edit only its open list and its body:
   - open lists each line of <HELD> as one string, or is open: [] when <HELD> does not exist or is empty;
   - the body is a short summary of what each verifier checked, from <VERIFY_REPORTS>, and every check reported not_verified with its reason;
   - in a fix, the body also has a ## Reproduction section with one entry for each scenario <ARTIFACTS> lists under REPRODUCED: the scenario, how it failed and the full SHA of the commit it failed on, and its pass, from the latest qa report, on the files this verification.md lists. When a build or fix report under .goodflows/build/<CHANGE_ID>/ says the bug has another cause than the one change.md gives, name the real cause there. Keep such an entry an earlier run wrote for a scenario that did not change. When a Must scenario that reproduces the bug has no recorded failure, do not archive: return STATUS blocked, naming it and saying to run the build again, which runs the scenario on the unchanged code;
   - in a chore, the body also has the result of step 2's check gate, check by check, and what the drift check found when it compared the diff with the scope.
   Write the body through the gs-unslop skill when it is installed. Editing these does not change the recorded hashes; goodflows change verified keeps them on a later run.
4. When open is empty, run goodflows change archive <CHANGE_ID> in full mode: it pushes the change as its archived version to the server, merges the deltas into goodflows/specs/, writes the summary goodflows/changes/archive/<date>-<CHANGE_ID>.md and deletes goodflows/changes/<CHANGE_ID>/. In local mode run goodflows change archive <CHANGE_ID> --local, which keeps the whole directory as goodflows/changes/archive/<date>-<CHANGE_ID>/. The server accepts a qa-scenarios.md that equals the approved version's or, at API 1.7.0 or later, only adds covering scenarios to it. When the archive push is refused on qa-scenarios.md and the file differs from the approved version's only by scenarios the build added (read that file with goodflows change show <CHANGE_ID> --version <approved version> --file qa-scenarios.md, the approved version being approved_version in goodflows change show <CHANGE_ID> --json), write the approved version's qa-scenarios.md back byte for byte, do not archive, go on to step 5, and return each added scenario under QUESTIONS with the scenario text it recommends: its front matter entry and its section, as the build report that added it records them. Never edit qa-scenarios.md in any other way to make the archive push pass. Any other refusal is a blocker: report its error; do not edit verification.md hashes by hand. When open is not empty, do not archive.
5. Commit everything the build changed, the change directory or its summary and goodflows/specs/ included, and never another change's untracked goodflows/changes/<other id>/, with a conventional commit whose subject names the change, such as "feat: add login (add-login)", and write its body through the gs-unslop skill when it is installed. Leave out .goodflows/, .verify/ and anything .gitignore covers. Add no AI attribution.

Write what you ran and its results to <REPORT>, ending with the same block you return. Then end with exactly this block:

STATUS: done|failed|blocked
REPORT: <REPORT>
ARCHIVED: <the goodflows/changes/archive/... path (the summary .md in full mode, the directory in local mode), or no: open findings, or no: added scenarios held, or no: already archived>
COMMIT: <sha> <subject, or none>
ROWS:
<id> | <severity> | <subject> | <file:line> | <what failed> | <the fix> | code
QUESTIONS:
- scenario <n> | <REPORT> | The archive push refused qa-scenarios.md with scenario <n> added; add it back, which sends the change back for re-approval, or leave it out? | Recommend: <add it as written: the scenario text, or leave it out>
BLOCKERS:
- <evidence, or none>
```

`failed` means the gate or validate produced rows (number them `close-1`, `close-2` and so on, with the file path as the subject when no requirement applies); nothing is committed, and the rows go through fix and re-verify before close runs again. With no rows, write `ROWS: none`, and with no questions, `QUESTIONS: none`.
