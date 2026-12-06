---
format: goodflows-change/1
id: add-review-carry-to-policy-schema
status: approved
size: small
door: two_way
capabilities: [file-schemas]
depends_on: []
goals:
  - {id: G1, text: "goodflows schema show review-policy/1 lists every section and key the deployed server accepts, including review.carry and coverage.ignore_paths"}
non_goals:
  - {id: N1, text: "Changing how the server carries review answers"}
anti_goals:
  - {id: A1, text: "A review-policy/1 template or field rule that the server would refuse, or that names a value the server does not accept"}
decisions:
  - id: D1
    question: What does the schema say about review.carry?
    answer: "The template gains a [review] section with carry = \"identical_diff\" (version 0). The field rules name review as a section, and say carry is identical_diff or unchanged_items, what each carries (identical_diff: answers carry only to a head with an identical diff or one whose later commits touch only goodflows docs and ignored paths; unchanged_items: also to a new head where the item did not change), that it defaults to identical_diff, and that any other value is refused on policy.review.carry with must be identical_diff or unchanged_items"
    by: agent
    why: "From the coordinator's brief for tbrewer, matched to goodflows_web main: Document @carry_modes, carry_errors/2, and review-policy spec \"review.carry chooses how review answers carry\""
    rejected: []
  - id: D3
    question: The server also accepts coverage.ignore_paths, which the schema omits. Does this change add it?
    answer: "Yes. The template's [coverage] gains ignore_paths with version 0's list [\"**/*.md\", \"**/*.txt\", \"**/*.toml\", \"**/*.yaml\", \"**/*.yml\", \"**/*.ini\", \"**/*.cfg\", \"**/*.conf\", \"goodflows/changes/**\"], and the field rules say it holds up to 100 globs, under the same rules as evidence.ignore_paths, of files left out of the feature mapping only"
    by: user
    why: "Accepted recommendation: Found by the builder check: goodflows_web main's review-policy spec lists coverage.ignore_paths among the fixed keys with that version 0 value, and the schema's rule that an omitted key takes the template's value would otherwise tell agents coverage ignores nothing extra"
    rejected: [a separate change]
  - id: D2
    question: "The CLI has no local review-policy validator: policy set parses TOML and the server checks it. Does this change add one?"
    answer: "No. This change only fixes the schema; a local validator that matches every server rule (globs, TTLs, limits, unknown keys) is a separate change if wanted"
    by: user
    why: "Accepted recommendation: The brief asked for the validator too, but none exists; building one is new public behavior well beyond the review section"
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

`src/schema.rs` builds the review-policy/1 template and field rules by hand. `goodflows policy set` sends the TOML to the server, which is the only validator. TOML has no null, so the server's null refusal cannot be reached through `policy set`.
