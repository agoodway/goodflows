---
format: qa-scenarios/2
source: intent
change: "resolve-merge-conflicts-in-merge-commit"
specs: 842b419a8637a07aeafeb44c4a0b1d62f7a5dbc0
review: null
scenarios:
  - id: 1
    name: "A conflict in an unmapped, ungated path merges without asking"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A merge conflict is resolved in the temporary merge commit"
        implied: true
      - capability: "change-merge"
        requirement: "A resolved merge passes the full check gate before the push"
        implied: true
      - capability: "change-merge"
        requirement: "Only a resolution of review-gated paths or Must-covered code stops for a person"
        implied: true
  - id: 2
    name: "A failing check gate on the resolved merge stops with the target unchanged and the lease released"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A resolved merge passes the full check gate before the push"
        implied: true
      - capability: "change-merge"
        requirement: "No merge lease is held while waiting on a person"
        implied: true
  - id: 3
    name: "The resolved merge commit is graded by merge-result runs before the push"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A resolved merge has its Must scenarios graded before the push"
        implied: true
  - id: 4
    name: "A resolution of a review-gated path stops, keeps the patch and releases the lease"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Only a resolution of review-gated paths or Must-covered code stops for a person"
        implied: true
      - capability: "change-merge"
        requirement: "A stopped resolution is kept and reapplied on a yes"
        implied: true
      - capability: "change-merge"
        requirement: "No merge lease is held while waiting on a person"
        implied: true
  - id: 5
    name: "A yes reapplies the kept resolution"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "A stopped resolution is kept and reapplied on a yes"
        implied: true
  - id: 6
    name: "Without feature paths, a resolution of code outside the ignore paths stops"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Only a resolution of review-gated paths or Must-covered code stops for a person"
        implied: true
  - id: 7
    name: "Local mode resolves a conflict in the merge commit"
    priority: must
    covers:
      - capability: "change-merge"
        requirement: "Local mode resolves conflicts the same way"
        implied: true
  - id: 8
    name: "A kept resolution whose path the target changed again is not reapplied"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "A stopped resolution is kept and reapplied on a yes"
        implied: true
  - id: 9
    name: "With merge-result regrading off, the archived Must scenarios are driven locally"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "A resolved merge has its Must scenarios graded before the push"
        implied: true
  - id: 10
    name: "Local mode stops on a review-gated path"
    priority: should
    covers:
      - capability: "change-merge"
        requirement: "Local mode resolves conflicts the same way"
        implied: true
---

# QA: resolve-merge-conflicts-in-merge-commit

Run these against an isolated GoodFlows Web server and a scratch checkout with a bare `origin`, as the verify-goodflows-cli skill launches them, with this checkout's `goodflows` binary and the gf-change-merge skill from this checkout's `skills/`. The scratch checkout gets a minimal `run-ci-scratch` skill that runs `goodflows run ci` and a minimal `verify-scratch` skill whose run mode drives the scratch scenarios. Unless a step says otherwise, the scratch checkout's verify skill has a feature file with `paths: ["src/**"]` and the policy has no `[[paths]]`. Each scenario starts from a change request that is `mergeable` at its head, linked to an archived change, whose branch and `main` changed the same lines of the named file after the branch point. Ask an agent to merge the change request with gf-change-merge, and answer nothing unless a step says so.

## Scenarios

### 1. A conflict in an unmapped, ungated path merges without asking (Must)

1. Give the scratch checkout a feature file with `paths: ["src/**"]`, keep the policy's `[[paths]]` empty, make the conflict in `notes/plan.txt`, and ask the agent to merge the change request.
   - Expect: the agent asks nothing, and `git ls-remote origin main` shows a new merge commit whose first parent is the lease base and whose second parent is the change request's head.
   - Expect: `notes/plan.txt` at that commit holds both sides' lines and no `<<<<<<<`, `=======` or `>>>>>>>` line, and `git show --remerge-diff --format= --name-only <merged>` lists only `notes/plan.txt`.
   - Expect: the merge commit's message and the agent's report both name `notes/plan.txt` as resolved, and the report lists the check gate's results.
   - Expect: the branch on `origin` still points at the head it pointed at before the merge, and `goodflows cr status --json -n <number>` shows the change request merged with `merge.merged_commit` equal to the new commit.

### 2. A failing check gate on the resolved merge stops with the target unchanged and the lease released (Must)

1. Add a `goodflows.toml` job that fails when `notes/plan.txt` holds both sides' lines, make the conflict in `notes/plan.txt`, and ask the agent to merge.
   - Expect: the agent stops and reports the failing check with its log path, and `git ls-remote origin main` shows the same commit as before.
   - Expect: `goodflows cr lease release <lease id>` reports `lease_not_active`, or a `goodflows cr lease acquire` for another mergeable change request on `main` succeeds at once, and no heartbeat process for the lease is left running.

### 3. The resolved merge commit is graded by merge-result runs before the push (Must)

1. With the policy's `merge.regrade_merge_result` left at `true` and a graded intent set, make the conflict in `notes/plan.txt` and ask the agent to merge.
   - Expect: before `goodflows cr merged` records the merge, the change request has a verify run whose `merge_result.commit` is the merged commit and whose `merge_result.base` is the lease base, and its Must scenarios passed.
   - Expect: `git ls-remote origin main` shows that same merged commit.

### 4. A resolution of a review-gated path stops, keeps the patch and releases the lease (Must)

1. Add `[[paths]] glob = "scripts/**" outcome = "needs_review"` to the project's policy, approve the change request's review item for `scripts/build.sh` with `goodflows cr answer` so the verdict is `mergeable` again, make the conflict in `scripts/build.sh`, and ask the agent to merge.
   - Expect: the agent stops and asks for a yes, showing the resolution's diff of `scripts/build.sh`, and `git ls-remote origin main` and the branch on `origin` show the same commits as before.
   - Expect: `.goodflows/merge/<number>/` holds the resolution with the head SHA, the base SHA and `scripts/build.sh` as the resolved path.
   - Expect: `goodflows cr lease release <lease id>` reports `lease_not_active`, and no heartbeat process for the lease is left running.

### 5. A yes reapplies the kept resolution (Must)

1. After scenario 4, with `main` unchanged, answer yes and ask the agent to merge again.
   - Expect: the agent acquires a new lease, pushes a merge commit to `main`, and `scripts/build.sh` at that commit is byte for byte the content the diff in scenario 4 showed.
   - Expect: the merge commit's message names `scripts/build.sh` as resolved, and `goodflows cr status --json -n <number>` shows the change request merged with that commit.

### 6. Without feature paths, a resolution of code outside the ignore paths stops (Must)

1. Remove every feature file's `paths`, keep the policy's `[[paths]]` empty, make the conflict in `src/app.txt`, and ask the agent to merge.
   - Expect: the agent stops and asks for a yes for `src/app.txt`, `git ls-remote origin main` shows the same commit as before, and `goodflows cr lease release <lease id>` reports `lease_not_active`.
2. Make the conflict instead in a path the policy's `evidence.ignore_paths` lists, such as `docs/notes.md` with `ignore_paths = ["docs/**"]`, and ask the agent to merge.
   - Expect: the agent asks nothing and `main` gets the merge commit with `docs/notes.md` resolved.

### 7. Local mode resolves a conflict in the merge commit (Must)

1. Unset `GOODFLOWS_URL` and `GOODFLOWS_API_KEY`, commit a `goodflows/review-policy.toml` with no `[[paths]]` on `main`, give the scratch checkout a feature file with `paths: ["src/**"]`, make the conflict in `notes/plan.txt`, and ask the agent to merge the change with `gf-change-merge --local`.
   - Expect: the agent asks nothing, runs no `goodflows cr`, `policy` or `features sync` command, and `git ls-remote origin main` shows a merge commit of the lease base and the head with `notes/plan.txt` holding both sides' lines and no conflict marker.
   - Expect: the report names `notes/plan.txt` as resolved, lists the check gate's and the Must scenarios' results, and says the server has no record of the merge.

### 8. A kept resolution whose path the target changed again is not reapplied (Should)

1. After scenario 4, push another commit to `main` that changes `scripts/build.sh` again, answer yes, and ask the agent to merge.
   - Expect: the agent does not push the kept resolution; it stops again with a new resolution's diff, `main` is unchanged by the agent, and the lease is released.

### 9. With merge-result regrading off, the archived Must scenarios are driven locally (Should)

1. Set the policy's `merge.regrade_merge_result` to `false`, make the conflict in `notes/plan.txt`, and ask the agent to merge.
   - Expect: before the push the agent drives the archived `qa-scenarios.md`'s Must scenarios on the merged commit through `verify-scratch` and lists their results in its report, uploads no run, and then pushes the merge commit.

### 10. Local mode stops on a review-gated path (Should)

1. In local mode, with `[[paths]] glob = "scripts/**" outcome = "needs_review"` in `goodflows/review-policy.toml` on `main`, make the conflict in `scripts/build.sh` and ask the agent to merge with `--local`.
   - Expect: the agent stops with the resolution's diff, keeps it under `.goodflows/merge/<change id>/`, and `git ls-remote origin main` shows the same commit as before.
