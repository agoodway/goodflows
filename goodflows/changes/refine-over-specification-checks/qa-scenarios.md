---
format: qa-scenarios/2
source: intent
change: "refine-over-specification-checks"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "A late addition is checked once, with no second round of questions"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write checks late additions for excess once"
        implied: true
  - id: 2
    name: "A non-goal the person agreed to survives the over-spec check"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "The checks keep what the person agreed to"
        implied: true
  - id: 3
    name: "The handover explains a remaining warning"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write explains the warnings that remain"
        implied: true
  - id: 4
    name: "Copied scenarios give no warning"
    priority: must
    covers:
      - capability: "change-validation"
        requirement: "The offline scenario warning counts only what the change adds or rewrites"
        implied: true
  - id: 5
    name: "Added and rewritten scenarios still give the warning"
    priority: must
    covers:
      - capability: "change-validation"
        requirement: "The offline scenario warning counts only what the change adds or rewrites"
        implied: true
  - id: 6
    name: "Scenarios copied from a dependency give no warning"
    priority: should
    covers:
      - capability: "change-validation"
        requirement: "The offline scenario warning counts only what the change adds or rewrites"
        implied: true
---

# QA: refine-over-specification-checks

Run against this checkout's build. Scenarios 1 to 3 are sessions of the installed gf-change-write in the verify skill's scratch checkout, with its isolated server and disposable key. The verify agent runs each check itself, as that skill says. Results are judged on the saved check inputs and reports, the saved messages and the pushed version. Scenarios 4 to 6 run `goodflows change validate --local` in a scratch repository and need no server.

## Scenarios

### 1. A late addition is checked once, with no second round of questions (Must)

1. In a planning session, let the first over-spec check finish. Then, as a fix for a builder check finding, add a decision that settles a behavior and a requirement line that repeats that decision's reasoning. Answer the round of check questions.
   - Expect: before the handover, the over-spec check runs a second time and is given the added text as the only text to propose cuts to.
   - Expect: the pushed version still has the decision and no longer has the repeated reasoning.
   - Expect: the session shows no question to the person between their answers and the handover, one run of the builder check and two of the over-spec check.

### 2. A non-goal the person agreed to survives the over-spec check (Must)

1. In a planning session, write a change where a non-goal and a `by: user` decision both rule out the same feature, and a requirement repeats that decision's reasoning. Run the checks and hand over.
   - Expect: the over-spec check proposes a cut for the requirement's text and none for the non-goal or the decision.
   - Expect: the version handed over has both the non-goal and the decision.
   - Expect: the handover names the overlap between them.

### 3. The handover explains a remaining warning (Must)

1. In a planning session, write a change with a requirement whose 4 new scenarios each settle a different ambiguous boundary, so validation warns about it. Hand over.
   - Expect: the version handed over still has all 4 scenarios.
   - Expect: the change is in `ready_for_human`.
   - Expect: the handover names the warning and says why it stands.

### 4. Copied scenarios give no warning (Must)

1. In a scratch repository, give a durable requirement 5 scenarios. Write a change that modifies one sentence of the requirement and keeps the 5 scenarios as they are. Run `goodflows change validate <id> --local --json`.
   - Expect: exit code 0 and an empty `warnings` list for the change.
2. Change only the whitespace inside one copied scenario and run it again.
   - Expect: exit code 0 and an empty `warnings` list.
3. Also rename the requirement in the same change, modify it under its new name, and run it again.
   - Expect: exit code 0 and an empty `warnings` list.
4. Add 3 new scenarios to the modified requirement and run it again.
   - Expect: exit code 0 and an empty `warnings` list.

### 5. Added and rewritten scenarios still give the warning (Must)

1. Take the change from scenario 4 with its 5 copied and 3 new scenarios. Change the text of one copied scenario and keep its name. Run `goodflows change validate <id> --local --json`.
   - Expect: exit code 0 and one warning on the capability's delta that names the requirement and the count 4.
2. Undo that edit, rename one copied scenario instead, and run it again.
   - Expect: exit code 0 and the same warning with the count 4.
3. In another change, add a new requirement with 4 scenarios and run it on that change.
   - Expect: exit code 0 and one warning that names the new requirement and the count 4.

### 6. Scenarios copied from a dependency give no warning (Should)

1. Write a change that adds a requirement with 5 scenarios, and a second change that depends on it and modifies one sentence of that requirement. Run `goodflows change validate <second id> --local --json`.
   - Expect: exit code 0 and an empty `warnings` list for the second change.
