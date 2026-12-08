---
format: qa-scenarios/2
source: intent
change: "build-on-change-approval"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "gf-change-write says approval authorizes the build and starts it"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write builds a change once the person approves it"
        implied: true
  - id: 2
    name: "gf-change-write holds the build only on an explicit hold and offers Approve and build"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write builds a change once the person approves it"
        implied: true
  - id: 3
    name: "gf-change-write builds an approved change on request and refuses an unapproved one"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write builds a change once the person approves it"
        implied: true
  - id: 4
    name: "A merge named at approval is the merge yes and lapses after a review round"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A merge named with the answers is the merge yes"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-merge accepts the merge yes gf-change-land took"
        implied: true
  - id: 5
    name: "gf-change-land runs gf-change-build on the agent's reasons without offering"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-land runs gf-change-build on the agent's reasons without offering"
        implied: true
---

# QA: build-on-change-approval

Run these against a goodflows binary built from the branch, in an empty scratch directory, with no server: run `goodflows skills install --harness amp` there and read the skill files it writes under `.agents/skills/`.

## Scenarios

### 1. gf-change-write says approval authorizes the build and starts it (Must)

1. Read `.agents/skills/gf-change-write/SKILL.md`.
   - Expect: the hand-over step says that once the person approves and the change is set to `status: approved`, the agent runs gf-change-build on the change with no further yes, in the same session, or in a build thread only when the person asked for one or the build needs another environment.
   - Expect: no line tells the agent to stop after approval ("Name these and stop"), that another agent implements the change, or to start the build in a new session by default.
   - Expect: when the session is on the default branch, the approval also covers creating a new branch for the build, and it never reuses a branch it did not create.
   - Expect: an approval relayed by another agent or a brief does not approve the change.

### 2. gf-change-write holds the build only on an explicit hold and offers Approve and build (Must)

1. Read the hand-over step of `.agents/skills/gf-change-write/SKILL.md`.
   - Expect: an approving message that says to hold, such as "approve, don't build yet", or a brief that forbids building, keeps the build from starting, and silence is not a hold.
   - Expect: the handover offers "Approve and build" as a suggested reply, and offers no reply that names a merge.

### 3. gf-change-write builds an approved change on request and refuses an unapproved one (Must)

1. Read the rules of `.agents/skills/gf-change-write/SKILL.md`.
   - Expect: a request to build a change that is not approved, including "build it" at the handover with no word of approval, gets the answer that the change needs approval first, with "Approve and build" offered.
   - Expect: a request to build an approved change starts gf-change-build.

### 4. A merge named at approval is the merge yes and lapses after a review round (Must)

1. Read `.agents/skills/gf-change-write/SKILL.md`, `.agents/skills/gf-change-land/SKILL.md` and `.agents/skills/gf-change-merge/SKILL.md`.
   - Expect: an approving message that names a merge, such as "approve, build and merge", counts as the merge yes for the first head the build brings to mergeable.
   - Expect: that yes lapses once the person answers any review round on the change request before it is mergeable, after which gf-change-land asks again whether to merge.
   - Expect: an approving message that names no merge leaves the change request unmerged.
   - Expect: a head gf-change-build pushes before mergeable does not make that yes lapse, and approving only the intent set that matches the approved `qa-scenarios.md` apart from its `specs` line does not either.
   - Expect: any other answer recorded on the change request, through any channel, an answer to a held build question, "ship anyway", or a head the build did not push makes it lapse.
   - Expect: the yes does not apply in local mode.
   - Expect: the yes lapses when the change goes back to `status: proposed`, and does not carry to a separate build thread, which the person is told.
   - Expect: when gf-change-build stops at mergeable while that yes stands, it continues as gf-change-land, which runs gf-change-merge, and the final report says the merge is running.

### 5. gf-change-land runs gf-change-build on the agent's reasons without offering (Must)

1. Read the step of `.agents/skills/gf-change-land/SKILL.md` that hands agent reasons to gf-change-build.
   - Expect: when the remaining reasons are the agent's own, it runs gf-change-build without offering or asking first, and reads the verdict again with the result.
   - Expect: while gf-change-build's last run returned held, it waits for the person's answers instead.
   - Expect: when the person approves an edited change again, gf-change-write sets it approved and resumes the build once, under the same hold rule; gf-change-land never sets the status.
