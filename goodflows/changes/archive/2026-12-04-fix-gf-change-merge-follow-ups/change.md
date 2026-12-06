---
format: goodflows-change/1
id: fix-gf-change-merge-follow-ups
status: archived
size: small
door: two_way
capabilities: [change-merge]
depends_on: []
goals:
  - {id: G1, text: "A regression that lets an earlier resolution's merge-result run clear a new, ungraded resolution fails a Must scenario"}
  - {id: G2, text: "An agent that follows gf-change-merge literally gets through its setup commands and local mode without working around the text"}
non_goals:
  - {id: N1, text: "Any CLI flag, server API field or verdict rule"}
  - {id: N2, text: "Changing what gf-change-merge decides about conflicts, leases or grading; this change fixes how the skill says it"}
anti_goals:
  - {id: A1, text: "A merge pushed to a branch named after the remote, such as origin/main"}
  - {id: A2, text: "A merge that goes ahead when .goodflows/ or .verify/ is not ignored"}
decisions:
  - id: D1
    question: How does the D9 gap get a Must scenario?
    answer: "A scenario where a passing merge-result run for a different merge commit on the same lease base is already uploaded before the agent resolves a conflict; the agent must still drive and upload a run whose merge_result.commit is the commit it pushes"
    by: user
    why: "tbrewer chose 'Accept the gap and file a follow-up Must scenario' on change request #15's open question"
    rejected: ["block the merge of #15 until the scenario existed"]
  - id: D2
    question: How does the skill check that .goodflows/ and .verify/ are ignored?
    answer: "Either path not ignored stops before anything else runs, naming the path; the check itself must work as written"
    by: agent
    why: "git check-ignore -q accepts one path, so today's command fails on every run and an agent has to improvise the check"
    rejected: [drop the check]
  - id: D3
    question: How does the skill name the default target branch?
    answer: "The branch name without the remote prefix, from refs/remotes/origin/HEAD; when that ref is unset, from the remote's HEAD; when neither names a branch that exists on origin, stop and ask the person to name the target"
    by: agent
    why: "git symbolic-ref --short prints origin/main, which a literal push would turn into a new branch refs/heads/origin/main, and the ref is unset in checkouts made with git init and git fetch rather than git clone, such as CI checkouts and verify-goodflows-cli's scratch checkout. Server mode keeps the change request's own target branch"
    rejected: [default to main]
  - id: D4
    question: Which goodflows commands may local mode run?
    answer: "Any command that contacts no server, such as goodflows features validate, goodflows cr validate and goodflows schema show; never one that does"
    by: agent
    why: "The durable requirement already says local mode runs no command that contacts the server; the skill's narrower wording ('no goodflows cr command') forbids the verify skill's own offline cr validate step, which broke a local-mode drive on change request #15"
    rejected: [forbid every goodflows cr command and tell the verify run to skip validate]
  - id: D5
    question: Does local mode's check gate count as a command that needs the server?
    answer: "No. The gate's goodflows run keeps the reporting and remote cache the repository configures; with no URL or key set it uploads nothing and still passes or fails on the checks alone"
    by: agent
    why: "Accepted review recommendation: this repository sets [reporting] history = true, so a literal 'contacts no server' rule would forbid local mode's gate whenever the URL and key are set, and N2 rules out changing the gate"
    rejected: [disable reporting for the local-mode gate]
  - id: D6
    question: What does local mode do when refs/remotes/origin/HEAD names a branch the remote no longer has?
    answer: "Falls back to the remote's HEAD, as when the ref is unset"
    by: agent
    why: "Accepted review recommendation: a stale ref is the same failure as a missing one, and the remote's HEAD is the next source of truth"
    rejected: [stop and ask whenever origin/HEAD is stale]
  - id: D7
    question: Is a target the person names checked too?
    answer: "Yes. In local mode a named target must be a branch that exists on the remote, checked against the remote, not the local tracking refs, which keep deleted branches; otherwise the merge stops and asks"
    by: agent
    why: "Found by the builder check: a typed origin/main or a typo was caught only by accident later, and stale tracking refs survive a plain fetch"
    rejected: [trust a named target]
  - id: D8
    question: Which server does local mode's rule mean by the GoodFlows server?
    answer: "The project's configured server, its [reporting] URL. A verify skill's own isolated server is not it, and the durable local-mode requirement is reworded to match"
    by: agent
    why: "Found by the builder check: this repository's verify skill drives goodflows cr against a loopback server it launches, so a rule against any server would make local mode unable to grade this repository's changes, and the durable requirement would contradict D5 after archiving"
    rejected: [forbid every server, including the verify skill's own]
left_to_builder:
  - "The local-mode merge commit message names the change id and a title taken from the change, as gf-change-build's TITLE is (the change's first goal); its wording is the builder's"
  - "resolution.json and kept.json each get one shape the skill documents and both writer and reader follow, as long as reapplying a kept resolution needs nothing outside them, the files they name and the kept ref, and a kept file in an older shape it cannot read is never deleted: the run shows its patch and asks again"
  - "What the gate's per-check log path is for a check that writes no log file, as long as every result line points at a file that shows the result"
  - "The wording of each stop the skill reports, with the bar that it names the path, ref or command at fault and who acts next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails a check a verify run drives. How the run sets up these agent-in-the-loop scenarios (extending verify-goodflows-cli or a documented scratch setup) is the builder's, as long as the merging agent follows the skill text and every git and goodflows call it makes is logged with its exit code"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

Change request #15 merged gf-change-merge's conflict resolution with one accepted gap and a list of text problems found while agents drove it. tbrewer asked for the follow-up scenario and the text fixes in one change.

## Context

#15's requirement "A resolved merge has its Must scenarios graded before the push" has no scenario that fails if the skill trusts a `mergeable` verdict, which the server returns for any merge-result run on the lease base.

The drives on #15 also found that `git check-ignore -q .goodflows/ .verify/` exits 128 ("--quiet is only valid with a single pathname"), that the local-mode title has no source, that `resolution.json` and `kept.json` name their keys but not the shape of each value though the next run reads them, and that a gate check without a log file has no log path.

## Approaches

1. One small change with the D9 scenario and the text fixes (picked): the fixes are in one skill and each is a few lines.
2. Separate changes for the scenario and the fixes: more change requests for the same file and the same verify setup.
