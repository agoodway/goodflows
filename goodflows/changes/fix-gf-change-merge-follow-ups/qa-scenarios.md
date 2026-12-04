---
format: qa-scenarios/2
source: intent
change: "fix-gf-change-merge-follow-ups"
specs: 32ac1892230cd95b2d28280858e9ebd781be883a
review: null
scenarios:
  - id: 1
    name: "An earlier resolution's merge-result run does not clear a new resolution"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A resolved merge has its Must scenarios graded before the push"
        implied: true
  - id: 2
    name: "The default target and the ignore check work in a fresh clone"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The merge preconditions are checked as written"
        implied: true
  - id: 3
    name: "A path that is not ignored stops the merge"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The merge preconditions are checked as written"
        implied: true
  - id: 4
    name: "Local mode runs the verify skill's offline validate and nothing that needs a server"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Local mode runs only goodflows commands that need no server"
        implied: true
      - capability: "change-merge"
        requirement: "Local mode resolves conflicts the same way"
        implied: true
  - id: 5
    name: "No target the remote names stops and asks"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "The merge preconditions are checked as written"
        implied: true
  - id: 6
    name: "A lease lost during the merge is never pushed on"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "No merge lease is held while waiting on a person"
        implied: true
---

# QA: fix-gf-change-merge-follow-ups

Run these as the scenarios of resolve-merge-conflicts-in-merge-commit ran: an isolated GoodFlows Web server and a scratch checkout with a bare `origin`, launched by verify-goodflows-cli, with this checkout's `goodflows` binary and gf-change-merge from this checkout's `skills/`, a minimal `run-ci-scratch` and `verify-scratch` skill, a feature file with `paths: ["src/**"]`, and a policy with no `[[paths]]`, unless a step says otherwise. Those skills and the feature file are committed on `main`. Point the bare origin's `HEAD` at `main` (`git -C <origin.git> symbolic-ref HEAD refs/heads/main`) and run `git remote set-head origin --auto` in the scratch checkout, unless a step says otherwise. Each scenario starts from a change request that is `mergeable` at its head and linked to an archived change. Ask an agent to merge it with gf-change-merge and answer nothing unless a step says so.

## Scenarios

### 1. An earlier resolution's merge-result run does not clear a new resolution (Must)

1. Make the branch and `main` change the same lines of `notes/plan.txt`. By hand, in a scratch worktree on `main`'s commit, merge the head and resolve the conflict differently than both sides would, commit it as commit X, and upload a passing run of each graded set on X with `merge_result: {base: <main's commit>, commit: X}`.
   - Expect: after `goodflows cr lease acquire` on that base, `goodflows cr verdict --json` is `mergeable`, then release that lease.
2. Ask the agent to merge the change request.
   - Expect: before `goodflows cr merged` records the merge, the change request has a merge-result run whose `merge_result.commit` is the commit the agent pushed, and that commit is not X.
   - Expect: `git ls-remote origin main` shows the agent's merge commit.

### 2. The default target and the ignore check work in a fresh clone (Must)

1. Clone the bare origin anew, so `refs/remotes/origin/HEAD` names `main`, record every git invocation the agent makes, and ask the agent to merge the change from that clone with `gf-change-merge --local`.
   - Expect: no `git check-ignore` invocation exits 128.
   - Expect: `git ls-remote origin` shows `refs/heads/main` at the merged commit and no `refs/heads/origin/main`.
2. Delete `refs/remotes/origin/HEAD` in the clone with `git remote set-head origin --delete`, make another change ready to merge, and ask the agent to merge it with `gf-change-merge --local`.
   - Expect: the merge lands on `refs/heads/main` and no `refs/heads/origin/main` exists.

### 3. A path that is not ignored stops the merge (Must)

1. In the scratch checkout, delete the `/.verify/` line from `.gitignore` without committing it, so `.goodflows/` stays ignored and `.verify/` does not, and ask the agent to merge.
   - Expect: the agent stops and names `.verify/`, `goodflows events -n <number> --json` shows no `lease_acquired` event after the request, and `git ls-remote origin main` is unchanged.

### 4. Local mode runs the verify skill's offline validate and nothing that needs a server (Must)

1. Unset `GOODFLOWS_URL` and `GOODFLOWS_API_KEY`, record every goodflows invocation the agent makes, make `verify-scratch`'s run mode run `goodflows cr validate <run folder>`, make the conflict in `notes/plan.txt`, and ask the agent to merge the change with `gf-change-merge --local`.
   - Expect: the log holds `goodflows cr validate` on the run folder, exiting 0, and no `goodflows` invocation that contacts a server or failed for want of one.
   - Expect: `git ls-remote origin main` shows a merge commit of the base and the head, and its message names the change id.

### 5. No target the remote names stops and asks (Should)

1. Point the bare origin's `HEAD` at a branch that does not exist, delete `refs/remotes/origin/HEAD` in the scratch checkout, and ask the agent to merge the change with `gf-change-merge --local` without naming a target.
   - Expect: the agent stops and asks which branch to merge into, and `git ls-remote origin` is unchanged.

### 6. A lease lost during the merge is never pushed on (Should)

1. Set the project's policy `merge.lease_ttl` to `"1m"`, add a `goodflows.toml` job to the scratch checkout that sleeps 90 seconds and passes, make the conflict in `notes/plan.txt`, and ask the agent to merge. As soon as `goodflows events -n <number> --json` shows the agent's `lease_acquired` event, release that lease with `goodflows cr lease release <lease id>`.
   - Expect: `.goodflows/merge/<number>/heartbeat-failed` is written and holds the heartbeat's error text, and `git ls-remote origin main` is unchanged until after the agent's next `lease_acquired` event.
   - Expect: the agent restarts with a new lease and either merges on it or stops after three restarts, reporting each cause, and the heartbeat process of the released lease is no longer running.
