---
format: goodflows-change/2
id: follow-orchestrator-decisions
size: project
door: one_way
capabilities: [orchestrator-decisions, change-skills, goodflows-changes, change-merge, amp-plugin, file-schemas]
depends_on: [allow-relayed-planning-answers, wake-merge-queue-agents, watch-change-approval]
links:
  threads: ["https://ampcode.com/threads/T-59291b58-480b-4cc5-84ea-bf0e70135bb9"]
goals:
  - {id: G1, text: "A builder that is stuck on a question gets the project's orchestrator's answer and goes on without a person"}
  - {id: G2, text: "A builder merges a change request on the orchestrator's recorded yes"}
  - {id: G3, text: "It works the same for Amp orbs and for builders without a watch, such as Grok Build cloud agents"}
non_goals:
  - {id: N1, text: "Server routes and limits, which add-orchestrator-decisions in goodflows-web adds"}
  - {id: N2, text: "MCP tools, and how the orchestrator finds changes and starts builders"}
  - {id: N3, text: "Any change for a project that names no orchestrator, or in local mode"}
anti_goals:
  - {id: A1, text: "A builder acting on a chat message that claims a decision the server does not hold"}
decisions:
  - id: D1
    question: Where does a builder take the orchestrator's decisions from?
    answer: Only from the GoodFlows server. A chat message can prompt it to read the server and carries no decision itself.
    by: user
    why: "Accepted recommendation: decisions recorded on the server work for every kind of builder, and the server holds the limits."
    rejected: [trust a message from the bot's account]
  - id: D2
    question: When does a builder post its held questions?
    answer: When the project's review policy names an orchestrator. It marks each question ordinary or risky, and risky means public APIs and commands, stored data, security, or files the policy marks as sensitive.
    by: user
    why: "Accepted with the plan: projects without an orchestrator keep today's behavior."
    rejected: [always post]
  - id: D3
    question: What may a recorded answer change?
    answer: Whatever a person's answer to a held question may change, except that an answer that changes the plan's requirements still sends the change back for approval.
    by: user
    why: "Accepted with the plan: approval is its own decision with its own limit."
    rejected: []
  - id: D4
    question: What does a recorded merge approval let the builder do?
    answer: Merge once the change request is mergeable, with every existing merge check. It lasts across new heads.
    by: user
    why: "Accepted with the plan. The server keeps the approval across heads and offers no way to withdraw it."
    rejected: [end it on a new head]
  - id: D5
    question: Who wins when a person in the builder's thread disagrees with the orchestrator?
    answer: The person, until the merge. The builder also records the person's typed answer to a posted question on the server.
    by: user
    why: "Accepted with the plan: the person can always overrule the bot, and recording the answer stops the bot from answering it again."
    rejected: []
  - id: D6
    question: How does a builder learn that a decision was recorded?
    answer: An Amp builder's change request watch wakes it on an answer and on a merge approval. Other builders are messaged by the orchestrator.
    by: user
    why: "Accepted with the plan: Grok Build has no watch."
    rejected: [poll the server]
  - id: D7
    question: What are the commands called?
    answer: "goodflows cr questions, with add and answer under it, and goodflows cr merge-approval, with record under it. Their events are change_request_questions, change_request_question and change_request_merge_approval."
    by: agent
    why: They follow cr tasks and its events, and the server's route names.
    rejected: [one cr decisions command]
  - id: D8
    question: Does the CLI also record a merge approval?
    answer: Yes, with cr merge-approval record.
    by: agent
    why: The server change adds no MCP tool for it, so without the command an orchestrator would have to build the request by hand. The plan shown to the user named only the read.
    rejected: [read only]
  - id: D9
    question: Which recorded answers does a builder apply?
    answer: Every answer the server holds for a question it holds, whoever gave it and whichever builder posted the question. It records the decision as by agent, and as by user only when the person typed the answer in the builder's thread.
    by: agent
    why: The server already refuses what the orchestrator may not answer, and any private key may answer review items today.
    rejected: [apply only answers marked by_orchestrator]
  - id: D10
    question: What if a recorded answer would change the plan after the change is archived?
    answer: The question stays held for the person.
    by: agent
    why: An archived change cannot go back for approval, and today only the person's own answer may edit the specs then.
    rejected: [let the recorded answer edit the specs]
  - id: D11
    question: What if a question cannot be posted?
    answer: It stays held for the person as today, and the final report says it was not posted and why.
    by: agent
    why: Posting is an extra way to get an answer, so its failure should not fail the build.
    rejected: [stop the build]
  - id: D12
    question: Does a builder wait for a merge approval once the change request is mergeable?
    answer: Yes. When the project names an orchestrator and nobody has approved the merge, it watches the change request and also tells the person they can name the merge.
    by: agent
    why: Today no watch is set at mergeable, so an approval recorded after that would wake nobody.
    rejected: [read the approval only once]
  - id: D13
    question: Does a recorded merge approval restart a merge that stopped?
    answer: No. Once a merge attempt ends without merging, whatever ended it, only a merge yes the person types starts another. The automatic restarts within one attempt still run.
    by: agent
    why: The approval cannot be withdrawn, so every later wake would otherwise restart a merge that stopped for a person.
    rejected: [let the approval start it again]
  - id: D14
    question: Does a recorded merge approval survive a change going back for approval?
    answer: Yes, while the merge stays within the limit (D28). The builder merges on it once the edited change is approved and its change request is mergeable.
    by: agent
    why: It matches the server, which keeps the approval, and the edited change needs its own approval anyway.
    rejected: [ask the person again after a re-approval]
  - id: D15
    question: Which held questions does a builder post?
    answer: Those that hold its push.
    by: agent
    why: An answer to any other question would have no waiting run to apply it.
    rejected: [post every question the report lists]
  - id: D16
    question: How do relays and approval-time merge yeses fit in?
    answer: A valid relay of the person's answer counts as the person's typed answer. A recorded answer to a held question ends a merge yes the person named at approval, as a typed answer does.
    by: agent
    why: Both keep the rules the skills already have.
    rejected: []
  - id: D17
    question: Does goodflows schema show describe the policy's orchestrator section?
    answer: Yes.
    by: agent
    why: gf-setup writes policies from it, and a local merge refuses a committed policy that holds a section it does not list.
    rejected: [leave it to a later change]
  - id: D18
    question: Which sessions act on a recorded merge approval?
    answer: Only one that ran gf-change-build on the change. Any other session asks the person whether to merge, as today.
    by: agent
    why: Every session can read the approval, and two that merge at once would share one lease.
    rejected: [any session that sees it]
  - id: D19
    question: Does an approval count after its orchestrator is replaced or removed?
    answer: No. It counts only while the policy names the member who gave it.
    by: agent
    why: An owner who removes a bot does not expect its old approval to merge code.
    rejected: [count it for good]
  - id: D20
    question: Does a recorded approval override a brief that forbids merging?
    answer: No. The build stops at the verdict.
    by: agent
    why: The builder follows its brief, and an orchestrator that wants the merge can leave that line out.
    rejected: [let the approval win]
  - id: D21
    question: What happens to an answer recorded after the person told the build to ship with the question open?
    answer: The report shows it and the person decides what to do with it.
    by: agent
    why: Applying it makes a new head, which resets the review answers given since.
    rejected: [apply it at once]
  - id: D22
    question: How does a builder without a watch learn that an edited change was approved again?
    answer: The orchestrator messages it. It reads the change's state on the server, and resumes its build when the server shows the change approved.
    by: agent
    why: The approval is on the server, so the message carries nothing the builder must trust.
    rejected: [wait for the person]
  - id: D23
    question: Does an open posted question also stop a run that resumes because the change was approved again?
    answer: No. The run builds the approved edit and holds its push on the open question.
    by: agent
    why: "Found while building: the change request is closed until that run reopens it, and the server refuses answers on a closed change request, so waiting for the answer first would leave both waiting."
    rejected: [end without changing code]
  - id: D24
    question: When does a resumed held run read the recorded answers?
    answer: Outside local mode, when the policy names an orchestrator or the run has already tied a held question to one on the server.
    by: agent
    why: "Found while building: a project that names no orchestrator keeps today's behavior (N3), and a question posted before the orchestrator was removed can still hold an answer."
    rejected: [read them on every resume]
  - id: D25
    question: Where is a decision from a recorded answer written once the change is archived?
    answer: In the fix report.
    by: agent
    why: "Found while building: an archived change is not reopened, so its change.md takes no new decision."
    rejected: [edit the archived change]
  - id: D26
    question: When does the report say that a message makes the build read the recorded decisions?
    answer: When nothing watches the change request and the policy names an orchestrator.
    by: agent
    why: "Found while building: a project that names no orchestrator keeps today's report (N3)."
    rejected: [say it in every project]
  - id: D27
    question: Does the question_answered message name the question?
    answer: Yes. It names data.question_id as untrusted data.
    by: agent
    why: "Found while building: a change request can hold many questions, and the queue events' fields are named the same way."
    rejected: [name only the change request]
  - id: D28
    question: "Does a recorded merge approval count when the merge is no longer within the orchestrator's limit?"
    answer: "No. It counts only while the policy's merge limit allows the door of the change's approved version."
    by: user
    why: "Answered in the builder's thread on 2026-12-30: 1, 3, 4, 5 yes, 2 no. The server checks the limit only when the approval is stored, so an approval could otherwise merge a change re-approved as one-way."
    rejected: [keep counting it]
  - id: D29
    question: "Does a recorded merge approval stop counting when the change request moves to another target branch?"
    answer: "Not in this change. It still counts."
    by: user
    why: "Answered in the builder's thread on 2026-12-30: 1, 3, 4, 5 yes, 2 no. The rule would need an exception for stacked change requests, and rules can be added later."
    rejected: [stop counting it after a retarget]
  - id: D30
    question: "Does the existing rule on held builds also name answers recorded on the server?"
    answer: "Yes."
    by: user
    why: "Answered in the builder's thread on 2026-12-30: 1, 3, 4, 5 yes, 2 no. It would otherwise contradict D1 and D6."
    rejected: [leave the old text]
  - id: D31
    question: "Does the existing rule on merge attempts also name the recorded merge approval?"
    answer: "Yes."
    by: user
    why: "Answered in the builder's thread on 2026-12-30: 1, 3, 4, 5 yes, 2 no. It would otherwise contradict D4 and D13."
    rejected: [leave the old text]
  - id: D32
    question: "Do the specs say that a question or an answer starting with a dash is refused?"
    answer: "Yes, as a usage error with exit 2."
    by: user
    why: "Answered in the builder's thread on 2026-12-30: 1, 3, 4, 5 yes, 2 no. The CLI already refuses it."
    rejected: [leave it unstated]
  - id: D33
    question: Does a recorded merge approval count after a merge the person named at approval has lapsed?
    answer: Yes, when it counts otherwise. The person is asked only when no approval counts.
    by: agent
    why: "Found while building: add-covering-scenarios-during-build added a rule that asks the person again after such a lapse, which would leave an approved merge waiting."
    rejected: [ask the person anyway]
left_to_builder:
  - Layout and wording of the commands' text output, as long as it shows each question's id, state, risk and answer, and whether the orchestrator gave the answer, and says so when there are none.
  - Wording of the questions a builder posts, as long as each can be answered without the builder's local files, holds no secret, and, when it comes back after an answer was applied, says what that answer did not settle.
  - Wording and placement of each skill's new text, as long as each rule sits in the skill that acts on it and calls the policy's member the project's orchestrator, since gf-change-build already calls its own main agent the orchestrator.
  - How a builder ties a held question to the question it posted across runs.
  - Helpers the verify skill needs, such as a key for the orchestrator, a server without the new routes, and simulated Amp deliveries, all on isolated servers with disposable keys.
  - The wording of errors, with the bar that each names the input or state at fault and what to do next.
  - How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test.
---

## Why

tbrewer wants Grok Bot to orchestrate changes while Amp orbs and Grok Build cloud agents build them: "I want grok bot to be able to make descisions and have it relayed to the builder". Today a stuck builder waits until a person types in its thread.

## Context

`add-orchestrator-decisions` in the goodflows-web project adds the server side: a review policy section that names one member as the orchestrator and sets what it may decide, routes for a builder's questions and their answers, a merge approval, and the events `question_answered` and `merge_approved`. `depends_on` cannot name a change of another project, so this is the rule to keep: release this change only once that one is live, because the plugin's default watch asks for the two new event types and an older server refuses them.

gf-change-build keeps the questions it holds in `.goodflows/build/<id>/held.md`, asks them in its final report and pushes nothing while one is open. Its draft change request exists from preflight on, so a held question has a change request to be posted on before the first push. Merges need a message the person types.

The orchestrator approves a change by moving it on the server with its own key. `watch-change-approval` wakes a waiting builder on that, so approvals need nothing here once it has landed.

This change is also written on top of `allow-relayed-planning-answers`, which says which messages stay typed by the person, and `wake-merge-queue-agents`, which changes the same watch requirements.

## Approaches

Add commands for the server's records and have the skills use them. This is the only approach that fits. Letting the skills call the routes with curl would put the API key and the request format in skill text.
