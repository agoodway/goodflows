## ADDED Requirements

### Requirement: The merge preconditions are checked as written
Refs: D2, D3, D6, D7, G2, A1, A2
gf-change-merge SHALL check that `.goodflows/` and `.verify/` are each ignored by Git and stop, naming the path, before taking a lease or creating any file, when either is not. In local mode, when the person names no target, it SHALL use the remote's default branch by its name without the remote prefix, reading it from `refs/remotes/origin/HEAD` or, when that ref is unset or names a branch the remote does not have, from the remote's `HEAD`, and SHALL stop and ask for the target when neither names a branch that exists on the remote. A target the person names SHALL also be a branch that exists on the remote, checked against the remote itself, or the merge stops and asks.

### Requirement: Local mode runs only goodflows commands that need no server
Refs: D4, D5, G2
In local mode, gf-change-merge and every skill it runs SHALL run no goodflows command that needs the project's configured GoodFlows server (its `[reporting]` URL) to succeed, and MAY run commands that contact none, such as `goodflows features validate`, `goodflows cr validate` and `goodflows schema show`. A verify skill's own isolated server, such as the one verify-goodflows-cli launches on loopback, is not the configured server. The check gate's `goodflows run` keeps whatever reporting and remote cache the repository configures.

## MODIFIED Requirements

### Requirement: A resolved merge has its Must scenarios graded before the push
Refs: D1, G1
After a conflict resolution, gf-change-merge SHALL grade the change's Must scenarios on the merged commit it pushes, before the push: by driving each graded set on that commit and uploading the merge-result run, even when the verdict is already `mergeable`, unless the commit is a kept merged commit whose runs graded it; and, when the policy's `merge.regrade_merge_result` is false or the verdict grades no set, by driving the Must scenarios of the change's archived `qa-scenarios.md` through its `verify-<app>` skill without uploading the run. For such a resolved merge, a merge-result run on the same lease base whose `merge_result.commit` is another commit SHALL NOT count as grading the commit it pushes. A failed or undriven Must scenario SHALL stop the merge with the target unchanged.

### Requirement: Local mode resolves conflicts the same way
Refs: D5, D8
In local mode, gf-change-merge SHALL handle a merge conflict as the requirements above describe, without a lease, reading the `[[paths]]` globs and `evidence.ignore_paths` from `goodflows/review-policy.toml` at the base commit, as policy version 0 when the file is missing and with version 0's default for each key it leaves out, stopping when the file is present but not valid review-policy/1, and running no command that needs the project's configured GoodFlows server to succeed.
