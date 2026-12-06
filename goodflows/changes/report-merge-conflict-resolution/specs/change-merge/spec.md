## ADDED Requirements

### Requirement: A resolution is reported before the merge result is graded
Refs: D6, G1, G2, A1
Whenever the merged commit holds a conflict resolution, including a kept merged commit a later run reuses, gf-change-merge SHALL report it with `goodflows cr lease resolution <lease id> --commit <merged sha>` after the acquire and before any merge-result run. When the server lacks the route it SHALL release the lease and ask the person whether to merge that resolution without a server record; `lease_not_active` SHALL be a restart; `stale_head` SHALL release the lease and stop.

### Requirement: The resolution reasons are handled before the push
Refs: D7, G1
gf-change-merge SHALL never push while the verdict lists `merge_conflict_resolved`, `merge_result_workflow_missing` or `merge_result_workflow_failed`. On `merge_conflict_resolved` it SHALL release the lease, keep the resolution, and route the person to gf-change-land; a later run SHALL reapply the kept resolution so its `patch_id`, and with it the person's answers, are the same. On `merge_result_workflow_missing` it SHALL run each named workflow on the merged commit through the repository's `run-ci-<app>` skill with reporting on, then read the verdict again. `merge_result_workflow_failed` SHALL be a conflict stop with the existing remedy.

## MODIFIED Requirements

### Requirement: Only a resolution of review-gated paths or Must-covered code stops for a person
Refs: D8
gf-change-merge SHALL stop for a person's yes before committing a resolution when a resolved path matches a `[[paths]]` glob of the current review policy whose outcome is `needs_review` or `blocked`, or matches a `paths` glob in the front matter of a feature file that `goodflows features validate --json` accepts in the resolved worktree, matching globs as review-policy/1 defines them. When that validate exits non-zero for any reason, every resolved path outside the effective `evidence.ignore_paths` and the built-in ignore paths SHALL count as matching, and the report SHALL name the validate error. While the server has the resolution route, a path that matches only through a policy glob or an accepted feature file SHALL NOT stop the run: the resolution is committed, kept and reported, and the server's `merge_conflict_resolved` item is the ask. In every other case it SHALL proceed without asking.

### Requirement: A stopped resolution is kept and reapplied on a yes
Refs: D7, D8
Before a resolution stop, and before releasing the lease on `merge_conflict_resolved`, gf-change-merge SHALL keep the resolution under `.goodflows/merge/<number>/` (`.goodflows/merge/<change id>/` in local mode) with the head, the base and the resolved paths, and SHALL report the resolution's diff. The yes is the person's reply to that stop in the same conversation, a later merge request that explicitly approves the kept resolution, or, for a resolution the server raised as `merge_conflict_resolved`, the answer to that item. After a yes, it SHALL reapply exactly that resolution when the head is the same, the merge conflicts in the same paths and the target's version of each is unchanged; otherwise it SHALL resolve again and stop again when the new resolution still needs a person. A run that finds a kept resolution without a yes SHALL show its diff and ask again without holding a lease.
