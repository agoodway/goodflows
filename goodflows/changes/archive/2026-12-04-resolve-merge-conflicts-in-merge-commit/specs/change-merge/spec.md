## ADDED Requirements

### Requirement: A merge conflict is resolved in the temporary merge commit
Refs: D1, D7, G1, A4
When `git merge --no-ff` of the head onto the lease base conflicts, gf-change-merge SHALL resolve every conflicted path in its temporary worktree and commit the result as the merge commit, which is the merged commit it pushes. The resolution SHALL change only the paths git reports as conflicted, SHALL keep what each side meant, and SHALL leave no conflict marker; a conflict it cannot resolve that way SHALL stop the merge with the target unchanged. gf-change-merge SHALL NOT commit to, push or rewrite the change request's branch, SHALL NOT force-push, squash or rebase, SHALL push only after reading a `mergeable` verdict right before the push, and SHALL list every resolved path in the merge commit's message and in its report.

### Requirement: A resolved merge passes the full check gate before the push
Refs: D2, D7, A1
After a conflict resolution, gf-change-merge SHALL run the repository's full check gate on the merged commit through its `run-ci-<app>` skill before the push. A failed check, or a missing `run-ci-<app>` skill, SHALL stop the merge with the target unchanged.

### Requirement: A resolved merge has its Must scenarios graded before the push
Refs: D2, D7, D9, D10, A1
After a conflict resolution, gf-change-merge SHALL grade the change's Must scenarios on the merged commit it pushes, before the push: by driving each graded set on that commit and uploading the merge-result run, even when the verdict is already `mergeable`, unless the commit is a kept merged commit whose runs graded it; and, when the policy's `merge.regrade_merge_result` is false or the verdict grades no set, by driving the Must scenarios of the change's archived `qa-scenarios.md` through its `verify-<app>` skill without uploading the run. A failed or undriven Must scenario SHALL stop the merge with the target unchanged.

### Requirement: Only a resolution of review-gated paths or Must-covered code stops for a person
Refs: D3, D4, G2, A2
gf-change-merge SHALL stop for a person's yes before committing a resolution when a resolved path matches a `[[paths]]` glob of the current review policy whose outcome is `needs_review` or `blocked`, or matches a `paths` glob in the front matter of a feature file that `goodflows features validate --json` accepts in the resolved worktree, matching globs as review-policy/1 defines them. When that validate exits non-zero for any reason, every resolved path outside the effective `evidence.ignore_paths` and the built-in ignore paths SHALL count as matching, and the report SHALL name the validate error. In every other case it SHALL proceed without asking.

### Requirement: A stopped resolution is kept and reapplied on a yes
Refs: D5
Before a resolution stop, gf-change-merge SHALL keep the resolution under `.goodflows/merge/<number>/` (`.goodflows/merge/<change id>/` in local mode) with the head, the base and the resolved paths, and SHALL report the resolution's diff. The yes is the person's reply to that stop in the same conversation, or a later merge request that explicitly approves the kept resolution. After a yes, it SHALL reapply exactly that resolution when the head is the same, the merge conflicts in the same paths and the target's version of each is unchanged; otherwise it SHALL resolve again and stop again when the new resolution still needs a person. A run that finds a kept resolution without a yes SHALL show its diff and ask again without holding a lease.

### Requirement: No merge lease is held while waiting on a person
Refs: D6, D11, A3
Every stop of gf-change-merge before the push that waits on a person, including a resolution stop and a merge-result scenario only a person can drive, SHALL release the merge lease and stop the heartbeat loop before it stops, and a later run SHALL acquire the lease again. A merge-result drive SHALL NOT wait inside the run for a person: it SHALL drive every other scenario of the set, keep that run without uploading it, stop, keep the merged commit, and ask the person to add the scenarios only they can drive to that run on that commit; the next run SHALL check that run and upload it, so the newest run of the set holds every scenario and grades that commit. When the verdict reads no merge-result run (regrading off or no graded set), a scenario only a person can drive SHALL stop the merge without keeping a commit. A later run SHALL reuse the kept merged commit when the lease base and the head are unchanged. After the push, gf-change-merge SHALL still never release the lease.

### Requirement: Local mode resolves conflicts the same way
Refs: D8
In local mode, gf-change-merge SHALL handle a merge conflict as the requirements above describe, without a lease, reading the `[[paths]]` globs and `evidence.ignore_paths` from `goodflows/review-policy.toml` at the base commit, as policy version 0 when the file is missing and with version 0's default for each key it leaves out, stopping when the file is present but not valid review-policy/1, and running no command that contacts the GoodFlows server.
