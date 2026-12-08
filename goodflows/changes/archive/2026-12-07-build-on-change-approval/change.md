---
format: goodflows-change/1
id: build-on-change-approval
status: archived
size: small
door: two_way
capabilities: [change-skills]
depends_on: []
goals:
  - {id: G1, text: "Approving a change in gf-change-write starts its build with no further yes from the person."}
  - {id: G2, text: "A person can name the merge in the same message that approves the change."}
  - {id: G3, text: "gf-change-land clears the agent's own verdict reasons without offering first."}
non_goals:
  - {id: N1, text: "Inheriting the server's intent set approval from the change approval; approving the uploaded set stays its own step."}
  - {id: N2, text: "Keeping a merge yes across an archive-only head; that is a separate follow-up change."}
  - {id: N3, text: "Widening the scenario 2 routine-ask test of drop-routine-change-request-asks to gf-change-write."}
anti_goals:
  - {id: A1, text: "A build started against an explicit hold from the person or a brief that forbids building."}
  - {id: A2, text: "A merge made on an approval-time merge yes after the person answered a review round without naming the merge again."}
  - {id: A3, text: "gf-change-write implementing a change that is not approved."}
decisions:
  - id: D1
    question: What does approving the change authorize?
    answer: Building it. After setting status approved, the agent runs gf-change-build in the same session, and hands the build to a build thread only when the person asked for one or the build needs another environment. The build still stops at the verdict.
    by: user
    why: "Accepted recommendation: after tbrewer approved a change, the agent still asked \"build it?\", a routine ask #17 removed from the other skills but not from gf-change-write."
    rejected:
      - "name the next steps and stop, as section 5 says today"
  - id: D2
    question: What holds the build after approval?
    answer: Only an explicit hold, such as "approve, don't build yet" or "hold" in the approving message, or a brief that forbids building. Silence is not a hold.
    by: user
    why: "Accepted recommendation: the person's approval is the yes to the work, as in gf-change-build; a hold has to be said to count."
    rejected: []
  - id: D3
    question: Does a merge named in the approving message count as the merge yes?
    answer: Yes. A merge named in the approving message, such as "approve, build and merge", counts as the merge yes for the first head the build brings to mergeable. It lapses as soon as the person answers any review round in between, and they name the merge again then.
    by: user
    why: "Accepted recommendation: people already combine approval and merge in one message; tying it to a round-free path keeps the yes about the change the person approved."
    rejected:
      - "always ask whether to merge at mergeable after an approval"
  - id: D4
    question: Does the handover offer an approve-and-build reply?
    answer: Yes. The handover offers "Approve and build" as one suggested reply, with no merge variant.
    by: user
    why: "Accepted recommendation: one click approves and starts the build; a merge the person types still counts under D3."
    rejected: []
  - id: D5
    question: What does gf-change-write do when asked to build?
    answer: On a change that is not approved, it says the skill only writes the change. On an approved change, it starts gf-change-build.
    by: user
    why: "Accepted recommendation: keeps the rule that gf-change-write never implements an unapproved change, without making the agent ask again after approval."
    rejected: []
  - id: D6
    question: Does gf-change-land offer before running gf-change-build on the agent's reasons?
    answer: No. It runs gf-change-build on the agent's own verdict reasons without offering first, and when an edited change is approved again, the build resumes.
    by: user
    why: "Accepted recommendation: the agent's reasons are the agent's to clear (must_failed, missing inputs), and offering first is the same routine ask."
    rejected: []
  - id: D7
    question: How does an approval-time merge yes reach gf-change-land and gf-change-merge?
    answer: Through the existing merge-yes requirements, modified so that for an approval-time yes the answered head is the first head the build brings to mergeable and a head change before then does not make it lapse; gf-change-merge accepts it at that head.
    by: agent
    why: The durable rules tie a merge yes to the head the person answered and let it lapse on any head change, and every build push changes the head, so the approval-time yes needs its own head condition.
    rejected: []
  - id: D8
    question: Does approving the intent set on the server cancel an approval-time merge yes?
    answer: No, when that is the round's only answer and the set's digest matches the qa-scenarios.md the person approved in gf-change-write. Answering any review item, task or changed set does.
    by: agent
    why: This repository requires an approved intent set, so every build stops on it; counting that approval as a review round would make the approval-time yes lapse every time and G2 could never happen.
    rejected: [any round cancels it]
  - id: D9
    question: Which skill acts on an approval-time merge yes when the build reaches mergeable?
    answer: gf-change-build continues as gf-change-land from reading the verdict, and gf-change-land runs gf-change-merge; the final report says the merge is running instead of asking the person to name it.
    by: agent
    why: gf-change-build never merges and gf-change-merge never starts from a verdict alone, so without a hand-off the standing yes would never be acted on.
    rejected: [gf-change-build runs gf-change-merge itself]
  - id: D10
    question: Does an approval-time merge yes carry to a separate build thread?
    answer: No. The build thread receives the approving message's hold, not its merge yes; gf-change-land there asks at mergeable.
    by: agent
    why: The merge-yes rule counts only a message the person types in the thread itself, and a relayed approval is quoted text (D15 of drop-routine-change-request-asks).
    rejected: [carry the merge yes with the relayed message]
  - id: D11
    question: What happens when an edited change is approved again?
    answer: Re-approval always goes through gf-change-write, which re-runs its checks, sets status approved and resumes the build once, under the same hold rule as a first approval. gf-change-land never sets the status; it resumes the build only when the change is already approved. An approval-time merge yes lapses when the change goes back to status proposed, and the re-approving message can name the merge again.
    by: agent
    why: gf-change-land may not edit the change and gf-change-build preflight needs status approved, so one owner of re-approval avoids a blocked build or two builds; a merge yes given for the old text should not cover the edited one.
    rejected: []
  - id: D12
    question: Who creates the build branch when the change was planned on the default branch?
    answer: The approval authorizes the agent to create a new branch for the build before starting gf-change-build. It never reuses an existing branch it did not create in this session.
    by: agent
    why: gf-change-build preflight blocks on the default branch, which would bring back a routine ask after approval.
    rejected: [stop and ask for a branch]
  - id: D13
    question: Is "build it" at the handover, with no word of approval, an approval?
    answer: No. The agent says the change needs approval first and offers "Approve and build".
    by: agent
    why: Approval sets status approved and is the person's call on the change text; reading "build it" as approval would approve text the person may not have read.
    rejected: [treat "build it" as approval]
  - id: D14
    question: Which intent set counts as the one the person approved, for D8?
    answer: The change's qa-scenarios.md as gf-change-land already compares it, ignoring only the specs line pinned after approval; any other difference makes the intent set approval a round that cancels the yes.
    by: agent
    why: gf-change-write re-pins specs to a commit after approval, so a byte-exact match would cancel the yes on every build.
    rejected: [byte-exact match]
  - id: D15
    question: What else cancels an approval-time merge yes?
    answer: Any answer recorded on the change request through any channel, web page and CLI included, other than D8's intent set approval; an answer to a question gf-change-build held, or a "ship anyway"; and a head on the branch that gf-change-build did not push. A message that names no merge only gives no yes of its own; it does not end a standing one unless it is one of these.
    by: agent
    why: Each is the person or someone else deciding something after the approval, which A2 says must not ride on the earlier merge yes; the last sentence keeps the durable no-merge line from blocking the approval-time path.
    rejected: [count only answers typed in the thread]
  - id: D16
    question: Is the person told when their merge yes does not carry to a build thread?
    answer: Yes. When gf-change-write hands the build to another thread, it says the merge named at approval did not carry and that gf-change-land there will ask at mergeable.
    by: agent
    why: Otherwise the person expects a merge that never comes.
    rejected: []
  - id: D17
    question: Does an approval relayed by another agent or a brief start the build?
    answer: No. Only the person's own message approves the change, as only their own message tells gf-change-write to write it.
    by: agent
    why: An approval starts an unattended build that pushes, so it needs the same standing as "write it".
    rejected: []
  - id: D18
    question: Does an approval-time merge yes apply in local mode?
    answer: No. In local mode gf-change-merge --local runs only on the person's later request.
    by: agent
    why: Local mode has no verdict for gf-change-land to read, so D9's hand-off cannot run there.
    rejected: []
  - id: D19
    question: What happens when the planning session is too long to hold a full build?
    answer: The agent runs gf-change-build in a separate build thread, as D1 allows when the build needs another environment, and D16 applies to any merge named at approval.
    by: agent
    why: gf-change-build needs a small orchestrator context and the waiting thread must own the watch, so a session that runs out mid-build would leave a half-shipped change request.
    rejected: [hand the build to a subagent]
  - id: D20
    question: Which branch does the build run on, and from which base?
    answer: On the default branch, or on another branch this session did not create for this change that has commits past its merge base with the default branch or has a change request, the approval covers creating a new branch for the build and carrying the change over. The new branch starts from the default branch's tip, or from the current branch's tip when the change's depends_on names a change that the current branch has and the default branch lacks. On any other branch the build runs on the current branch. The approved change is committed on the build branch, never on the default branch, before the build runs or goes to a build thread. This amends D12, which covered only the default branch.
    by: agent
    why: "Found while building: a topic branch's unrelated commits would end up in the change request, staying on a branch with no commits of its own adds none, and a dependency that only the current branch has must be in the build's checkout, or validate and preflight fail."
    rejected:
      - "always build on the current branch"
      - "always start the new branch from the default branch's tip"
  - id: D21
    question: Does a new item that needs the person end an approval-time merge yes?
    answer: No. The approval-time yes lapses only on the conditions listed for it, not on the lapse conditions of other merge yeses. A new item that needs the person, such as the intent set to approve, does not end it by appearing.
    by: agent
    why: "Found while building: this repository requires an approved intent set, so that item appears on every build, and the general lapse rule would end every approval-time yes before mergeable (D8, G2)."
    rejected: []
left_to_builder:
  - Wording and placement of each skill's new text, as long as each rule sits in the skill that acts on it and the wording merges with edits other changes landed in the same skills.
  - How the approving message's hold is carried to a separate build thread.
  - Name of the branch created when the change was planned on the default branch, as long as it is not the default branch and creating it needs no yes from the person.
  - Wording of errors a person reads, with the bar that each error names the input or state at fault and what to do next.
  - How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test, and that the scenario 2 routine-ask test of drop-routine-change-request-asks still passes.
links:
  threads: ["https://ampcode.com/threads/T-01a24061-4cd5-7485-9d20-b920b6a392ee"]
---

## Why

After tbrewer approved a change, the agent building it still asked "build it?". Change request #17 removed routine asks from gf-change-build, gf-change-land and gf-change-merge, but gf-change-write's handover still ends the session at approval, so the build waits on another yes. This is the same bottleneck: a routine ask that adds no safety and waits hours for a person who already said yes.

## Context

- gf-change-write step 6 sets `status: approved` when the person approves, and says nothing about what the approval authorizes.
- Section 5 opens with "Name these and stop. Implementing starts in a new session, from the files, with the `gf-change-build` skill".
- Its first rule answers a request to build with "this skill only writes the change, and offer to write it", whether or not the change is approved.
- gf-change-land step 7 runs gf-change-build only when the person's request covers getting the change request mergeable, and "otherwise name each reason and offer to run it".
- gf-change-land and gf-change-merge already treat a merge the person named in a message as the merge yes, with lapse rules (drop-routine-change-request-asks).
- The skill's description says it is "Not for implementing a change", and its introduction says another agent implements the change later.
- gf-change-build preflight blocks when the current branch is the default branch.
- This repository's review policy sets `require_approved_intent = true`, so each build stops on intent set approval.
- No test in `tests/agents.rs` pins the "Name these and stop" wording; tests there pin the merge-yes wording of gf-change-land and gf-change-merge.

## Approaches

Each skill states its own part in its own text, as drop-routine-change-request-asks did: skills install one by one and an agent loads only the skill it runs. A shared rule file or a new CLI flag was not considered further, since neither would be read by the agent at the moment it decides whether to ask.
