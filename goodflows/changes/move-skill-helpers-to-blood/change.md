---
format: goodflows-change/2
id: move-skill-helpers-to-blood
size: project
door: one_way
capabilities: [change-skills, production-risk-review]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-bb216feb-b97d-40e1-9d81-a7179f4f0068"]
goals:
  - {id: G1, text: "Run bundled skills without Python and fix all six audited failures in Blood."}
non_goals:
  - {id: N1, text: "Removing Python from development, tests or projects that choose it for their controls."}
anti_goals:
  - {id: A1, text: "Losing review evidence or changing verification report formats during upgrade."}
decisions:
  - id: D1
    question: Who owns skill behavior?
    answer: Blood owns deterministic work for review, build rounds, verification and policy replay. Skills coordinate agents and human decisions.
    by: user
    why: "Accepted recommendation: migrate all four helpers and fix the bugs there so downstream users need no Python."
    rejected: [Patch Python first]
  - id: D2
    question: How do the skills call the binary?
    answer: Use a private versioned JSON interface. Keep public commands and server contracts unchanged.
    by: agent
    why: The binary ships the matching bundle. Public commands would freeze internal coordination details.
    rejected: [Public commands per helper]
  - id: D3
    question: What survives an upgrade?
    answer: Keep completed reports and delivery state. Restart unverifiable work without deleting old proof. Retire only known unmodified helpers.
    by: agent
    why: Legacy checkpoints omit staged content. Discarding the ledger could repeat writes.
    rejected: [Trust every checkpoint, Reset all state]
  - id: D4
    question: Where do verification callbacks run?
    answer: The harness drives and cleans up project controls. Blood decides reuse before observation and grades sanitized observations afterward.
    by: agent
    why: Project tools vary and verification packets should never authorize code execution.
    rejected: [Execute arbitrary callbacks in the CLI]
left_to_builder:
  - Choose private command names, fields and operations. Update bundled callers and runnable examples together.
  - Choose error wording. Name the faulty input or state and the next safe action without echoing sensitive values.
  - Choose tests so breaking any Must scenario fails an automated test. Retain existing behavioral coverage through the new interface.
---

## Why

Reviewing a project with a workflow in app fails before anyone sees the diff. Users also need Python to run skills distributed with a native binary.

## Context

Review checks workflow paths in an empty directory. Build recovery disagrees with the CLI about restricted reads. Verification misses staged edits, replay loses rename details, and review can hide invalid records or abort on a bad reply.

## Approaches

A line-for-line port would carry over two conflicting recovery rules. Share the existing layer reader, validators and transport instead so ordinary CLI calls and skills agree.
