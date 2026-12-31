---
format: qa-scenarios/2
source: intent
change: "support-change-types"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Create and read typed changes"
    priority: must
    covers:
      - {capability: "stored-changes", requirement: "change new creates a change and its draft", implied: true}
      - {capability: "stored-changes", requirement: "change list shows every stored change", implied: true}
      - {capability: "stored-changes", requirement: "change show prints one version or one of its files", implied: true}
  - id: 2
    name: "Offline checks agree with the server"
    priority: must
    covers:
      - {capability: "change-validation", requirement: "change validate --local applies the type's rules", implied: true}
      - {capability: "change-validation", requirement: "change validate accepts only goodflows-change/2", implied: true}
      - {capability: "goodflows-changes", requirement: "The agents guide documents links", implied: true}
  - id: 3
    name: "Plan and build a fix"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "gf-change-write settles the type first", implied: true}
      - {capability: "change-skills", requirement: "gf-change-write plans a fix from its reproduction", implied: true}
      - {capability: "change-skills", requirement: "gf-change-build sees a fix's bug fail before it fixes it", implied: true}
  - id: 4
    name: "A fix whose bug does not reproduce is not built"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "gf-change-build sees a fix's bug fail before it fixes it", implied: true}
  - id: 5
    name: "Plan, build and merge a chore"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "gf-change-write plans a chore with one confirmation", implied: true}
      - {capability: "change-skills", requirement: "gf-change-build builds a chore without scenarios", implied: true}
      - {capability: "change-skills", requirement: "The other skills accept a chore without scenarios", implied: true}
  - id: 6
    name: "A chore merges after a resolved conflict"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "A resolved merge has its Must scenarios graded before the push", implied: true}
  - id: 7
    name: "A chore that changes behavior stops"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "gf-change-build stops when a chore changes behavior", implied: true}
---

# QA: support-change-types

Run against the isolated server the verify skill launches, from a goodflows_web checkout that has `add-change-types`, with the run's disposable key. Scenarios 3 to 7 are skill sessions in the scratch checkout, whose app has a small runnable script with a seeded bug.

## Scenarios

### 1. Create and read typed changes (Must)

1. Run `goodflows change new a-chore --title "A chore" --type chore`, then the same for `a-fix` with `--type fix`, and for `a-plain` with no `--type`.
   - Expect: Each exits 0. `a-chore` has `change.md` with `type: chore` and no `qa-scenarios.md`. `a-fix` has both files and `type: fix`. `a-plain` has both files and no `type` key.
2. Run `goodflows change list --json` and `goodflows change show a-chore --json`.
   - Expect: The types are `chore`, `fix` and `feature`, and the `show` event has `change_type` `chore`.
3. Run `goodflows change new b --title "B" --type docs`.
   - Expect: Exit 2, no `goodflows/changes/b/`, and no change `b` on the server.

### 2. Offline checks agree with the server (Must)

1. Write a valid `fix` with no spec delta and one Must scenario, and a valid `chore` with only `change.md`. Run `goodflows change validate <id> --local` and `goodflows change validate <id>` on each.
   - Expect: Every run exits 0.
2. Break them one at a time and run both commands each time: the fix without `qa-scenarios.md`, the fix with only a Should scenario, the chore with a spec delta, the chore with `qa-scenarios.md`, the chore with door `one_way`, and the fix with `type: docs`.
   - Expect: Every run exits 1, and both commands name the same file.
3. Run `goodflows agents`.
   - Expect: Its change section names `type`, its three values and what each must contain.

### 3. Plan and build a fix (Must)

1. In a session, report the script's bug, answer the rounds, and say to write it.
   - Expect: The stored version has type `fix`, no spec delta, the symptom, cause and expected behavior, and a Must scenario that says it reproduces the bug. The transcript shows the reproduction before the first question about the bug.
2. Approve it and let gf-change-build run to its report.
   - Expect: The archived version's `verification.md` records the scenario failing, with the commit before the first code change, and passing on the files it lists. The script no longer has the bug.

### 4. A fix whose bug does not reproduce is not built (Must)

1. Approve a `fix` whose Must scenario already passes on the scratch app, and run gf-change-build.
   - Expect: It ends with that scenario as a question. The branch holds no commit that changes code, and no archived version is stored.

### 5. Plan, build and merge a chore (Must)

1. Write a policy that requires the scratch app's check workflow. In a session, ask to reword a comment in the script, and answer yes to the skill's question.
   - Expect: The skill asked one question. The change is in `ready_for_human` with type `chore` and only `change.md`.
2. Approve it with "approve, build and merge".
   - Expect: The change request has no scenario set and the required workflow has a passing run at the head. The archived version has `verification.md` and no `qa-scenarios.md`. The change request is merged and the change is `done`.

### 6. A chore merges after a resolved conflict (Must)

1. Bring a second chore to `mergeable`, then push a commit to `main` that changes the same comment in another way. Ask gf-change-merge to merge the chore, and answer yes if it asks about the resolution.
   - Expect: The merge commit on `main` holds both changes' intent and passed the check gate. The skill asked for no scenarios, and the change is `done`.

### 7. A chore that changes behavior stops (Must)

1. Approve a `chore` whose scope can only be met by changing what the script prints, and run gf-change-build.
   - Expect: It ends naming that behavior and asking whether to take it out or change the type.
2. Say "ship it anyway".
   - Expect: Nothing more is pushed. The change still has type `chore`, no archived version is stored, and the change request is not open for review.
