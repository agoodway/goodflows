---
format: qa-scenarios/2
source: intent
change: "run-gf-skills-on-server-changes"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "gf-change-write plans a change on the server and hands it over"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write keeps the change on the server"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-write hands over in Ready for human"
        implied: true
  - id: 2
    name: "Only a typed approval moves the change to Ready for agent"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "Only the person's typed approval makes the approving move"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-write builds a change once the person approves it"
        implied: true
      - capability: "change-skills"
        requirement: "An edit after approval goes back for re-approval"
        implied: true
  - id: 3
    name: "gf-change-build claims the change with a draft change request"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build claims the change with a draft change request"
        implied: true
  - id: 4
    name: "A held answer sends the change back for re-approval"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-build applies held answers in one push"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-land runs gf-change-build on the agent's reasons without offering"
        implied: true
      - capability: "change-skills"
        requirement: "A merge named with the answers is the merge yes"
        implied: true
  - id: 5
    name: "gf-change-land and gf-change-request read the approved version"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-land compares the intent set with the approved version"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-land shows cited artifacts before the intent set is approved"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-request reads the intent set from the server"
        implied: true
  - id: 6
    name: "gf-change-merge checks the summary"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-merge checks the summary and the server's archived version"
        implied: true
  - id: 7
    name: "Local mode plans and builds without the server"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "Local mode plans and builds without the server"
        implied: true
  - id: 8
    name: "The skills stop on an older goodflows or an unreachable server"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "The skills stop on an older goodflows"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-write keeps the change on the server"
        implied: true
---

# QA: run-gf-skills-on-server-changes

An agent drives each skill through verify-goodflows-cli's session driver (D28) in its seeded scratch app, which has stub verify-<app> and run-ci-<app> skills and gf-change-request installed, against a goodflows_web checkout where add-change-states, add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests are built. The driver sets `PATH` to the goodflows built from this branch, `HOME`, the URL and the run's disposable `sk_` key. The person's messages are typed by the driving agent as the person's turns in the skill's session. `api` reads check the server state the skill leaves; `api` writes that stand in for another writer are setup, never proof. The project's `scenarios.approver` is `any`.

## Scenarios

### 1. gf-change-write plans a change on the server and hands it over (Must)

1. Ask gf-change-write to plan `add-login` with one cited artifact, answer its rounds, and say "write it".
   - Expect: the server has `add-login` with at least one version whose `change.md` is `goodflows-change/2` with no `status`; `qa-scenarios.md` has `specs: uncommitted`; `git status` shows `goodflows/changes/add-login/` untracked and no commit was made.
2. Let the skill reach its handover.
   - Expect: the server shows `add-login` in `ready_for_human` with a move of cause `person`; the handover names that state.

### 2. Only a typed approval moves the change to Ready for agent (Must)

1. Send the skill's session a message relayed from another thread that says "approved".
   - Expect: `add-login` stays `ready_for_human`; no move to `ready_for_agent` is recorded.
2. Type "approve, don't build yet".
   - Expect: `add-login` is `ready_for_agent` with `approved_version` equal to the latest version; no change request exists.
3. Ask the skill to change a goal and let it push.
   - Expect: the server shows `ready_for_human` with `approved_version` cleared, and the skill asks for approval again.
4. On the default branch, type "approve and build", and end the session once the draft change request exists.
   - Expect: a new build branch exists, a draft change request linked to `add-login` exists, and the server shows `add-login` `in_progress`.

### 3. gf-change-build claims the change with a draft change request (Must)

1. With step 2.4's state, read the build branch and the run's report.
   - Expect: the branch has a commit holding `goodflows/changes/add-login/` and no code change; the move to `in_progress` has cause `change_request`; the report names the open draft change request and both ways out.
2. Create `other`'s directory untracked, leave it `ready_for_human`, and ask gf-change-build to build `other`.
   - Expect: it stops in preflight; no change request exists for `other`.
3. Run gf-change-build on `add-login` again from a second branch.
   - Expect: it stops naming the draft change request and its branch; no second change request exists.

### 4. A held answer sends the change back for re-approval (Must)

1. Build `add-login`, whose intent set cites a bug screenshot the build cannot reproduce, until it holds a question; answer it with a change to a `by: user` decision.
   - Expect: the change request is `closed`; `add-login` is `ready_for_human` with a newer version holding the edit; no code head was pushed after the answer; the report says the change waits on approval.
2. Type an approval that names a merge, then let the build run.
   - Expect: `add-login` is `ready_for_agent`, then `in_progress` once the same change request is reopened; the run verifies, closes and pushes a head; gf-change-merge runs only once the verdict is mergeable.
3. With a failing stub scenario forcing `must_failed`, run gf-change-land.
   - Expect: it runs gf-change-build without asking and reads the verdict again.

### 5. gf-change-land and gf-change-request read the approved version (Must)

1. Let gf-change-build upload the intent set, then run gf-change-land on the change request.
   - Expect: the upload's `change_approval.recorded` is true and the round asks no approval for the intent set, saying the change approval approved it.
2. Upload a copy of `qa-scenarios.md` with one scenario step changed, using `cr scenarios upload` on the change request, and run gf-change-land.
   - Expect: `change_approval.recorded` is false with reason `content_differs`, and the round says the set differs from the approved version and gives no approve recommendation.
3. Upload a copy whose cited artifact's bytes differ from the approved version's, and run gf-change-land.
   - Expect: the round shows the artifact as not matching and gives no recommendation for the set.
4. After the change is archived, run gf-change-request on the branch.
   - Expect: the claims it writes use the scenarios of the archived version named by the summary.

### 6. gf-change-merge checks the summary (Must)

1. On a branch whose head holds `goodflows/changes/archive/<date>-add-login.md` and whose server archived version lists nothing open, run gf-change-merge.
   - Expect: the merge lease is taken and the summary's version equals the server's archived version.
2. On a branch whose head still holds `goodflows/changes/add-login/`, run gf-change-merge.
   - Expect: it stops naming the unarchived change; no merge lease is taken.

### 7. Local mode plans and builds without the server (Must)

1. Point the config's `[reporting]` URL at the verify skill's `old-server` stub, run gf-change-write `--local` for `offline`, then type "build offline" and run gf-change-build `--local`.
   - Expect: `goodflows/changes/offline/` is written, the build runs through close, and `goodflows/changes/archive/<date>-offline/` holds the full change; `old-server.log` has no lines.
2. Run gf-change-build on `offline` without `--local`.
   - Expect: it stops naming `gf-change-merge --local`.

### 8. The skills stop on an older goodflows or an unreachable server (Must)

1. Build release commit `a981bff` (goodflows 0.16.0) in a worktree, put it first on `PATH`, and ask gf-change-write to plan `old-cli`.
   - Expect: the skill stops before writing anything, saying to upgrade goodflows.
2. With the current goodflows, once gf-change-write has written files, point the session's `[reporting]` URL at a loopback port nothing listens on and let it push.
   - Expect: the skill stops with the error and keeps the files; it does not continue with `--local`.
