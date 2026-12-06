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
        requirement: "A committed resolution is reported before the merge result is graded"
        implied: true
      - capability: "change-merge"
        requirement: "The resolution reasons are handled before the push"
        implied: true
  - id: 7
    name: "A missing required workflow on the merged commit is run, then the merge lands"
    priority: must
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
   - Expect: its `patch_id` equals `git patch-id --stable` computed by hand on the diff from `git merge-tree --write-tree <M^1> <M^2>` to M, limited to `notes/plan.txt`.
2. Run the same command on a commit with one parent.
   - Expect: exit 1 and no request to the resolution route in the server log.

### 2. The same resolution reported twice gets the same patch_id (Must)

1. Release the lease, acquire again on the same base, rebuild the same resolution as a new commit M2 with a different author date, and report it.
   - Expect: M2's `patch_id` equals M's, and its `commit` differs.

### 3. An older server leads to unsupported, not a 404 (Must)

1. Run `goodflows cr lease resolution <id> --commit M --json` against the `old-server` stub.
   - Expect: exit 1, error code `unsupported`, and the stub's log shows no `PUT` request.

### 4. Refusals are named (Must)

1. Report under a released lease, then under a lease whose change request got a new head.
   - Expect: exit 1 with code `lease_not_active`, then exit 1 with code `stale_head` and the current head in the message.

### 5. A needs_review heartbeat refusal says so (Must)

1. Hold a lease, make the verdict `needs_review` (add a needs_review `[[paths]]` glob the head touches), and run `goodflows cr lease heartbeat <id> --json`.
   - Expect: exit 1 with code `needs_review`, and a second heartbeat reports `lease_not_active`.

### 6. gf-change-merge reports before grading and stops on merge_conflict_resolved (Must)

1. Add `[[paths]] glob = "scripts/**" outcome = "needs_review"`, answer the head's path item, make the conflict in `scripts/build.sh`, and ask the agent to merge.
   - Expect: the server's events show `merge_resolution_reported` before any merge-result run upload, the agent stops and points to gf-change-land, `main` is unchanged, and the lease is released.
2. Approve the `merge_conflict_resolved` item and ask the agent to merge again.
   - Expect: the new report has the same `patch_id`, the item stays answered, and `main` gets the merge commit.

### 7. A missing required workflow on the merged commit is run, then the merge lands (Must)

1. Set `evidence.required_workflows = ["default"]`, upload a passing run for the head, make the conflict in `notes/plan.txt`, and ask the agent to merge.
   - Expect: a workflow run whose `source.commit` is the merged commit is uploaded before the push, and `main` gets that commit.
