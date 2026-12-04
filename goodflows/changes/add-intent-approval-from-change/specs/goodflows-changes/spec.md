## ADDED Requirements

### Requirement: Change request skills ask for intent set approval only when the verdict lists it
Refs: D7, G2
The gf-change-build and gf-change-land skills SHALL ask a person to approve an intent set only when the change request's verdict lists a `scenario_set_approval` reason, and SHALL report the upload's `change_approval` answer instead. The gf-change-write skill SHALL tell the person that approving the change also approves its intent set when the uploaded set matches the approved change's `qa-scenarios.md`, and that gf-change-land asks for set approval only when the verdict still lists it.

### Requirement: A build that only adds a covering scenario keeps the change approved
Refs: D8, G3
The gf-change-build skill SHALL allow a build to add a scenario to `qa-scenarios.md` that covers a requirement already in the delta, when no existing scenario is removed, demoted or reworded. The change SHALL stay `approved`, the edit SHALL be recorded as a `by: agent` decision whose `why` starts with "Found while building:", and the ship step SHALL upload the new set with `goodflows cr scenarios upload`, which pushes the change and asks for approval from it. The gf-change-write skill's rule for later edits to an approved change SHALL state the same exception, and the `goodflows agents` guide SHALL describe it where it describes build edits.
