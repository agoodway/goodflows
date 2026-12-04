## ADDED Requirements

### Requirement: gf-change-build pushes nothing while a question is held
Refs: G1, A1, A2, D1, D2, D5, D8, D11, D13
While `.goodflows/build/<id>/held.md` has a `question` line, the gf-change-build skill SHALL NOT run ship, neither the first ship nor any ship in the verdict loop, so it pushes and uploads nothing. It SHALL end the run with the final report, which SHALL ask each held question and say that nothing was pushed because they are open, and that close's commit and the build's reports exist only in this checkout until the answers ship. It SHALL NOT offer to record review answers while a question is held. `not_verified` lines SHALL NOT hold a push, and neither SHALL a `question` line raised from a scenario that fails on the server but passes locally.

### Requirement: gf-change-build applies held answers in one push
Refs: G1, D4, D7, D9, D10, D14
When a person answers held questions after a run that held its push, the gf-change-build skill SHALL apply every answer given, remove those `question` lines, run verify, fix and close again, archiving when nothing is held, and SHALL then push the answers in one head. A question still unanswered SHALL hold again. Once the change is archived, an answer that changes a requirement or a `by: user` decision SHALL edit `goodflows/specs/` directly, with the person's answer as the approval. Before archiving, an answer that changes a `by: user` decision, a requirement or `qa-scenarios.md` SHALL still send the change back to `status: proposed` before any push, and SHALL discard the saved approved text so that the next approval is what the bars check compares against. That run SHALL end without verify, close or a push and say that the change waits on the person's approval; the run after the approval SHALL verify, close and push what changed since close's last commit.

### Requirement: A person can ship with questions held
Refs: D3, D6
When the person tells gf-change-build to ship with questions held, the skill SHALL ship as it would with no question held, keeping each open question in `held.md` and in `verification.md`'s `open` list. The instruction SHALL come from the request's prose and SHALL cover only the run that request starts, including its verdict loop, and only the questions open when it was given; a later question or a later run SHALL hold again.

### Requirement: gf-change-land shows a held build's questions
Refs: D12
When gf-change-land runs gf-change-build and the build returns held, gf-change-land SHALL show the person the held questions and SHALL NOT run gf-change-build again until the person answers them or says to ship anyway.
