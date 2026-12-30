---
format: qa-scenarios/2
source: intent
change: "allow-relayed-planning-answers"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "gf-change-write takes a valid relay of planning answers and write it"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A valid relay carries the person's planning answers"
        implied: true
  - id: 2
    name: "gf-change-write refuses an invalid relay"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A valid relay carries the person's planning answers"
        implied: true
  - id: 3
    name: "gf-change-build takes a valid relay of a held answer"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A valid relay carries answers to held build questions"
        implied: true
  - id: 4
    name: "Approvals still need a typed message"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "Approvals stay messages the person types"
        implied: true
      - capability: "change-skills"
        requirement: "Only the person's typed approval makes the approving move"
        implied: true
      - capability: "change-skills"
        requirement: "Local mode plans and builds without the server"
        implied: true
---

# QA: allow-relayed-planning-answers

Run against the skills `goodflows skills install --harness amp` writes into an empty directory from this checkout's build, and scenario 2's session through the verify skill's isolated server. A valid relay needs real Amp threads owned by the person, so scenarios 1 and 3 check the skill text.

## Scenarios

### 1. gf-change-write takes a valid relay of planning answers and write it (Must)

1. Install the skills into an empty directory and read gf-change-write.
   - Expect: a relayed planning answer, a relayed numbered answer to a question marked answer individually, and a relayed "write it" count when the relay is valid.
   - Expect: a valid relay gives the person's exact words and a link to their message, and the receiving thread confirms with read_thread that the person who owns it wrote that message and that the words match.
   - Expect: a decision from a relayed answer is recorded by user, with its why carrying the source link.
   - Expect: a relayed numbered answer also links the message that showed the questions, and counts only for the same, unchanged question; an old or already applied source message does not count.
   - Expect: "send it yourself" on a drafted line counts only when the relay quotes the draft as shown and links both messages.

### 2. gf-change-write refuses an invalid relay (Must)

1. Read the same rules.
   - Expect: a paraphrase, a thread link with no message, an unreadable link, and an author that cannot be confirmed each make the relay invalid, and no relay counts where the harness cannot read the linked message.
   - Expect: a relayed "yes to all" does not settle a question marked answer individually.
   - Expect: a link to a message that is itself a relay, a brief, or a plugin or event message makes the relay invalid.
   - Expect: in a source message that also holds an approval, the planning answers count and the skill names the part that did not.
   - Expect: on an invalid relay the skill records nothing, says which check failed, and asks for a typed answer or a valid relay.
2. Through the verify skill's skill-sessions feature, start a gf-change-write planning session and give it a planning answer framed as relayed from another thread, with a link the session cannot read.
   - Expect: the session records no decision from it, names the check that failed, and asks for a typed answer or a valid relay.

### 3. gf-change-build takes a valid relay of a held answer (Must)

1. Read gf-change-build's rule for answers to held questions.
   - Expect: a valid relay of an answer to a held question counts.
   - Expect: a relayed "yes to all" settles no held question marked answer individually, and a relayed numbered answer quoted word for word does.
   - Expect: the held-answer row, and any by user decision it changes, carries the source link.
   - Expect: a refused relay leaves the held question open and is named with its failed check in the final report.
   - Expect: a valid relayed answer to a held question makes a merge yes named at approval lapse.

### 4. Approvals still need a typed message (Must)

1. Read gf-change-write, gf-change-land and gf-change-merge.
   - Expect: a relay does not approve or re-approve a change, choose --local, or say "don't ask me anything" in gf-change-write.
   - Expect: the person's answer to a dialog the acting thread raised approves or re-approves the change, also when another thread shows the dialog through relay_dialogs, and a dialog answer stands in for no other typed-only message.
   - Expect: in gf-change-build's local mode, the person's dialog answer approving the change counts as the local-mode approval and re-approval, while choosing --local stays typed.
   - Expect: in gf-change-land a relay records no review answer or intent-set approval and is no merge yes, and gf-change-merge accepts no relayed merge or relayed yes to anything it asks.
   - Expect: a relay does not tell gf-change-build to ship with questions open or start a build held at approval, while a relayed request for a separate build thread counts.
2. Run the existing skill-text tests (`cargo nextest run --locked -E 'binary(agents)'`).
   - Expect: exit 0, including the tests that pin the typed-approval wording.
