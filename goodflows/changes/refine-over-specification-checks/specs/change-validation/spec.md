## ADDED Requirements

### Requirement: The offline scenario warning counts only what the change adds or rewrites
Refs: D4, D6, G3
`goodflows change validate --local` SHALL warn about the number of scenarios on a requirement only when more than 3 of them are added or rewritten by the change. A scenario of a MODIFIED requirement SHALL NOT count when the requirement it modifies has a scenario with the same name and the same text, ignoring differences in whitespace. The requirement it modifies is the one in the durable spec with the deltas of the change's active dependencies and the change's own renames applied.
