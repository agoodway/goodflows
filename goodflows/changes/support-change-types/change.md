---
format: goodflows-change/2
id: support-change-types
size: project
door: one_way
capabilities: [change-validation, stored-changes, goodflows-changes, change-skills, change-merge]
depends_on: []
goals:
  - {id: G1, text: "Bug fixes and simpler changes go through goodflows with less ceremony than a feature"}
  - {id: G2, text: "A change says what kind of work it is, and that decides what it must contain and prove"}
non_goals:
  - {id: N1, text: "Review policy settings that differ by type; a later change adds them"}
  - {id: N2, text: "The other Conventional Commits types, a breaking marker, and filtering change list by type"}
  - {id: N3, text: "The server and the dashboard, which add-change-types in goodflows_web covers"}
anti_goals:
  - {id: A1, text: "A smaller type used to skip proof the work needs"}
links:
  threads: ["https://ampcode.com/threads/T-8e29ac23-1dcd-4cd5-9c70-171d73179f78"]
decisions:
  - id: D1
    question: Which types can a change have?
    answer: feature, fix and chore.
    by: user
    why: "tbrewer looked at the Conventional Commits types and chose \"lets just do original three\"."
    rejected: [the Conventional Commits list]
  - id: D2
    question: Where does the type live, and what does a missing or unknown one mean?
    answer: In an optional type key of change.md, still goodflows-change/2. A missing key means feature, and any other value is an error. Templates leave the key out of a feature.
    by: agent
    why: The server's change decides the same. Leaving it out of features keeps them readable by goodflows 0.18.0 and older, which refuse the key.
    rejected: [a new format version, always write the key]
  - id: D3
    question: What must a fix and a chore contain?
    answer: A fix has qa-scenarios.md with at least one Must scenario and an optional spec delta. A chore has only change.md, with door two_way.
    by: agent
    why: The offline checks must agree with the server, or --local would pass changes the server refuses.
    rejected: [leave type rules to the server]
  - id: D4
    question: How do the commands take and show the type?
    answer: change new takes --type and sends it only when given. change list and change show print it, and both work against a server that reports none. The JSON events of change new and change show call it change_type.
    by: agent
    why: Without --type the command keeps working against today's server. The events already use type for their own name.
    rejected: [always send the type]
  - id: D5
    question: Who picks the type?
    answer: gf-change-write proposes one with its reason, and the person can name another.
    by: agent
    why: The type sets how much planning follows, so it comes first. The person who approves is the check on it.
    rejected: [ask with no recommendation, let the agent choose silently]
  - id: D6
    question: How is a fix planned?
    answer: From a reproduction. The skill reproduces the bug first and asks only what that leaves unclear. A bug it cannot reproduce is not planned as a fix.
    by: agent
    why: Most planning questions about a bug are facts the code can answer.
    rejected: [the full rounds a feature gets, a fix that no scenario saw fail]
  - id: D7
    question: How is a chore planned?
    answer: With one confirmation of why and scope, which also tells the skill to write it. The builder and over-spec checks are skipped, and the approval before the build stays.
    by: agent
    why: The change has no requirements for those two checks to read. The approval is where the person can see that chore is the wrong type.
    rejected: [no approval, the full set of checks]
  - id: D8
    question: How does a build prove a fix?
    answer: It runs the scenarios that reproduce the bug on the unchanged code, stops unless each fails as described, and records the failure and the later pass in verification.md. No answer waives this.
    by: agent
    why: A scenario that already passes proves nothing about the fix. The server cannot check this, so the record lets a reviewer do it.
    rejected: [trust the automated test alone, warn and go on]
  - id: D9
    question: What proves a chore?
    answer: The full check gate, the production-risk review, and a review of the diff against its scope. No verify skill is needed.
    by: agent
    why: There is no behavior to drive, and the project's policy can still require CI.
    rejected: [require a diff scenario set]
  - id: D10
    question: What if a chore turns out to change behavior?
    answer: The build stops and asks the person to take the behavior out or change the type, which needs new planning and a new approval. Telling the build to ship anyway does not count. An archived chore keeps its type, so the behavior goes into a new change.
    by: agent
    why: The person approved work that changes nothing users notice.
    rejected: [the build changes the type itself, note it in the claims]
left_to_builder:
  - Wording and placement of the skills' new text, as long as each rule sits in the skill that acts on it and merges with edits other changes landed there, such as `allow-relayed-planning-answers`.
  - The prose headings of the fix and chore templates, as long as a fix prompts for the symptom, the cause and the expected behavior.
  - The verify skill's session helpers for scenarios 3 to 7, as long as the scratch app has something runnable with a real bug, and a scenario's result comes from running it instead of from a list of ids to fail.
  - How change list and change show print the type and a type the server does not report.
  - The validity cases the offline checks are tested with, as long as they include a byte-identical copy of the shared cases add-change-types in goodflows_web wrote.
  - The wording of new errors, with the bar that each names the file, the type and the rule at fault and what to do next.
  - How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test.
---

## Why

Changes were first designed as feature specs. A bug fix or a small chore has to go through the same planning rounds, spec deltas and checks, so people skip the change process for that work.

## Context

`change validate --local` refuses `type` as an unknown field and requires `qa-scenarios.md`. `change new` writes both templates for every change. The gf-* skills plan and build every change the same way. gf-change-build reproduces a bug before the fix only when a scenario cites a screenshot of it.

The server half is `add-change-types` in goodflows_web. It must be deployed before a goodflows release that has this change, because an older server refuses a create with `type` and marks a pushed fix or chore invalid. Build `add-change-types` first, because this change copies the shared validity cases it writes.

## Approaches

- Typed changes, picked. The type sets the planning, the files and the proof, and one set of skills handles all three.
- A separate skill for small work. Each would be shorter, but approval, archiving and merging would then exist twice.
- Lighter checks in the server only. The skills would still run the long path, which is where most of the ceremony is.
