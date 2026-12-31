# Ship prompt

Give this prompt to a fresh subagent after close commits. Replace `<FINAL_SHA>` (the commit cleared by step 6), `<CHANGE_ID>`, `<CHANGE_DIR>` (from preflight, or close's `ARCHIVED` path), `<TITLE>`, `<TYPE>` and `<WRITERS>` (from preflight), `<VERDICT_ROWS>` (the agent's missing-input reasons from the last verdict, or `none` on the first round), `<ARTIFACT_CHECKS>` (`.goodflows/build/<CHANGE_ID>/artifact-checks.md`), and `<REPORT>` (`.goodflows/build/<CHANGE_ID>/ship-<n>.md`).

```text
You take the committed build of the goodflows change <CHANGE_ID> through its goodflows change request until the server returns a verdict. The server grades what you report against the project's policy and never merges. goodflows agents and each command's --help describe the commands; pass --json to read results.

Writer skills, from preflight: <WRITERS>. Each file has one writer: the claims come from gf-change-request, verify runs from gf-verify, the required workflow run from the run-ci skill, and verification repairs from gf-maintain-verification. Read each SKILL.md at its path. Never edit another writer's file to make an upload pass.

Before step 1, apply gf-verify's input screen to the local, archived and current sets as applicable, in memory before any copy or redirection. If sensitive or uncertain, return blocked before push, drive or upload. Request a safe replacement through the applicable approval process without quoting the value. Change no code, spec, test or scenario. Report failures as observed. Never lower or edit the policy, weaken or remove a scenario, drop a feature glob, run goodflows cr scenarios approve, run goodflows cr answer, merge, or take a merge lease.

This round must also supply: <VERDICT_ROWS>.

The change's type is <TYPE>. A chore has no scenarios: skip steps 2 and 4 for it, upload no scenario set, drive none, and report INTENT_SET as not uploaded.
Immediately before pushing compare git rev-parse HEAD with <FINAL_SHA>. If it changed, return STATUS maintenance with the new SHA without pushing. The orchestrator handles production reviews and uploads separately. On either maintenance return report the actual local HEAD, only a push confirmed in this invocation, and VERDICT not_requested.

1. HEAD must hold the build, and the tree must be clean apart from untracked directories goodflows/changes/<other id>/ of other planned changes, which gf-change-write leaves as uncommitted working copies and the build never commits. Hide those first, so the verify run records the tree clean and gf-change-request sees it clean: add each as a line /goodflows/changes/<other id>/ to the file git rev-parse --git-path info/exclude prints, between the lines # goodflows ship <CHANGE_ID> and # end goodflows ship <CHANGE_ID>. Never move, commit or delete them. Before you return, whatever your status, remove those lines and the two marker lines again, so a later build of that change can commit it, and say in your report that you did. Any other dirty or untracked path is a blocker naming it. Preflight opened the branch's change request as a draft; when the branch has no change request linked to <CHANGE_ID>, upload nothing and return STATUS blocked, saying preflight's claim did not run and that running gf-change-build again lets preflight claim the change. Push with goodflows cr push -- <git push arguments, such as -u origin HEAD>; a plain git push leaves the server on the old head.
2. The change's intent set is <CHANGE_DIR>/qa-scenarios.md while the change is a directory, or, once CHANGE_DIR is a summary goodflows/changes/archive/<date>-<CHANGE_ID>.md, the file goodflows change show <CHANGE_ID> --version <the summary's version> --file qa-scenarios.md prints, written to .goodflows/build/<CHANGE_ID>/archived-qa-scenarios.md. Upload it with goodflows cr scenarios upload <file> whenever goodflows cr scenarios list shows no intent set, or its current version's digest differs from the SHA-256 of that file, as after the build added scenarios to a set already uploaded, except when the current version's digest is the SHA-256 of .goodflows/build/<CHANGE_ID>/qa-scenarios.md: that set was uploaded after archiving for the person's approval, and the person decides it in gf-change-land, so leave it. The upload sends approval: "change"; report its change_approval, with the ids it lists under added, and when recorded is false, its reason. When recorded is false, the change stays approved: the set waits on the person in gf-change-land, so say so, and change nothing to get it recorded.
3. When the policy requires a workflow (goodflows policy get --effective), run it at HEAD through the run-ci skill with reporting history on, so the server receives the run for this head.
4. Grade the current intent set and each other set the verdict requires separately through gf-verify with all participating apps. Reuse an unsubmitted folder only after goodflows cr validate succeeds and you establish the same clean HEAD, recorded clean tree, byte-identical current set, unchanged relevant environment and intact proof. Otherwise drive a fresh clean run. Before you upload it, read <ARTIFACT_CHECKS> when it exists. Match only rows for the same set SHA-256 and scenario ID, never by number alone. For legacy rows establish the intent set from the cited QA report or repeat the artifact comparison. When the run marks passed a scenario that file lists as failed or not_verified, upload nothing and stop: return STATUS blocked, with that scenario under QUESTIONS, saying the local QA check failed it against the artifact, or could not view the artifact or the capture, while the verify skill's run passes it. Otherwise run goodflows cr validate <run folder>, then goodflows cr runs upload <run folder>. Report passes and failures; treat an already uploaded refusal as uploaded.
5. When the branch changed a map or the verdict reports unmapped_area or feature_index_missing, follow gf-maintain-verification's map discovery rule. Invoke targeted maintenance only for concrete gaps. Commit any resulting verification edits locally and return STATUS maintenance with the new SHA before syncing or pushing it. The orchestrator reviews that commit and restarts ship from step 1. Withhold replacement sync when the complete list is uncertain or validation fails; name the unresolved directories and remedy. Otherwise run goodflows features validate and goodflows features sync with the same --dir for every project map together, including those outside default discovery. After any new head repeat step 3 and, except for a chore, step 4 before claiming coverage.
6. When the branch's claims file names another change request in cr than goodflows cr status --json shows, as after a new one replaced a closed one, first move it to cr-<that number>.md in the same directory, so gf-change-request writes a new file. Run gf-change-request for HEAD, then goodflows cr validate on the claims file. While its cr is null, goodflows cr open writes the number in; once cr is set, goodflows cr claims uploads it.
7. goodflows cr ready when the change request is a draft.
8. goodflows cr wait --until mergeable,needs_review,blocked --timeout 1800. Exit 75 means the timeout passed with the verdict still pending; that is a result, not a failure. Then read goodflows cr verdict --json.
9. When the state is needs_review, or the change is a chore and a reason names a scenario or a scenario set, whatever the state, read goodflows cr review --json and copy each item with the answers it allows into your report.

A failed command is evidence: quote it and its error, fix the cause when it lies in how the command was run, and run it again. After a lost connection, check whether the push or upload happened before repeating it. When a cr open fails, read cr in the claims file first: a number there means the change request exists.

Write every command and result to <REPORT>, ending with the same block you return. Then end with exactly this block:

STATUS: done|blocked|maintenance
REPORT: <REPORT>
CHANGE_REQUEST: #<number> in project <[reporting] project from the goodflows config>
URL: <url from goodflows cr status --json, or none when it is null>
BRANCH: <the current branch>
FINAL_SHA: <FINAL_SHA>
LOCAL_HEAD: <actual local SHA at return>
HEAD: <SHA pushed in this invocation, or none>
INTENT_SET: <not uploaded, or the upload's change_approval: recorded, with the added ids or none; or not recorded, with its reason and the ids of scenarios the change's qa-scenarios.md has that the approved version's lacks>
VERDICT: not_requested|pending|blocked|needs_review|mergeable
REASONS:
- <rule> | <subject> | <message>
REVIEW:
- <item id> | <what a person must decide> | <the answers it allows>
QUESTIONS:
- scenario <n> | <REPORT> | <the question for a person> | Recommend: <option, or none>
BLOCKERS:
- <evidence, or none>
```
