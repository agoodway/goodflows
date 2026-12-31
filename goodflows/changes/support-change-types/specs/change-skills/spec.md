## ADDED Requirements

### Requirement: gf-change-write settles the type first
Refs: D1, D5, G1, G2
The gf-change-write skill SHALL settle a change's type before its other questions. It SHALL propose `fix` for behavior that is wrong today, `chore` for work that changes nothing a user or another system would notice, and `feature` for the rest, say why, and use the type the person names when they name one, or the type a change already on the server was created with. It SHALL create a new change with that type. When the person's answers or what the skill finds show the type no longer fits, it SHALL propose the type that does, before it writes the change or in the handover. gf-change-write, gf-change-build and gf-change-merge SHALL stop before they create, build or merge a `fix` or a `chore` when the installed goodflows has no `change new --type`, saying to upgrade goodflows.

### Requirement: gf-change-write plans a fix from its reproduction
Refs: D6, G1, A1
For a `fix`, the gf-change-write skill SHALL reproduce the bug on the current code before it asks the person anything the reproduction could answer, and SHALL then ask only what is still unclear. The change SHALL state the symptom, the cause, marked as a hypothesis when nothing has confirmed it, and the expected behavior, and SHALL have at least one Must scenario that says it reproduces the bug. It SHALL add a spec delta when a durable spec contradicts the expected behavior, and MAY otherwise leave it out; gf-change-build SHALL take the expected behavior the change states as specified, and SHALL NOT hold a question because no requirement states it. When the skill cannot reproduce the bug, it SHALL tell the person what it tried and offer to try again with more detail, to plan the work as a `feature`, or to stop, and SHALL NOT write a `fix`.

### Requirement: gf-change-write plans a chore with one confirmation
Refs: D7, G1
For a `chore`, the gf-change-write skill SHALL ask the person one question, whether its statement of why and what the change covers is right, and SHALL take a yes as the instruction to write it, under the same rules on who may say it. It SHALL ask more only when the request leaves the scope open. It SHALL run the review check, and SHALL skip the builder check and the over-spec check. The chore SHALL still wait in `ready_for_human` for the person's approval before it is built.

### Requirement: gf-change-build sees a fix's bug fail before it fixes it
Refs: D8, G2, A1
For a `fix`, gf-change-build SHALL run each Must scenario that says it reproduces the bug, or every Must scenario when none says so, once on the unchanged code before anything changes code, in local mode too. When one passes there, fails in another way than the change describes, or cannot be run, the build SHALL change no code and SHALL end with that scenario held as a question. Only a corrected change or scenario, approved again, or removing what kept the scenario from running SHALL let the build go on; no answer SHALL waive the reproduction. When every one fails as the change describes, the build SHALL go on, and `verification.md` SHALL record, for each, the failure with the commit it ran on, and the pass on the files `verification.md` lists. A resumed build SHALL keep a failure already recorded for the scenario as approved. When the branch already has code changes and none is recorded, it SHALL run the scenario on the branch's merge base with the target instead.

### Requirement: gf-change-build builds a chore without scenarios
Refs: D3, D9, G1
For a `chore`, gf-change-build SHALL upload no scenario set and drive none, and SHALL NOT treat the missing `qa-scenarios.md` or spec delta as a problem at any step. It SHALL NOT need a verify skill, and neither SHALL gf-change-merge unless the verdict grades a set. It SHALL still run the repository's full check gate and every verify check that needs no scenario or requirement, the production-risk review included, review the diff against the change's stated scope, record the results in `verification.md`, archive the change and take its change request to a verdict as for the other types.

### Requirement: gf-change-build stops when a chore changes behavior
Refs: D10, G2, A1
When a `chore`'s diff changes something a user or another system would notice, gf-change-build SHALL push no further code, SHALL end naming that behavior, and SHALL ask the person whether to take it out or to make the change a `fix` or a `feature`. An instruction to ship with questions held SHALL NOT waive this. It SHALL NOT change the type by itself. Before the change is archived, a change of type SHALL go back for re-approval as an edit to a `by: user` decision does, and gf-change-write SHALL first plan what the new type needs, under that type's rules. Once it is archived its type SHALL NOT change, and the skill SHALL offer only to take the behavior out or to close the change request and plan that behavior as a new change.

### Requirement: The other skills accept a chore without scenarios
Refs: D3, D9, G1
For a change request that links a `chore`, and for a `chore` in local mode, gf-change-land SHALL ask for no scenario-set approval, gf-change-merge SHALL need none and SHALL keep its other checks, and gf-change-request SHALL write claims that name no scenario set.
