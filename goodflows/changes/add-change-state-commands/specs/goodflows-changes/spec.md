## ADDED Requirements

### Requirement: The agents guide documents the board and its commands
Refs: D17, G1
The change section of `goodflows agents` SHALL list the board states, say which moves a person or agent makes with `change move` and which the change request drives (into `in_review` and `done`), say that moving to `ready_for_agent` is the approval, made under the project's `scenarios.approver` policy and naming the synced version, say that after the start move only an abandon or the change requests move the change and ordinary pushes are refused, and describe `change set`, `change tags`, `change moves`, `change specs push` and `change validate --local`.
