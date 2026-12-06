## ADDED Requirements

### Requirement: A committed resolution is reported before the merge result is graded
Refs: D6, D8, G1, G2, A1
After gf-change-merge commits a conflict resolution and before any merge-result run, it SHALL report it with `goodflows cr lease resolution <lease id> --commit <merged sha>`. An `unsupported` refusal SHALL release the lease and ask the person whether to merge that resolution without a server record; `lease_not_active` SHALL be a restart; `stale_head` SHALL release the lease and stop. While the server supports the route, a resolution of review-gated or feature-covered paths SHALL be committed and reported rather than stopped on in the conversation, except a path the skill counts as covered only because `goodflows features validate` failed.

### Requirement: The resolution reasons are handled before the push
Refs: D7, G1
gf-change-merge SHALL never push while the verdict lists `merge_conflict_resolved`, `merge_result_workflow_missing` or `merge_result_workflow_failed`. On `merge_conflict_resolved` it SHALL release the lease, keep the resolution, and route the person to gf-change-land; a later run SHALL reapply the kept resolution so its `patch_id`, and with it the person's answers, are the same. On `merge_result_workflow_missing` it SHALL run each named workflow on the merged commit through the repository's `run-ci-<app>` skill with reporting on, then read the verdict again. `merge_result_workflow_failed` SHALL be a conflict stop with the existing remedy.
