---
format: qa-scenarios/2
source: intent
change: "hold-push-for-held-questions"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "A build question holds the first push"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-build pushes nothing while a question is held"
        implied: true
  - id: 2
    name: "A check that could not run does not hold the push"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-build pushes nothing while a question is held"
        implied: true
  - id: 3
    name: "Answers land in one push"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-build applies held answers in one push"
        implied: true
  - id: 4
    name: "Ship anyway ships with the questions open"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "A person can ship with questions held"
        implied: true
  - id: 5
    name: "A question from the verdict loop holds the next push"
    priority: should
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-build pushes nothing while a question is held"
        implied: true
  - id: 6
    name: "gf-change-land shows a held build's questions"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-land shows a held build's questions"
        implied: true
---

# QA: hold-push-for-held-questions

Run these by having an agent run the gf-change-build skill from the branch (installed with `goodflows skills install`) in a scratch git checkout with a bare `origin` and a `goodflows.toml` whose project points at an isolated GoodFlows Web server. Use a small approved change `try-hold` with one requirement that cites a `by: user` decision the code cannot meet as written, so the build sets it aside as a question.

## Scenarios

### 1. A build question holds the first push (Must)

1. Run gf-change-build on `try-hold`.
   - Expect: `.goodflows/build/try-hold/held.md` has a `question` line for the requirement, `git ls-remote origin` shows no branch for the build, no change request exists on the server, and the final report asks the question and says nothing was pushed because it is open.

### 2. A check that could not run does not hold the push (Must)

1. Run gf-change-build on a change whose only held line is `not_verified`: delete `.goodflows/build/<id>/change-approved.md` after preflight, so the bars check reports its decision check as not verified.
   - Expect: the branch is on `origin`, a change request exists with a verdict, and `held.md` still lists the `not_verified` line.

### 3. Answers land in one push (Must)

1. After scenario 1, answer the question by choosing how the code meets the requirement as written, an answer that changes no decision, requirement or `qa-scenarios.md`, and run gf-change-build again.
   - Expect: `held.md` has no `question` line, the change is archived under `goodflows/changes/archive/`, and the branch on `origin` has the code, the archived change and the durable spec.
2. Read the ship report and `goodflows cr status --json`.
   - Expect: one ship round ran between applying the answers and the first verdict, and the change request's head equals the branch's tip on `origin`.
3. Repeat scenario 1 on a fresh copy, answer with an edit to a `by: user` decision, approve the change again, and run gf-change-build.
   - Expect: the run pushes once and `held.md` gains no question about the person's own edit.

### 4. Ship anyway ships with the questions open (Must)

1. After scenario 1, tell gf-change-build to ship with the question open.
   - Expect: the branch is pushed, a change request exists, the change is not archived, and `verification.md`'s `open` list and `held.md` both still hold the question.

### 5. A question from the verdict loop holds the next push (Should)

1. On a pushed change request whose verdict has `must_failed` for a scenario that fails on the server but passes locally, plus a `must_failed` that verify can fix, let gf-change-build's verdict loop run.
   - Expect: it adds a `question` line for the first and fixes the second, and since the only open question is the server-only one, it ships the fix in one new head.
2. Repeat with a held question raised in the verdict loop by a review suggestion to delete a test.
   - Expect: it pushes no new head and uploads nothing, and the final report asks the question.

### 6. gf-change-land shows a held build's questions (Must)

1. On a change request whose verdict has an agent reason, ask gf-change-land to get it mergeable while the build will hold on a question.
   - Expect: gf-change-land runs gf-change-build once, then shows the held question to the person, and the build's step log shows no second run.
