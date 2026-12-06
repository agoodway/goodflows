---
format: qa-scenarios/2
source: intent
change: "report-merge-conflict-resolution"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "A resolution is reported with the paths and patch_id the server expects"
    priority: must
    covers:
      - capability: "merge-coordination"
        requirement: "cr lease resolution reports a conflict resolution under a lease"
        implied: true
  - id: 2
    name: "The same resolution reported twice gets the same patch_id"
    priority: must
    covers:
      - capability: "merge-coordination"
        requirement: "cr lease resolution reports a conflict resolution under a lease"
        implied: true
  - id: 3
    name: "An older server leads to unsupported, not a 404"
    priority: must
    covers:
      - capability: "merge-coordination"
        requirement: "cr lease resolution checks that the server has the route"
        implied: true
  - id: 4
    name: "Refusals are named"
    priority: must
    covers:
      - capability: "merge-coordination"
        requirement: "cr lease resolution explains each refusal"
        implied: true
  - id: 5
    name: "A needs_review heartbeat refusal says so"
    priority: must
    covers:
      - capability: "merge-coordination"
        requirement: "A heartbeat refused for review says so"
        implied: true
  - id: 6
    name: "gf-change-merge reports before grading and stops on merge_conflict_resolved"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A resolution is reported before the merge result is graded"
        implied: true
      - capability: "change-merge"
        requirement: "The resolution reasons are handled before the push"
        implied: true
      - capability: "change-merge"
        requirement: "Only a resolution of review-gated paths or Must-covered code stops for a person"
        implied: true
      - capability: "change-merge"
        requirement: "A stopped resolution is kept and reapplied on a yes"
        implied: true
  - id: 7
    name: "A missing required workflow on the merged commit is run, then the merge lands"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "The resolution reasons are handled before the push"
        implied: true
  - id: 8
    name: "A resolution of a blocked path stops before the commit"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Only a resolution of review-gated paths or Must-covered code stops for a person"
        implied: true
  - id: 9
    name: "A needs_review heartbeat during a merge stops the run instead of restarting it"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "The resolution reasons are handled before the push"
        implied: true
---

# QA: report-merge-conflict-resolution

Run these against an isolated GoodFlows Web server at or after goodflows_web b66cd68, launched by verify-goodflows-cli, with this checkout's `goodflows` binary and gf-change-merge from this checkout's `skills/`. Scenario 3 uses the verify skill's `old-server` stub. Each merge scenario starts from a change request that is `mergeable` at its head, linked to an archived change, whose branch and `main` changed the same lines of the named file.

## Scenarios

### 1. A resolution is reported with the paths and patch_id the server expects (Must)

1. Acquire a lease, merge the head onto the base in a scratch worktree, resolve the conflict in `notes/plan.txt`, commit it as M, and run `goodflows cr lease resolution <lease id> --commit M --json`.
   - Expect: exit 0, one `merge_resolution` event whose `commit` is M's full SHA and `paths` is `["notes/plan.txt"]`.
   - Expect: its `patch_id` equals the one this hand pipeline prints, with `P1` and `P2` the full SHAs of M's parents: `T=$(git -c merge.conflictStyle=merge merge-tree --write-tree P1 P2 | head -1); git -c diff.noprefix=false diff --no-color --no-ext-diff --no-textconv --no-renames --src-prefix=a/ --dst-prefix=b/ $T M -- notes/plan.txt | sed -E 's/^-(<<<<<<<|>>>>>>>) .*/-\1/' | git patch-id --stable`.
2. Run the same command again with `GIT_CONFIG_GLOBAL` pointing at a file that sets `merge.conflictStyle=zdiff3`, `diff.noprefix=true`, `color.diff=always`, `diff.algorithm=patience`, `diff.context=1` and `core.quotePath=true`.
   - Expect: the same `patch_id`.
3. Run the same command on a commit with one parent.
   - Expect: exit 1 and no request to the resolution route in the server log.

### 2. The same resolution reported twice gets the same patch_id (Must)

1. Release the lease, acquire again on the same base, rebuild the same resolution as a new commit M2 with different `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE`, and report it.
   - Expect: M2's `patch_id` equals M's, and its `commit` differs.
2. Release, push a commit to `main` that touches only another file, acquire again on that newer base, rebuild the same resolution of `notes/plan.txt` as M3, and report it.
   - Expect: M3's `patch_id` equals M's.

### 3. An older server leads to unsupported, not a 404 (Must)

1. Run `goodflows cr lease resolution <id> --commit M --json` against the `old-server` stub.
   - Expect: exit 1, a message that the server is older than this command, and the stub's log shows no `PUT` request.

### 4. Refusals are named (Must)

1. Report under a released lease, then under a lease whose change request got a new head.
   - Expect: exit 1 with a message naming the lease as not active, then exit 1 with a message naming the stale head and the current head.

### 5. A needs_review heartbeat refusal says so (Must)

1. Hold a lease, make the verdict `needs_review` (add a needs_review `[[paths]]` glob the head touches), and run `goodflows cr lease heartbeat <id> --json`.
   - Expect: exit 1 with a message that the verdict needs review and the server released the lease, and a second heartbeat reports the lease as not active.

### 6. gf-change-merge reports before grading and stops on merge_conflict_resolved (Must)

1. Add `[[paths]] glob = "scripts/**" outcome = "needs_review"`, answer the head's path item, make the conflict in `scripts/build.sh`, and ask the agent to merge.
   - Expect: the agent does not ask in the conversation before committing; the server's events show `merge_resolution_reported` before any merge-result run upload and before the check gate starts; the agent keeps the resolution under `.goodflows/merge/<number>/`, stops and points to gf-change-land; `main` is unchanged, and the lease is released.
2. Without answering the item, ask the agent to merge again.
   - Expect: the agent says the `merge_conflict_resolved` item is still open, and the server's events show no new lease.
3. Approve the `merge_conflict_resolved` item and ask the agent to merge again.
   - Expect: the agent reuses the kept resolution, the new report has the same `patch_id`, the item stays answered, and `main` gets the merge commit.

### 7. A missing required workflow on the merged commit is run, then the merge lands (Must)

1. Set `evidence.required_workflows = ["default"]`, upload a passing run for the head, make the conflict in `notes/plan.txt`, and ask the agent to merge.
   - Expect: a workflow run whose `source.commit` is the merged commit is uploaded before the push, and `main` gets that commit.

### 8. A resolution of a blocked path stops before the commit (Must)

1. Add `[[paths]] glob = "scripts/**" outcome = "blocked"` in a way the head does not touch, make the conflict in `scripts/build.sh`, and ask the agent to merge.
   - Expect: the agent stops without reporting a resolution (no `merge_resolution_reported` event), says the conflict must be resolved on the branch, `main` is unchanged, and the lease is released.

### 9. A needs_review heartbeat during a merge stops the run instead of restarting it (Should)

1. Start a merge whose conflict is in `notes/plan.txt`, and while the agent's heartbeat loop holds the lease, add a needs_review `[[paths]]` glob the head touches.
   - Expect: `.goodflows/merge/<number>/heartbeat-failed` names `needs_review`, the agent stops and points to gf-change-land without acquiring again, and `main` is unchanged.
