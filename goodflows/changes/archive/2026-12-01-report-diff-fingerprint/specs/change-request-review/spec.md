## MODIFIED Requirements

### Requirement: Each item to answer gets its own section
Refs: G2, D4
The Markdown SHALL print `## Items to answer (<count>)`, even when the count is 0, then for each item a `### <kind>: <message>` heading and `- id: `<id>``. When the item already has an answer at the head, it SHALL add `- answered: <answer>`, followed by ` (<note>)` when the answer has a note, then, when the answer has a `carried_from` object, ``; carried from head `<12-char carried_from.head>`, first answered <carried_from.answered_at>``.

#### Scenario: An open question
- **WHEN** the packet has one item with id `question:9c1b`, kind `question`, message `Open question q1` and `answer` null
- **THEN** the Markdown has `## Items to answer (1)`, `### question: Open question q1` and ``- id: `question:9c1b` `` and no `- answered:` line

#### Scenario: An answered item
- **WHEN** an item's `answer` is `{"answer": "request_change", "note": "Add a test"}`
- **THEN** its section has `- answered: request_change (Add a test)`

#### Scenario: A carried answer
- **WHEN** an item's `answer` is `choose` with `carried_from` `{"head": "cccccccccccccccccccccccccccccccccccccccc", "answered_at": "2026-11-30T10:00:00Z"}`
- **THEN** its section has ``- answered: choose; carried from head `cccccccccccc`, first answered 2026-11-30T10:00:00Z``
