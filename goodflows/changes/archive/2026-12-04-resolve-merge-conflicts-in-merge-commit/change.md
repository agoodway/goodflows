---
format: goodflows-change/1
id: resolve-merge-conflicts-in-merge-commit
status: archived
size: small
door: two_way
capabilities: [change-merge]
depends_on: []
goals:
  - {id: G1, text: "A conflict between a mergeable change request and its target no longer creates a new head, so CI, the verify run, the claims and the review answers are not redone"}
  - {id: G2, text: "A person is asked about a conflict resolution only when it touches a review-gated path or code a Must scenario covers"}
non_goals:
  - {id: N1, text: "Any CLI flag, server API field or verdict rule, such as a merge_conflict_resolved review item or a server CI gate on merge results; a coordinator proposes those separately"}
  - {id: N2, text: "Re-grading only the scenarios whose features the target's new commits touch"}
  - {id: N3, text: "Ordering the merge queue or refreshing other open change requests after a merge"}
anti_goals:
  - {id: A1, text: "A conflict resolution pushed to the target before the full check gate and the change's Must scenarios passed on the merged commit"}
  - {id: A2, text: "A resolution that touches a review-gated path or Must-covered code landing without a person's yes"}
  - {id: A3, text: "A merge lease held across a wait on a person"}
  - {id: A4, text: "The change request's branch changing because of a conflict with its target that the skill resolved and verified"}
decisions:
  - id: D1
    question: Where does gf-change-merge resolve a conflict with the target?
    answer: "In the temporary merge commit in <tmp>, never on the branch; the resolved merge commit is the merged commit"
    by: agent
    why: "From the coordinator's brief for tbrewer (bottleneck report b2): each conflict resolved on the branch made a new head that redid CI, the verify run, the claims and every review answer"
    rejected: [merge the target into the branch and ship a new head, as today]
  - id: D2
    question: What verifies a resolved merge before the push?
    answer: "The repository's full check gate on the merged commit through its run-ci-<app> skill, then the Must scenarios: the merge-result runs of the graded sets, or, when the verdict asks for none, the change's archived Must scenarios driven locally as local mode does. A failure or a scenario that cannot be driven is a stop"
    by: agent
    why: "From the coordinator's brief: the server does not gate CI on merge results, so the skill runs the gate itself. The local fallback also covers a policy with merge.regrade_merge_result = false, where the server asks for no merge-result run even when the base moved"
    rejected: [rely on the server's merge-result runs alone, run only the gate]
  - id: D3
    question: When does a resolution stop for a person?
    answer: "Only when a resolved path matches a [[paths]] glob of the current review policy whose outcome is needs_review or blocked, or is code a Must scenario covers (D4). Globs match as review-policy/1 defines them: the whole repository-relative path, ** as a whole segment for any number of segments, * within one segment, ? one character other than /. Every other resolution proceeds without asking"
    by: agent
    why: "From the coordinator's brief: the person said yes to every one of the 9 conflict asks, once within 10 s. Counting blocked with needs_review is the agent's call: a glob the policy blocks outright is at least as sensitive as one it sends to review. Matching with the policy's own glob rules keeps the skill's gate the same as the server's"
    rejected: [ask on every conflict, never ask, shell or gitignore glob rules]
  - id: D4
    question: How does the skill tell that a resolved path is code a Must scenario covers?
    answer: "Through the feature files of the repository's verify skill, in the resolved worktree before the merge commit is made: goodflows features validate --json finds and checks them without a server, and a resolved path is covered when it matches a paths glob in the front matter of any feature file it accepts. When validate fails for any reason, every resolved path outside the ignored paths counts as covered, and the report names the validate error. The ignored paths are the effective evidence.ignore_paths plus the server's built-in ignore paths, both from goodflows policy get --json"
    by: agent
    why: "The CLI exposes no mapping from one scenario to code: scenarios cover requirements, and verify runs report features per run, not per scenario. Feature files are the only path mapping the CLI checks. When the skill cannot tell, it assumes coverage; the stop still makes no new head. In a repository whose feature files have no paths globs, such as this one today, every conflict in code stops"
    rejected: [the features a head's verify runs drove, which only a local run.md lists, treat a path as uncovered when nothing maps it]
  - id: D5
    question: What does the skill do before it stops on a resolution, and what does a yes do?
    answer: "It releases the lease (cleanup), keeps the resolution as a patch with the head, the base and the resolved paths under .goodflows/merge/<number>/ (.goodflows/merge/<change id>/ in local mode), and reports the resolution diff. The yes is the person's reply to that stop in the same conversation, or a later merge request that explicitly approves the kept resolution. A run after the yes reapplies the patch only when the head is the same, the merge conflicts in the same paths, and the target's version of each of them is unchanged; otherwise it resolves again, and asks again when the new resolution still needs a person. A run that finds a kept patch without a yes shows its diff and asks again, holding no lease"
    by: agent
    why: "From the coordinator's brief, which names the directory: a yes reapplies the kept resolution. Tying the yes to the conversation or an explicit approval, and reapplying only to the same conflict, keeps it tied to the exact resolution the person saw, since no server record of it exists (N1)"
    rejected: [keep the lease while waiting, resolve again after the yes without the patch, treat any later merge request as the yes]
  - id: D6
    question: May a run hold the merge lease while it waits on a person?
    answer: "No. Every stop before the push that waits on a person, including a resolution stop and a merge-result scenario only a person can drive, runs cleanup, which releases the lease, before it stops; the next run acquires again. A merge-result drive never waits inside the run for a person: it stops, keeps the merged commit, and asks the person to drive the rest of the set on that commit and upload the run. A later run reuses the kept merged commit when the lease base and the head are unchanged, so that run counts"
    by: agent
    why: "From the coordinator's brief (bottleneck report c4): CLI change request #4's lease expired while its thread waited idle on a person. The server matches merge-result runs by lease base and set digest, not by lease, so a run uploaded while no lease is held counts for the next lease on the same base; reusing the kept commit keeps that run about the commit that lands"
    rejected: [keep heartbeating through the wait, rebuild the merge commit on the next run]
  - id: D7
    question: Which conflicts may the skill resolve, and which files may a resolution change?
    answer: "Only content conflicts in text files where it can keep what each side meant, and only the paths git reports as conflicted. A conflict it cannot resolve that way (the two sides contradict, or a modify/delete, rename, binary, file mode or submodule conflict), and a check gate or Must scenario failure on the resolved merge, is a stop, not a fix in the merge commit; the stop names today's remedy: a person decides to merge the target into the branch, and gf-change-build verifies the new head"
    by: agent
    why: "A resolution that drops one side's intent, or edits files git did not report, lands a choice no one reviewed and no feature or glob check looked at. Those cases show the two sides do not combine cleanly, which the existing branch flow handles"
    rejected: [pick a side when the two contradict, let the resolution fix any file the gate needs]
  - id: D8
    question: How does local mode handle a conflict?
    answer: "The same way, with no lease: the policy's [[paths]] and evidence.ignore_paths come from goodflows/review-policy.toml at the base commit, read as version 0 when the file is missing and with version 0's default for each key it leaves out, and the built-in ignore paths are goodflows/specs/**/*.md and goodflows/changes/**/*.md. A policy file that is present but not valid review-policy/1 is a stop. The feature mapping comes from goodflows features validate, which contacts no server"
    by: agent
    why: "From the coordinator's brief: local mode gets the same conflict behavior. Local mode runs no command that talks to the server, so it reads the committed policy instead of goodflows policy get, filled in the way the server fills in its effective policy. Reading an invalid file as version 0 would drop its [[paths]] and let a gated path land without a yes"
    rejected: [keep aborting on a conflict in local mode, read an invalid policy file as version 0]
  - id: D9
    question: Which merge-result runs may clear a resolved merge?
    answer: "Only runs that graded the merged commit being pushed. After a resolution, the skill drives each graded set on that commit itself even when the verdict is already mergeable, unless the commit is a kept one (D6) whose runs graded it"
    by: agent
    why: "Found while checking the change: the server counts any merge-result run on the lease base, on any commit, and two resolutions of the same conflict can differ, so a run of an earlier resolution would clear an ungraded one"
    rejected: [trust a mergeable verdict after a resolution]
  - id: D10
    question: What grades a resolved merge when the policy turns merge-result regrading off?
    answer: "The archived Must scenarios driven locally without an upload, as when the verdict grades no set; the skill reads merge.regrade_merge_result from goodflows policy get --json"
    by: agent
    why: "Found while building: with regrading off the verdict still grades sets at the head but never asks for or counts a merge-result run, so an uploaded run would grade nothing the server reads; D2 already chose the local drive for this case and the requirement text only named the verdict"
    rejected: [upload merge-result runs the server ignores]
  - id: D11
    question: What does the person drive when a merge-result scenario needs them?
    answer: "The skill drives every other scenario of the set and keeps that run; the person adds the scenarios only they can drive to the same run on the kept commit, and the next run checks and uploads it, so the newest run of the set grades the commit that lands. Without a merge-result check on the server (regrading off or no graded set), such a scenario is a stop that keeps nothing"
    by: agent
    why: "Found while building: the server grades a set by its newest merge-result run alone and counts every scenario missing from it as not_run, so a run of only the person's scenarios would turn the verdict to merge_result_failed; and with no merge-result check, an uploaded run would grade nothing the server reads"
    rejected: [the person drives only their scenarios in a separate run, the person drives the whole set alone]
left_to_builder:
  - "How the resolution is produced and checked (a subagent, which tools), as long as no conflict marker remains and it changes only conflicted paths"
  - "The patch format and how it is reapplied, as long as a reapplied resolution is byte for byte the one the person saw"
  - "Where and how the kept merged commit is kept, as long as it survives cleanup and garbage collection and the person can check it out to drive scenarios"
  - "When a kept resolution or merged commit is deleted, as long as a successful merge or a superseding resolution does not leave a stale one that makes later runs ask again"
  - "The exact wording of the merge commit message and the report, as long as both list every resolved path"
  - "The wording of what the skill reports at a stop, with the bar that each names the input or state at fault and who acts next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails a check a verify run drives"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

gf-change-merge aborts on any conflict in its temporary merge worktree and tells a person to merge the target into the branch. That happened 9 times in two weeks across goodflows_web change requests #8, #11, #13, #2 and #25, and the answer was always yes. Separately, a merge lease expired while its thread waited on a person.

## Context

Step 4 of gf-change-merge's `SKILL.md` makes the merged commit in a detached worktree at `<tmp>`: a fast-forward, or `git merge --no-ff` of the head onto the lease base. A conflict runs `git merge --abort`, cleanup, and a stop that sends the person to merge the target into the branch with `goodflows cr push`. Local mode's step 3 merges the same way and its step 4 already runs the full check gate through `run-ci-<app>` and drives the archived Must scenarios through `verify-<app>`.

The server asks for merge-result runs of the graded scenario sets (`merge_result_ungraded`) whenever a lease is held and its base differs from the head's merge base, which is always true after a conflict, unless the policy sets `merge.regrade_merge_result = false`. It matches those runs by the lease base and the set digest, on any commit. `goodflows policy get --json` returns the effective `[[paths]]` globs with their outcomes, `evidence.ignore_paths` and the built-in ignore paths. `goodflows features validate --json` exits 1 when no feature file has `paths` globs, as in this repository today. Local mode today runs no `features` command at all.

Every stop before the push already runs cleanup, which releases the lease, but a merge-result drive that waits inside its subagent for a person holds the lease for the whole wait.

## Approaches

1. Keep aborting, and have gf-change-build merge the target into the branch automatically. Still makes a new head, so it keeps every cost this change removes.
2. Resolve in the temporary merge commit and verify it before the push (picked): no new head, but the skill, not the server, gates the merge result.
3. Add a server review item and a merge-result CI gate first. Safer to audit, but a one-way server change (N1).
