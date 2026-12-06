---
name: gf-change-merge
description: "Merge a goodflows change's change request into its target branch when a person asks: confirm the verdict is mergeable and the change is archived, take the target branch's merge lease, merge with a fast-forward or a merge commit, grade the merge result when the server asks for it, push, and report the merge to the server. Use only when the user asks to merge a change or its change request, such as \"merge validate-job-names\" or \"merge CR 12\". With --local, it merges without the GoodFlows server: it checks the archived change and its dependencies, runs the check gate and the intent set on the merge result, and pushes. Not for building or shipping a change (gf-change-build), not for answering a change request's open review items (gf-change-land), and never on its own initiative."
---

# Merge a goodflows change

This skill merges the change request of a goodflows change once its verdict is `mergeable`. It runs only when a person asks for this merge; their request is the approval. A merge the person named in a message that gf-change-land took as the merge yes, such as "approve 1-3 and merge" or "merge #<number>", is such a request, at the head the person answered: when the head step 1 finds is another, stop and say gf-change-land must ask the person again. It never runs because a verdict turned `mergeable`, and gf-change-build never starts it. A verdict turning `mergeable` is not approval by itself; the approval is the person's message.

The server grades and coordinates, but never merges: this skill merges on the Git host and reports the merged commit. `goodflows agents` lists the server conflicts each command can hit and the next step for each, and every command has `--help` and `--json`.

## Local mode

Read `--local` from the request's prose. When the request includes `--local`, or plainly asks to merge without the server, the run is in local mode. It runs no goodflows command that needs the project's configured GoodFlows server (its `[reporting]` URL) to succeed, and neither does any skill it runs. Commands that contact no server are fine, such as `goodflows features validate`, `goodflows cr validate` and `goodflows schema show`. A verify skill's own isolated server, such as one it launches on loopback, is not the configured server. The check gate's `goodflows run` keeps whatever reporting and remote cache the repository configures; with no URL or key set it uploads nothing. It has no verdict, lease or merge-result grading, so the steps below replace them, and every rule about them does not apply. The rules on fast-forward or merge commit, never force-pushing, keeping files outside the worktree, keeping your context small, and treating a failed command as evidence still apply, and so does conflict resolution (step 4's "Resolve a conflict"), with `<id>` in place of `<number>` in every `.goodflows/merge/` path. The person's request to merge is the only approval: nothing checks that the intent set or a review item was approved, so the report says so.

The user names a change id, or the current branch builds one. Work from the branch checkout at `<repo>`; `<head sha>` is its HEAD's full SHA. `<target>` is the branch the user names, else the remote's default branch by its name without the `origin/` prefix: `git symbolic-ref --short refs/remotes/origin/HEAD` with the leading `origin/` removed, or, when that ref is unset or names a branch the remote does not have, the `refs/heads/<name>` that `git ls-remote --symref origin HEAD` points at. Check it against the remote itself, not the local tracking refs, which keep deleted branches: `git ls-remote --exit-code origin refs/heads/<target>` must succeed (it matches the exact ref; `--heads origin <name>` also matches `refs/heads/team/<name>`). When no source names a branch that exists on the remote, or the named one does not exist there, stop before anything else: name each candidate tried (the named target, `origin/HEAD`, the remote's `HEAD`) with the command that rejected it and its exit code, and ask the person to reply with the branch to merge into.

1. **Check the branch.** `goodflows` is installed, and `git check-ignore -q .goodflows/` and `git check-ignore -q .verify/` each succeed (`-q` takes one path per command); when either fails, stop before anything else, name the path that is not ignored, and say that a person adds it to `.gitignore` and then asks to merge again. The working tree is clean. Fetch, and the branch is not behind its upstream.
2. **Check the change, in place of the verdict.** At `<head sha>`, `goodflows/changes/<id>/` does not exist and exactly one `goodflows/changes/archive/<date>-<id>/` does; an unarchived change stops the merge: say to run `gf-change-build --local`. That directory's `verification.md` has `open: []`; `goodflows change archive` refused otherwise, so anything else means it was edited by hand, which stops the merge. Each id in its `change.md`'s `depends_on` is archived on `origin/<target>` (`git ls-tree -d --name-only origin/<target> goodflows/changes/archive/`); one that is not stops the merge as `dependency_not_merged`, which a person clears by merging that change first.
3. **Merge locally.** As step 4 below, with `origin/<target>`'s full SHA as `<base>` and `Merge <id>: <title>` as the merge commit's message, where `<title>` is the text of the first goal in the archived `change.md`. A conflict is resolved as step 4 says, with the policy read from `goodflows/review-policy.toml` at `<base>` (see "Read the policy" there). A resolution stop needs no lease release: remove `<tmp>` and stop.
4. **Grade the merge result yourself.** In `<tmp>`, in one fresh subagent, run the repository's full check gate through its `run-ci-<app>` skill, then drive the Must scenarios of the archived `qa-scenarios.md` through its `verify-<app>` skill's run mode. Use the merge-result prompt below with these differences: skip its steps 3 and 6, use the archived `qa-scenarios.md` as the run's `scenarios.md`, add the gate's results to `RESULTS` as `<check> | passed|failed | <log path>` (the check's log file, or `<repo>/.goodflows/merge/<id>/gate.md`, where the subagent writes the gate's commands and results, when the check writes none), and upload nothing. A missing `run-ci` or `verify` skill, a failed check, or a failed or unrun Must scenario is a cleanup (remove `<tmp>`) and a stop, reported with its evidence. Never skip, weaken or reconfigure a check or scenario to get a pass.
5. **Push.** Run `git fetch origin <target>`; when `origin/<target>` moved since step 3, remove `<tmp>` and go back to step 3. After three restarts, stop and report each cause. Then `git push origin <merged sha>:refs/heads/<target>` without force. A non-fast-forward rejection is a restart; a branch protection rejection is a stop, as in step 6 below. After the push, remove `<tmp>` and delete `resolution.json`, `resolution.patch` and `resolution/` under `.goodflows/merge/<id>/`. Do not delete the branch unless the user asked for that.
6. **Report** as in step 7 below, with the gate and scenario results in place of the verdict, and say that the server has no record of this merge.

## Rules

- **Push only a mergeable verdict.** `goodflows cr merged` records a merge whatever the verdict, and marks one made without a `mergeable` verdict. Never get there: read the verdict right before pushing, and when it is not `mergeable`, stop and report its reasons.
- **Never clear a verdict the wrong way.** Do not lower or edit the policy, approve a scenario set, answer a review item, weaken a scenario, mark one not run, or force-push. A person does those, and the report asks them.
- **Fast-forward, else a merge commit.** When the target commit is an ancestor of the head, the target moves to the head itself, the commit the server graded. Otherwise create one merge commit with `git merge --no-ff`. Do not squash or rebase: both replace the graded commits with new ones.
- **Name everything explicitly.** Run every command from the main checkout's root (`<repo>`) unless a step says `<tmp>`. Pass `-n <number>` to every `goodflows cr` command, and use full SHAs, never `HEAD`: in the temporary worktree `HEAD` is whatever is checked out there, and a detached worktree has no branch for `cr` to find its change request by.
- **Keep the lease alive with a heartbeat loop.** A lease ends at its `expires_at`; a heartbeat sets it to now plus the lease's TTL. Right after acquiring, start the loop in step 3, and stop it at every way out. When the loop has died or has written `heartbeat-failed`, treat the lease as lost: the server dropped its merge-result check with it, so never push on it; restart. Any failed heartbeat is a lost lease, whatever its error, including an HTTP 409. When the failure names `needs_review` (the loop writes the error to `heartbeat-failed`), the server released the lease because the verdict needs a person: do not restart, which would only loop. Run cleanup and stop, report the verdict's reasons and review items, and route the person to the gf-change-land skill; once they clear them, the next merge request acquires again.
- **Cleanup.** Cleanup means, in order: stop the heartbeat loop (`kill "$(cat .goodflows/merge/<number>/heartbeat.pid)"`, ignoring an error when it already exited), `goodflows cr lease release <lease id>` (ignoring `lease_not_active`), and `git worktree remove --force <tmp>` when `<tmp>` exists.
- **Never hold the lease across a wait on a person.** A stop that waits on a person, such as a resolution that needs a yes or a merge-result scenario only a person can drive, runs cleanup first, which releases the lease; the next run acquires again. Never wait for a person while the heartbeat loop runs, and tell every subagent you start under a lease to return instead of waiting.
- **Before the push, every way out runs cleanup.** That covers a stop and a restart. A restart is cleanup, then step 3 again. Count restarts across the whole run, for any cause; after three, stop and report each cause with its evidence.
- **After the push, never release.** Once the target holds the merged commit, the only way out is `goodflows cr merged`, which records the merge and frees the slot. Releasing instead would record the merge as made without a lease.
- **Keep files outside the worktree.** Reports and run folders go under `<repo>` (`.goodflows/merge/<number>/` and `.verify/<app>/`), which removing `<tmp>` does not touch. `<tmp>` is a new directory from `mktemp -d`, outside `<repo>`.
- **Keep your context small.** Run each conflict resolution (step 4), check gate run and merge-result drive (step 5) in a fresh subagent that writes its report to a file and returns only its status block. Run the short commands yourself.
- **A failed command is evidence.** Quote it and its error, repair the cause when it lies in how the command was run, and run it again. After a lost connection, check whether a push or `cr merged` happened before repeating it: `git ls-remote origin <target>` and `goodflows cr status --json -n <number>` show it.

## 1. Find the change request

The user names a change id, a change request number, or neither (the current branch's). Check that `goodflows` is installed, that the config has a `[reporting]` block with a project, that the variable its `token_env` names is set with an `sk_` key (never print it), that `~/.env` does not hold a different key (the check in gf-change-land), and that `git check-ignore -q .goodflows/` and `git check-ignore -q .verify/` each succeed (`-q` takes one path per command), so this skill's files never dirty the tree. When either fails, stop before taking a lease or writing any file, name the path that is not ignored, and say that a person adds it to `.gitignore` and then asks to merge again.

- With a change id, use the current branch when its change request links that id, else a local or remote branch named after the id when its change request links it. When neither does, ask the user for the branch or the change request number.
- `goodflows cr status --json -n <number>` (without `-n` only to find the current branch's number) must show `.change_request` open with a `change_id`. With no linked change, this skill does not apply: say so, and point to `goodflows cr lease --help` and `goodflows cr merged --help`, which describe merging one by hand. Keep `number`, `change_id`, `head` (the head SHA), `source_branch` and the target branch.
- Check out `source_branch`. The working tree must be clean and its HEAD must be the head SHA. Fetch first; when the local branch is behind `origin/<source_branch>` at that head, fast-forward it. Any other difference stops the merge: the server grades the head it was told about.

## 2. Check that it can merge

- `goodflows cr verdict --json -n <number>`: `.verdict.state` must be `mergeable`. Otherwise stop and report each of `.verdict.reasons` with who clears it: missing input and failures are gf-change-build's (run it again on the change), and approvals, review items and dependencies are a person's, which the gf-change-land skill walks them through.
- The change must be archived at the head: `goodflows/changes/<id>/` must not exist, and a `goodflows/changes/archive/<date>-<id>/` must. An unarchived change would merge code without its durable specs; stop and say to run gf-change-build, which archives in the branch.

## 3. Take the lease

From the branch checkout, `goodflows cr lease acquire --json -n <number>` fetches the target and takes its merge slot for the head. Keep `.lease.id`, `.lease.base` (the target commit you merge onto) and `.lease.target_branch`. A retry by the same key for the same head returns the lease it already holds.

- `slot_taken`: another change request holds the slot until the time the message names. Wait until then and acquire again; after three tries, stop and report the holder.
- `not_mergeable`, `stale_head`, `not_open`: the state changed since step 2. Go back to step 1 once; if it repeats, stop and report the message.

Start the heartbeat loop at once. Its interval is a third of `.lease.expires_at` minus `.lease.acquired_at`, in whole seconds, at least 30. Start it detached from your shell, so it outlives the tool call that started it: with `setsid nohup`, as below, or with the harness's own way to keep a background process running.

```bash
mkdir -p .goodflows/merge/<number>
rm -f .goodflows/merge/<number>/heartbeat-failed
setsid nohup bash -c 'while sleep <interval>; do
  out=$(goodflows cr lease heartbeat <lease id> --json 2>&1) || { sleep 5; out=$(goodflows cr lease heartbeat <lease id> --json 2>&1); } || { { date; printf "%s\n" "$out"; } > .goodflows/merge/<number>/heartbeat-failed; exit 1; }
done' >/dev/null 2>&1 &
echo $! > .goodflows/merge/<number>/heartbeat.pid
```

The loop is alive when `kill -0 "$(cat .goodflows/merge/<number>/heartbeat.pid)"` succeeds and `heartbeat-failed` does not exist. Check that whenever a step below says to. A loop left running holds the slot with no limit, which is why cleanup stops it.

## 4. Merge locally

Make `<tmp>` with `mktemp -d` and work there, so the branch checkout stays as it is: `git worktree add --detach <tmp> <base>`.

- When `git merge-base --is-ancestor <base> <head sha>` succeeds, the merged commit is the head SHA: `git -C <tmp> checkout --detach <head sha>`, so `<tmp>` holds what will land. Nothing new is built.
- Otherwise, when `refs/goodflows/merge/<number>` exists and its first parent is `<base>` and its second is the head SHA, it is a merged commit an earlier run kept for a person's merge-result drive (step 5): `git -C <tmp> checkout --detach refs/goodflows/merge/<number>`. It is the merged commit, `RESOLVED` is the `resolved` list in `.goodflows/merge/<number>/kept.json`, and you go straight to step 5 with `KEPT` set. A kept ref with other parents is stale: delete it with `git update-ref -d`. When `kept.json` cannot be read in the shape step 5 gives, such as one kept by an older version of this skill, never delete or overwrite it or the ref: cleanup, show it, and ask the person whether to reuse the kept merge commit or start over. On "start over", delete the ref and `kept.json` and merge again. On "reuse", rewrite `kept.json` in the current shape with `uploaded` and `person` empty, so every graded set is driven again on that commit, and go to step 5 with `KEPT` set.
- Otherwise, in `<tmp>`, `git merge --no-ff -m "Merge change request #<number>: <title> (<change id>)" <head sha>`, and the merged commit is the new `HEAD` of `<tmp>` (read its full SHA once). A conflict does not stop the merge: resolve it in this merge commit as below. Never resolve it on the branch: the branch keeps the head the server graded.

Either way, `git -C <tmp> rev-parse HEAD` must now be the merged commit. `RESOLVED` is the list of paths a resolution changed, empty when there was no conflict.

### Resolve a conflict

The resolution lives only in the merge commit in `<tmp>`. Never commit to, push or rewrite the branch, and never squash or rebase.

a. **List the conflicts.** `git -C <tmp> diff --name-only --diff-filter=U` gives the conflicted paths, `CONFLICTED`. Read `git -C <tmp> ls-files -u` too. Only a content conflict in a text file can be resolved here: each path has stages 2 and 3 (and stage 1, when it has one) with the same mode and no mode `160000`, and `git -C <tmp> diff --numstat <base> <head sha> -- <path>` does not show `-` for it. An add/add conflict of a text file counts. A modify/delete, rename, binary, file mode or submodule conflict is a stop (see the end of this section).
b. **Reuse a kept resolution.** When `.goodflows/merge/<number>/resolution.json` exists, read it. It is one JSON object, `{"head": "<full sha>", "base": "<full sha>", "paths": ["<path>", ...], "target_blobs": {"<path>": "<blob sha>", ...}, "needs": [{"path": "<path>", "reason": "<the glob, or why it counts as covered>"}, ...]}`, with `paths` sorted and `target_blobs` holding each path's blob at its base (`git rev-parse <base>:<path>`). The resolved files are under `.goodflows/merge/<number>/resolution/`.
   - It applies when its `head` is the head SHA, its `paths` equal `CONFLICTED`, and each path's blob at this `<base>` equals its `target_blobs` entry. A different base commit with the same blobs still applies.
   - When it applies and the person said yes to it, in reply to the stop that kept it or in this request in so many words (such as "yes, apply the kept resolution"), copy each kept file over its path in `<tmp>` and commit it as the end of d. says, skipping d.'s check: the person saw this exact resolution. A general "merge it" is not that yes.
   - When it applies and there is no such yes, it is still waiting on the person: cleanup, then show `.goodflows/merge/<number>/resolution.patch` again and ask for the yes, as the end of d. says.
   - When it does not apply, delete it and its files and resolve again.
   - When it cannot be read in this shape, such as one kept by an older version of this skill, never delete it: cleanup, show its `resolution.patch`, and ask the person whether to apply it or resolve again. On "apply it", copy the files under `resolution/` over their paths only when those paths equal `CONFLICTED`, the file names the head SHA, and `git apply --check` of `resolution.patch` against `<base>` succeeds, so the target has not changed those paths since the person saw it; then commit as the end of d. says. Otherwise stop again, saying which of these no longer matches. On "resolve again", delete it and its files and resolve again.
c. **Resolve.** In one fresh subagent, with this prompt filled in:

   ```text
   Resolve the merge conflicts in the worktree <tmp>, where the commit <head sha> (change request #<number>, change <change id>) is being merged onto <base> of branch <target>. The conflicted paths are: <CONFLICTED>. Edit only those files, and keep what each side meant: read each side's commits (git -C <tmp> log --oneline <merge base>..<base> -- <path> and the same for <head sha>) and the change's specs under goodflows/changes/ in <tmp>. Remove every conflict marker. Do not run git add, git commit or any other git command that writes, do not edit any other file, and do not run the app or its tests. Return without waiting on anyone. When the two sides contradict, so that keeping one means dropping what the other meant, do not choose: leave that file as it is and report it.

   Write what you changed in each file and why to <repo>/.goodflows/merge/<number>/resolve.md, ending with this block, and return only the block:

   STATUS: resolved|cannot
   REPORT: <report path>
   CANNOT:
   - <path> | <why the sides contradict, or none>
   ```

   Then check it yourself. `cannot` is a stop. `git -C <tmp> status --porcelain` must show no untracked path and no path outside `CONFLICTED` with a change in its second column, and `git -C <tmp> grep -n -E '^(<<<<<<<|\|\|\|\|\|\|\||>>>>>>>)( |$)' -- <CONFLICTED>` must find nothing. A line that is exactly `=======` counts as a marker too, unless `git show <base>:<path>` or `git show <head sha>:<path>` has the same number of such lines or more, such as a Markdown heading underline. A failed check is a stop.
d. **Decide whether it needs a person.** A resolved path needs a yes when it matches a `[[paths]]` glob whose outcome is `needs_review` or `blocked`, or is code a Must scenario covers:
   - **Read the policy.** `goodflows policy get --json` gives `.policy.effective.paths`, `.policy.effective.evidence.ignore_paths` and `.policy.builtin_ignore_paths`. In local mode read `git show <base>:goodflows/review-policy.toml` instead. A missing file is policy version 0: no `[[paths]]`, `ignore_paths` `["docs/**", "**/*.md"]`. A key the file leaves out takes version 0's default. A file that is not valid `review-policy/1` is a stop, because its `[[paths]]` cannot be trusted: check it against `goodflows schema show review-policy/1` (valid TOML; `format`, when present, is `review-policy/1`; only the sections and keys the schema lists; each `[[paths]]` holds only `glob` and an `outcome` of `needs_review`, `blocked` or `ignore`, at most 100 with distinct globs; globs follow the schema's glob rules). The built-in ignore paths are `goodflows/specs/**/*.md` and `goodflows/changes/**/*.md`.
   - **Match globs as `review-policy/1` defines them.** A glob matches the whole repository-relative path. `**` stands alone as a segment and matches any number of segments, `*` matches within one segment, and `?` matches one character other than `/`. Never use shell or gitignore matching, where `*` crosses `/` or a glob matches a base name.
   - **Find covered code.** In `<tmp>`, run `goodflows features validate --json`. When it exits 0, each file in `.files` whose `id` is in `.features` has `paths` globs in its YAML front matter. A resolved path is covered when it matches one. When it exits non-zero for any reason, the skill cannot tell what is covered: every resolved path that matches no `ignore_paths` or built-in ignore glob counts as covered, and the report quotes validate's first error.

   When no resolved path needs a yes, run `git -C <tmp> add -- <CONFLICTED>` and `git -C <tmp> commit -m "<the merge message>" -m "Resolved conflicts in:" -m "<one '- <path>' line per resolved path>"`. The merged commit is the new `HEAD` and `RESOLVED` is `CONFLICTED`. Go on without asking.

   When one does, stop for the person's yes. First run `git -C <tmp> add -- <CONFLICTED>`, then keep the resolution: write `.goodflows/merge/<number>/resolution.patch` with `git -C <tmp> diff --cached <base> -- <CONFLICTED>` (the resolution as a change to the target), copy each resolved file to `.goodflows/merge/<number>/resolution/<path>`, and write `resolution.json` as b. describes, with `needs` naming each path and the glob or the reason. Then run cleanup and report the patch, each path with why it needs a yes, and that a yes merges this exact resolution when the target has not changed those paths again.

A stop on a conflict is cleanup, then a report of the conflicted paths, the reason, and who acts next:

- A conflict it cannot resolve here, contradicting sides, a failed resolution check, or a check gate or Must scenario failure on the resolved merge: today's remedy. A person decides whether to merge the target into the branch and push it with `goodflows cr push`, after which gf-change-build verifies and ships the new head.
- An invalid `goodflows/review-policy.toml` on the target (local mode): a person fixes the file on the target, then asks to merge again.
- A missing `run-ci-<app>` or `verify-<app>` skill: a person adds it (the create-ci-skill and gs-create-verification-skill skills write them), then asks to merge again.
- A scenario only a person can drive when the server reads no merge-result run (regrading off or no graded set): today's remedy, so the head is graded with the person.
- A check gate or drive that returned `blocked`, such as an app that would not launch: the report quotes the error; whoever can fix that environment does, then asks to merge again.

Never fix a failure by editing a path outside `CONFLICTED`.

## 5. Grade the merge result

Check that the loop is alive (otherwise restart), then read `goodflows cr verdict --json -n <number>` again. The server asks for a merge-result run whenever the lease base differs from the base the head was graded on, which can happen on a fast-forward too, such as after a stacked parent merged. It counts any merge-result run on that base, whatever commit it graded, and it never runs CI on the merge result.

**Without a resolution** (`RESOLVED` is empty):

- `merge_result_ungraded` is the only rule in `.verdict.reasons`: drive each set whose `.verdict.scenarios.<source>.graded` is true (`intent`, `diff`, or both) on the merged commit, one fresh subagent per set, one after another, with the prompt below.
- `mergeable` with no reasons: skip to step 6.
- Anything else: cleanup, then stop and report it.

**After a resolution**, the merged commit is one no one has graded, so grade it yourself before the push, whatever the verdict says:

1. **Run the full check gate.** In one fresh subagent, in `<tmp>`, run the repository's full check gate through its `run-ci-<app>` skill (found as step 1 of the prompt below finds the verify skill). It changes no file, writes every command and result to `<repo>/.goodflows/merge/<number>/gate.md`, and returns `STATUS: passed|failed|blocked` with one `<check> | passed|failed | <log path>` line per check, where `<log path>` is the check's log file, or `gate.md` when the check writes none. A missing `run-ci` skill, a failed check or `blocked` is a conflict stop (the end of step 4's "Resolve a conflict"). Never skip, weaken or reconfigure a check to get a pass.
2. **Grade the Must scenarios on this commit.** When `.policy.effective.merge.regrade_merge_result` of `goodflows policy get --json` is true and the verdict grades a set, drive each graded set on the merged commit with the prompt below and upload the run, even when the verdict is already `mergeable`: a run of an earlier resolution on the same base would clear it. A merge-result run whose `merge_result.commit` is another commit never counts as grading this one. On a kept merged commit (`KEPT`), `kept.json` lists the sets already uploaded on that commit (`uploaded`) and, in `person`, each set handed to the person with its run folder. For each `person` set, check its run folder yourself: its `run.md` commit and `merge_result.commit` are the kept merged commit, no scenario is `not_run` with the reason "needs a person", and `goodflows cr validate <run folder>` passes; then upload it with `goodflows cr runs upload <run folder> -n <number>`, so the newest run of that set grades this commit. A folder that fails a check is a stop that keeps the commit and asks the person again. Drive every graded set in neither list. A `needs_person` drive is handled as below: keep the commit and hand the set to the person. When regrading is off or the verdict grades no set, drive the Must scenarios of the archived `qa-scenarios.md` instead, as local mode's step 4 does, and upload nothing; the server reads no merge-result run then, so a scenario only a person can drive is a conflict stop that keeps nothing. Any other failed or unrun Must scenario is a conflict stop.

Fill in the placeholders, including `<repo>` (the main checkout's absolute path), `<source>` and `<app>`:

```text
Drive the goodflows <source> scenario set of change request #<number> on a merge result and upload the run. The merged commit is <merged sha>, checked out clean in the worktree <tmp>, made on the target commit <base> of branch <target>. A heartbeat loop keeps the merge lease alive; do not touch the lease.

1. Find this repository's verify-<app> skill (the harness's installed skills, then .agents/skills/, .claude/skills/ and .cursor/skills/ in <repo>, then the user's skill directories) and read it.
2. In <tmp>, do the setup its run mode needs that git does not carry, such as installing dependencies or copying environment files from <repo>. When the app cannot be launched, return blocked with the error and upload nothing: a launch failure is not a result.
3. From <repo>, get the set the run grades: goodflows cr scenarios list --json -n <number> | jq -j '.sets.<source>.current.content' writes its exact bytes (jq -j, because jq -r adds a newline). Its sha256 must equal .sets.<source>.current.digest; when it does not, or content is null, return blocked. This file is the run's scenarios.md.
4. Follow the verify skill's run mode from <tmp> against that set. Change no code, spec, test or scenario, never mark a scenario not run, and list only non-empty evidence files. When a scenario can only be driven by a person, do not wait for one: drive every other scenario of the set, record each one only a person can drive as not_run with the reason "needs a person", do step 5 below so run.md carries the checked commit, dirty, merge_result and branch, move the folder to <repo>/.verify/<app>/ without validating or uploading it, and return needs_person with RUN set to it and the ids only a person can drive in BLOCKERS. The server grades a set by its newest merge-result run alone, so a run must hold every scenario of the set.
5. The verify skill writes run.md. Its commit must be <merged sha> and its dirty must be false: when either is not, return blocked with the value it recorded and, for dirty, the paths git status --porcelain shows in <tmp>. Never edit commit or dirty. Then add only these to its front matter: merge_result: {base: "<base>", commit: "<merged sha>"}, and set branch: "<target>". Move the run folder to <repo>/.verify/<app>/ when it was written under <tmp>.
6. From <repo>, goodflows cr validate <run folder>, then goodflows cr runs upload <run folder> -n <number>.

Write every command and result to <repo>/.goodflows/merge/<number>/merge-result-<source>.md, ending with this block, and return only the block:

STATUS: done|blocked|needs_person
REPORT: <report path>
RUN: <run folder, or none>
RESULTS:
- <scenario id> | passed|failed|not_run | <evidence path>
BLOCKERS:
- <evidence, or the scenario ids only a person can drive, or none>
```

A `blocked` drive is a cleanup and a stop. When step 5 uploads merge-result runs, a `needs_person` drive never waits under the lease: keep the merged commit with `git update-ref refs/goodflows/merge/<number> <merged sha>`, write `.goodflows/merge/<number>/kept.json` as one JSON object, `{"merged": "<full sha>", "base": "<full sha>", "head": "<full sha>", "resolved": ["<path>", ...], "uploaded": ["<source>", ...], "person": {"<source>": "<run folder>", ...}}`: `resolved` is `RESOLVED`, `uploaded` the sets already uploaded on this commit, and `person` each set handed to the person with its run folder, adding to the lists an existing `kept.json` for the same commit already holds, run cleanup, and stop. Report the scenario ids and how the person finishes the run: `git worktree add --detach <dir> refs/goodflows/merge/<number>`, drive those scenarios there, replace their `not_run` entries in the partial run folder's `run.md` with the results and add the evidence, update `finished_at`, leave `commit`, `dirty` and `merge_result` as they are, then ask to merge again. The next run reuses that commit (step 4) while the base and the head are unchanged, checks and uploads that run itself, so it counts for this commit. After the drives, check that the loop is alive; when it is not, the server may have dropped its merge-result check, so restart. Then read the verdict again. `mergeable` goes on to step 6. `merge_result_failed`, or any other reason, is a cleanup and a stop, reported with the failing scenarios and the run's evidence. The branch then needs the target merged into it before gf-change-build can verify and fix it, which a person decides, because the failure is in how the branch combines with the target, not in the branch alone.

## 6. Push and report the merge

Right before pushing, check all three, in this order: the loop is alive, `goodflows cr lease heartbeat <lease id>` succeeds (otherwise restart for either, except a failure that names `needs_review`, which stops as the heartbeat rule says), and `.verdict.state` of `goodflows cr verdict --json -n <number>` is `mergeable` (otherwise cleanup and stop). The heartbeat gives at least a full TTL for the push. Then push the merged commit without force: `git push origin <merged sha>:refs/heads/<target>`.

- Rejected because the target moved (non-fast-forward): restart.
- Rejected by branch protection, such as a rule that the target only takes pull requests: cleanup, then stop and report the host's message. Merging then needs the Git host's own merge flow or a person.

Once the push lands, run `goodflows cr merged -n <number> --commit <merged sha> --target <target> --lease <lease id>`. It records the merge and frees the slot; repeating the same report is safe, so on a failure retry it with the loop still running. When it still fails after three tries, stop the loop without releasing and report that the merge landed but is not recorded, with the exact command to run.

After it succeeds, stop the loop and remove the worktree, then delete what this merge kept: `refs/goodflows/merge/<number>` (`git update-ref -d`), `kept.json`, `resolution.json`, `resolution.patch` and `resolution/` under `.goodflows/merge/<number>/`. Do not delete the change's branch unless the user asked for that.

## 7. Report

Write it through the `gs-unslop` skill when it is installed. Say, in this order:

1. The change request number, the change id, and the merged commit on the target, with how it merged (fast-forward, merge commit, or merge commit with resolved conflicts). For a resolution, list every resolved path, whether it needed a yes, and the check gate's results.
2. The verdict at merge, and each merge-result run when step 5 ran.
3. Anything that stopped the merge, with the command and its decisive output, and who acts next. When the stop came after the lease was taken, say whether the lease was released, and how many restarts the run took.
4. That the target branch's CI now runs on the merged commit. Watch it when the harness can follow CI, and report a failure with its job and log line.
