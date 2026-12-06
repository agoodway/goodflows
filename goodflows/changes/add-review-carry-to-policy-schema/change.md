---
format: goodflows-change/1
id: add-review-carry-to-policy-schema
status: proposed
size: small
door: two_way
capabilities: [file-schemas]
depends_on: []
goals:
  - {id: G1, text: "goodflows schema show review-policy/1 lists every section and key the deployed server accepts, including review.carry"}
non_goals:
  - {id: N1, text: "Changing how the server carries review answers"}
anti_goals:
  - {id: A1, text: "A review-policy/1 template or field rule that the server would refuse, or that names a value the server does not accept"}
decisions:
  - id: D1
    question: What does the schema say about review.carry?
    answer: "The template gains a [review] section with carry = \"identical_diff\" (version 0). The field rules name review as a section, and say carry is identical_diff or unchanged_items, defaults to identical_diff, and that any other value or a null is refused on policy.review.carry with must be identical_diff or unchanged_items"
    by: agent
    why: "From the coordinator's brief for tbrewer, matched to goodflows_web main: Document @carry_modes, carry_errors/2, and review-policy spec \"review.carry chooses how review answers carry\""
    rejected: []
  - id: D2
    question: "The CLI has no local review-policy validator: policy set parses TOML and the server checks it. Does this change add one?"
    answer: "Recommend: no. This change only fixes the schema; a local validator that matches every server rule (globs, TTLs, limits, unknown keys) is a separate change if wanted. Open for tbrewer"
    by: agent
    why: "The brief asked for the validator too, but none exists; building one is new public behavior well beyond the review section"
    rejected: [add review.carry checking to a new local validator in this change]
left_to_builder:
  - "Wording of the review.carry field rule, as long as it names both values, the default and the refusal"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
links:
  threads: ["https://ampcode.com/threads/T-c79a1f76-045c-4d5c-9f36-f99c9bee581d"]
---

## Why

goodflows_web's policy v7 uses `[review] carry = "unchanged_items"` (server Fly v37), but CLI 0.15.0's `schema show review-policy/1` does not list `review`, so an agent writing a policy from the schema cannot know the section exists.

## Context

`src/schema.rs` builds the review-policy/1 template and field rules by hand. `goodflows policy set` sends the TOML to the server, which is the only validator. The server accepts `review.carry` as `identical_diff` or `unchanged_items`, default `identical_diff`, and refuses anything else, null included, with `must be identical_diff or unchanged_items` on `policy.review.carry`.

## Approaches

1. Update the schema text only (picked): matches the server today with no new command.
2. Also add a local validator: larger, a separate decision (D2).
