---
format: goodflows-change/1
id: hold-push-for-held-questions
status: approved
size: small
door: two_way
capabilities: [goodflows-changes]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-01a24061-8123-742e-8051-4746150d0c7c"]
goals:
  - {id: G1, text: "A person's answers to the build's own questions land in the same push as the rest of the build, so their review answers are not reset by a push that only applies those answers"}
non_goals:
  - {id: N1, text: "How goodflows_web carries answers across heads"}
  - {id: N2, text: "Recording a person's answers to review items or scenario sets, which gf-change-land does without a new head"}
anti_goals:
  - {id: A1, text: "A push whose code or spec a person's open answer would still change"}
  - {id: A2, text: "A build that cannot ship at all because a check could not run"}
decisions:
  - id: D1
    question: Which held lines keep gf-change-build from pushing?
    answer: "Only question lines. not_verified lines still ship, and verdict lines come from a push, so they cannot hold one."
    by: user
    why: "Accepted recommendation: a question's answer changes the code or spec and so makes a new head; a check that could not run does not."
    rejected: [hold on not_verified lines too]
  - id: D2
    question: Does the hold cover only the first push?
    answer: "No. Every push the run would make, the first ship and each verdict-loop ship, waits while a question line is open."
    by: user
    why: "Accepted recommendation: a question the verdict loop adds after the first push resets answers the same way when it is answered in a later push."
    rejected: [hold only the first push]
  - id: D3
    question: What happens when the person says to ship with questions open?
    answer: "The run ships as it does today, keeping the question lines in held.md and in verification.md's open list."
    by: user
    why: "Accepted recommendation: the person may want the verdict and review packet before answering, and they chose that cost."
    rejected: [never ship with an open question]
  - id: D4
    question: How does a run that held its push take the person's answers?
    answer: "A run that held records in its step log that it held. The next run applies every answer the person gave through the fix step, removes those question lines, then runs verify, fix and close again, archiving when nothing is open, and ships once. A question with no answer yet holds again."
    by: agent
    why: "One fix round for all answers gives one new head. A partial set of answers still applies; the push waits again only while a question stays open."
    rejected: [ship after each answer]
  - id: D5
    question: What does the hold stop in the verdict loop, a new head or the whole ship step?
    answer: "The whole ship step: no push, no uploads and no claims while a question line is open."
    by: agent
    why: "Found in review: uploads for a head an open answer will replace only grow a review packet the person would answer and then lose, which is anti-goal A1."
    rejected: [hold only rounds that push a new head]
  - id: D6
    question: How far does a ship-anyway instruction reach?
    answer: "The instruction is read from the request's prose, as --local is. It covers only the run that request starts, including its verdict loop, and only the questions open when it was given. A question added later, or a later run without the instruction, holds again."
    by: agent
    why: "Found in review: D3 left the scope open, and the narrowest reading gives the person the fewest surprise heads."
    rejected: [every later run of the change, every question including later ones]
  - id: D7
    question: What happens to the saved approved text when an answer sends the change back to proposed?
    answer: "The run discards it, so the bars check compares against the re-approved text and the person's approved edits never come back as questions."
    by: agent
    why: "Found in review: preflight keeps the first approved copy, so the bars check would report the person's own edit as the build's, and with this change that question would hold every push."
    rejected: [keep the first approved text]
  - id: D8
    question: Does a held run's final report offer gf-change-land?
    answer: "While a question line is open it asks the questions and does not offer to record review answers, since the held push would reset them."
    by: agent
    why: "Found in review: a held first push has no change request for gf-change-land, and review answers recorded before the held push are lost to the reset G1 targets."
    rejected: [offer gf-change-land as today, offer it with a warning]
  - id: D9
    question: What does "ships once" limit?
    answer: "The answers land in one pushed head. Ship's own second push for feature files, and later verdict-loop rounds for agent reasons with no question held, are not limited by it."
    by: agent
    why: "Found while checking: those pushes happen today without a person's answer and reset nothing the person answered after the answers' head."
    rejected: [one push for the rest of the run]
  - id: D10
    question: What happens when an answer to a question raised after archiving changes a requirement or a by user decision?
    answer: "The run edits goodflows/specs directly, as fixes after archiving already do, and the person's answer counts as the approval; the archived change.md is not reopened."
    by: agent
    why: "Found while checking: there is no unarchive, and the person who answered is the one who would approve."
    rejected: [unarchive the change]
  - id: D11
    question: Which question lines are exempt from the hold?
    answer: "Only a question raised from a scenario that fails on the server but passes locally. It ships, so the server can run it again. Every other question line holds, including a review suggestion to delete a test."
    by: user
    why: "Accepted recommendation (tbrewer, Q8): the server-only failure is the one question whose answer can only be checked by pushing again."
    rejected: [every question line holds, only questions whose answer changes code or spec hold]
  - id: D12
    question: May the change edit gf-change-land?
    answer: "Yes, one rule: when gf-change-build returns held, gf-change-land shows the held questions to the person instead of running gf-change-build again. Nothing else in gf-change-land changes."
    by: user
    why: "Accepted recommendation (tbrewer, Q9): gf-change-land reads only the server, so without this it would rerun a held build and never show the question."
    rejected: [keep the edit inside gf-change-build]
  - id: D13
    question: Does a held run's final report say where the held work is?
    answer: "Yes. It names close's commit and the branch, and says the commit and the build's reports exist only in this checkout until the answers ship, so the checkout must be kept."
    by: agent
    why: "Found while building: a held first push leaves close's commit and .goodflows/build/<id>/ only in the local checkout, so a discarded sandbox would lose the build before the person answers."
    rejected: [say only that nothing was pushed]
  - id: D14
    question: What does the run that sends the change back to proposed do after that?
    answer: "It writes the edit the answer names into the change, sets status proposed, discards the saved approved text, removes the answer's question line, and ends without verify, close or a push, saying the change waits on the person's approval. The run after the approval verifies, closes and pushes what changed since close's last commit."
    by: agent
    why: "Found while building: keeping the question line made every later run collect the same answer and send the change back again, so the push held forever, and verifying or closing a proposed change checks text the person has not approved."
    rejected: [keep the question line until the re-approval, go on to verify and close the proposed change]
left_to_builder:
  - "Where in the skill and its prompt files the hold is written, with the bar that the edit stays inside gf-change-build plus D12's one rule in gf-change-land, and does not rewrite text other in-flight edits to gf-change-build, gf-change-land or gf-change-merge touch."
  - "Wording of the final report's questions, with the bar that it says how to ship anyway."
  - "Which step saves the re-approved text after a discard, and how the step log marks a held run, with the bar that the bars check never compares against an approved text older than the latest approval."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test or a recorded verify run."
---

## Why

Review answers reset whenever a change request gets a new head. One cause is the build's own flow: gf-change-build ships with open questions in `held.md`, the person answers them, and applying those answers makes a new head that resets every review answer the person gave in between. Answering first and pushing once removes that reset.

## Context

`skills/gf-change-build/SKILL.md` collects what waits on a person in `.goodflows/build/<id>/held.md`, as `question`, `not_verified` and `verdict` lines. Close (step 6) archives only when nothing is held, and ship (step 7) runs either way: "When held lines keep the change from archiving, the run still ships the unarchived change, so the verdict and the review packet exist." The final report asks the questions. The person's answers are applied in the conversation, and a rerun resumes after the last logged step; when that is ship, it ships again first, without re-verifying or closing for the applied answers. Preflight saves `change-approved.md` for the bars check only when it does not exist yet, so after a re-approval the bars check still compares against the first approved text.

goodflows_web installs these skills from this repo with `goodflows skills update`. Other threads are editing gf-change-build, gf-change-land and gf-change-merge at the same time.

## Approaches

1. Hold the push while a `question` line is open. Picked: one push per round of answers. The person sees the questions before the review packet exists.
2. Keep shipping first and record answers after. Keeps the packet early, but every answer that changes code still makes a new head.
