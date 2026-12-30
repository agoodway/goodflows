---
format: goodflows-change/2
id: allow-relayed-planning-answers
size: small
door: two_way
capabilities: [change-skills]
depends_on: []
goals:
  - {id: G1, text: "A planning answer the person gives in another thread counts when an agent relays it, so planning does not stall on retyping"}
  - {id: G2, text: "Approving a change, and every other approval, still needs a message the person types in the thread that acts on it, except that the person's own answer to a dialog that thread raised also approves or re-approves a change (D22)"}
non_goals:
  - {id: N1, text: "Changing how a merge yes named at approval or with review answers lapses"}
  - {id: N2, text: "Any server, CLI or plugin change; the rule lives in the skills' text"}
anti_goals:
  - {id: A1, text: "An agent acting on words the person did not write, such as a paraphrase or a relay whose author it could not confirm"}
  - {id: A2, text: "A relay that approves a change, answers a review item or names a merge"}
links:
  threads: ["https://ampcode.com/threads/T-01a24061-4cd5-7485-9d20-b920b6a392ee"]
decisions:
  - id: D1
    question: Does a relayed "write it" count?
    answer: Yes. A valid relay of the person's "write it" tells gf-change-write to write the change.
    by: user
    why: "Accepted recommendation: writing only creates the change in backlog and pushes its files; approval still needs a typed message, so nothing is built on a relay."
    rejected: [keep "write it" typed]
  - id: D2
    question: Do relayed answers count for questions marked answer individually, such as wire contracts and other one-way doors?
    answer: Yes, when the relay quotes the person's numbered answer to that question word for word, such as "Q3 yes". A relayed "yes to all" settles none of them.
    by: user
    why: "Accepted recommendation: it is still the person's own first answer, carried by another thread; only the carrier changes."
    rejected: [keep answer-individually questions typed]
  - id: D3
    question: What makes a relay valid?
    answer: The relay gives the person's exact words and a link to the message that holds them. The receiving thread opens the link with read_thread and confirms the person wrote that message and that the words match. It refuses a paraphrase, a link it cannot read, and an author it cannot confirm. A "send it yourself" reply to a line an agent drafted counts as the person's answer only when the relay quotes the draft exactly as the person was shown it and links both the draft and the reply.
    by: user
    why: "Accepted recommendation: checking the source message keeps an agent from acting on words the person did not write (A1)."
    rejected: [trust the relaying agent's quote without checking, count "send it yourself" on any drafted line]
  - id: D4
    question: Which answers may a relay carry, and which stay typed?
    answer: A relay may carry planning answers in gf-change-write, "write it", and answers to questions gf-change-build held. These stay messages the person types in the thread that acts on them, namely approving or re-approving a change, answers to review items and intent-set approvals in gf-change-land, any merge yes, choosing --local, and "don't ask me anything".
    by: user
    why: "Accepted recommendation, on tbrewer's decision relayed from T-c80c00e3: \"Plan the rule change: relay planning answers, but keep approvals typed by me\"."
    rejected: [let relays carry review answers or a merge yes]
  - id: D5
    question: Who counts as the person when the receiving thread checks a relay's author?
    answer: The Amp user who owns the receiving thread, the person it plans or builds for, never the thread that created it; the source message's sender must be that user. A relayed message from anyone else does not count.
    by: agent
    why: Matching the thread's own person is the check read_thread can make without guessing identities across workspaces.
    rejected: [any workspace member]
  - id: D7
    question: What does the receiving thread do with a relay it refuses?
    answer: It records nothing from it, says which check failed, and asks for the person's typed answer or a relay that passes. gf-change-build keeps the held question line and names the failed check in its final report, rather than asking mid-run.
    by: agent
    why: A silent refusal looks like a lost answer to the person.
    rejected: []
  - id: D8
    question: How is a decision from a relayed answer recorded?
    answer: As by user, with its why carrying the relay's source link, so a reader can tell it came through another thread; in gf-change-build the held-answer row and any decision it changes carry the source link too.
    by: agent
    why: The decision is still the person's; the link lets the build and a reviewer check it.
    rejected: [record it as by agent]
  - id: D10
    question: Must the link name the message or may it name the thread?
    answer: It must name the message, giving the thread URL together with the message's id. A thread link alone does not count.
    by: agent
    why: A thread link leaves the receiver to guess which message the words came from.
    rejected: [a thread link with a search for the quote]
  - id: D11
    question: Which other messages the skills act on stay typed?
    answer: Telling gf-change-build to ship with questions open, starting a build held at approval, and every yes gf-change-merge asks for, such as a conflict resolution's needs or reusing or starting over a kept merge commit, stay typed. Asking for a separate build thread is a planning answer a relay may carry.
    by: agent
    why: Each starts or lands work the way an approval does, so D4's line puts it with the approvals; a build-thread request only says where the build runs.
    rejected: [let a relay start a held build]
  - id: D12
    question: Does a valid relayed answer to a held question make a merge yes named at approval lapse?
    answer: Yes. It counts as the person answering a held question, so the yes lapses as it does for a typed answer.
    by: agent
    why: Keeps the lapse rules unchanged (N1); otherwise a merge could run on a yes given before the answer.
    rejected: []
  - id: D13
    question: Which source messages may a relay link to?
    answer: Only a message the person typed in that thread. A message that is itself a relay, a brief, or a plugin or event message is refused; in Amp, a typed message has origin human and the person as its sender. When the author record cannot tell a typed message from one an agent delivered, the relay is refused.
    by: agent
    why: Otherwise a chain of relays passes the author check with words the person never typed (A1).
    rejected: [accept a linked relay]
  - id: D14
    question: How does a relayed numbered answer tie to the right question?
    answer: The relay also links the message that showed the person the numbered questions, and the receiving thread checks that each answered number names the same question in its own round, unchanged since; otherwise that answer does not count.
    by: agent
    why: Found by the builder check; "Q3 yes" typed against another thread's list could settle the wrong one-way-door question.
    rejected: [trust the numbering]
  - id: D15
    question: Can the relay itself arrive as a brief, such as a create_thread prompt?
    answer: Yes. Any message may carry a relay; validity rests on the linked source message. Briefs still cannot carry the typed-only messages of D4 and D11.
    by: agent
    why: A coordinator relays exactly that way, and the source check is what keeps it safe.
    rejected: [only send_thread_message carries a relay]
  - id: D16
    question: What happens when a source message mixes planning answers with a typed-only message, such as "Q1 yes, write it, approve and merge"?
    answer: The planning parts count and the typed-only parts do not; the receiving thread names what did not count and asks the person to type it there.
    by: agent
    why: Dropping the whole message loses good answers, and applying it silently lets the person believe they approved.
    rejected: [refuse the whole relay]
  - id: D17
    question: Does a relayed "decide Q4 yourself" count?
    answer: Yes for named questions, which are then by agent decisions; a relayed "decide the rest" or "decide everything" is "don't ask me anything" and stays typed.
    by: agent
    why: Delegating one question is a planning answer; skipping the round is what D4 keeps typed.
    rejected: []
  - id: D18
    question: What about an old or replayed relay?
    answer: The source message must come after the round that asked the question it answers, and the question must be unchanged since; a source message already applied is not applied again.
    by: agent
    why: Found by the builder check; a stale "Q3 yes" could settle a question that changed, and a replay could send a change back twice.
    rejected: []
  - id: D19
    question: When a source message mixes planning answers with a message that stays typed, does the requirement say the skill asks the person to type the rest?
    answer: Yes. The skill names the parts that did not count and asks the person to type them in the receiving thread.
    by: agent
    why: "Found while building: D16 already decides this, and gf-change-write asks for the typed parts, but the requirement only said the skill names them."
    rejected: []
  - id: D20
    question: When a relay carries a message that stays typed, what does the skill tell the person?
    answer: It says the relayed message did not count because it stays typed, and asks the person to type it in the thread that acts on it. gf-change-build says this in its final report.
    by: agent
    why: "Found while building: gf-change-write, gf-change-build, gf-change-land and gf-change-merge already tell the person this, but the requirement only said each of these messages needs a typed message. D4 and D11 do not say what the person is told, so this tightens the requirement where it was silent."
    rejected: []
  - id: D21
    question: How is a decision recorded when a relay asks the agent to decide named questions?
    answer: "As by agent. Every other decision taken from a relayed answer stays by user, with the relay's source link in its why."
    by: agent
    why: "Found while building: D17 makes a relayed \"decide Q4 yourself\" a by agent decision, and gf-change-write records it that way, but the requirement said every decision taken from a relayed answer is by user."
    rejected: []
  - id: D22
    question: Does the person's answer to a dialog count as their own approval?
    answer: Yes. The person's answer to a dialog that the thread doing the work raises, such as an ask_user_choice question, counts as their own approval of the change, also when another thread shows them that dialog through get_thread_status with relay_dialogs. A relayed message still does not approve. The rule covers approving and re-approving a change only; merge yeses, --local and the other typed-only messages stay typed.
    by: user
    why: "Accepted recommendation, answered by tbrewer in this thread's dialog on 2026-12-29: the person answers the dialog themselves, so it is their own answer, not a relay."
    rejected: [count dialog answers for merge yeses too, keep approval typed only]
  - id: D23
    question: Does the durable rule that only a typed approval makes the approving move change with D22?
    answer: Yes. The change modifies it so the person's answer approving the change in a dialog the approving thread raised also makes the move, also when another thread shows the dialog through relay_dialogs, and a refused move waits for a new approval, typed or given in that thread's dialog. The rest of its text stays as it is.
    by: user
    why: "Accepted recommendation, answered by tbrewer in this thread's dialog on 2026-12-29: otherwise the durable spec contradicts D22."
    rejected: [leave the durable requirement as it is]
  - id: D24
    question: Does the durable local-mode requirement change with D22?
    answer: Yes. The change modifies it so the person's answer approving the change in a dialog the thread raised, also shown through relay_dialogs, counts as the local-mode approval and re-approval. Choosing --local itself stays typed, and the rest of its text stays as it is.
    by: user
    why: "Accepted recommendation, answered by tbrewer in this thread's dialog on 2026-12-29: gf-change-build's local mode already counts a dialog answer, so the durable spec must say so."
    rejected: [keep local-mode approval typed]
left_to_builder:
  - Wording and placement of each skill's new text, as long as each rule sits in the skill that acts on it and merges with edits other changes landed in the same skills.
  - How the receiving thread compares the quoted words with the message, as long as a changed, added or missing word fails the check and whitespace, quote style and Markdown emphasis do not.
  - Where the relay's source link sits in a decision's why and a held-answer row, as long as both carry it.
  - When the change adds or changes errors a person reads, their wording is the builder's, with the bar that each error names the input or state at fault and what to do next.
  - How each requirement is tested is the builder's, with the bar that breaking the behavior of any Must scenario fails an automated test.
---

## Why

tbrewer answers planning questions in a coordinator thread and asks it to pass them on. Today the planning thread refuses them: T-67fc4b0b-7325-458f-876b-21f23c3b19e7 would not take answers he had told the coordinator to send, so he had to retype them.

## Context

gf-change-write refuses relayed messages in several places: "write it" (rules), "don't ask me anything" (rules), the approving move (section 5), and choosing local mode. Its decision rule only says "the user said it", which agents read as refusing relayed planning answers. gf-change-build refuses a relayed approval in local mode and on its re-approval path. gf-change-land takes review answers and the merge yes only from a message the person types in the thread, and gf-change-merge follows gf-change-land. agents_guide.md has no such rule. tests/agents.rs pins the approval wording.

read_thread, a tool of Amp threads, shows each message's author record: a message the person typed has origin `human` and a sender naming them, while one another thread delivered with send_thread_message has origin `executor_thread` and the sending thread's id. Each message has an id such as `M-035LUELwS4oCH8EVd5Z7od`; there is no per-message URL.

## Approaches

Skill text only: each skill that takes an answer accepts a valid relay by the same checks and says which answers stay typed. A server or plugin check of relays was set aside: the receiving thread can already read the source message with read_thread.
