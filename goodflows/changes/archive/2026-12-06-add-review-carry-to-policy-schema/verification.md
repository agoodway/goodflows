---
format: goodflows-verification/1
change: add-review-carry-to-policy-schema
base: 15a032b6ef22168c87312521c376d86cfc3b5165
deltas:
  "file-schemas": 8fdb9a41647fef7ec3e7694fec6c790a4a28ea2db6ba765287280c9651bd74b7
files:
  "src/schema.rs": 1f52ae1257620b305588159b0089fb7b4b2b93cee62a6a4c731334db9bd34767
  "tests/schema.rs": 30730836edf08d7850c4491cb25302f95efa27aecd6d49d21966c2df5a888ab0
open: []
---

The spec check matched each clause of the modified requirement "schema show prints what an agent needs to write the file" to src/schema.rs. The template equals goodflows_web origin/main's version 0 document key for key, including `coverage.ignore_paths` and `[review] carry = "identical_diff"`. The field rules name every section and key the server accepts, and the review.carry rule quotes the server's refusal text exactly.

The drift check walked the diff from base 15a032b and found no behavior the delta does not state. The builder made no delta edits.

The bars check confirmed that change.md matches the approved copy, that decisions D1, D2 and D3 were followed, and that the goals, non-goals and anti-goals hold. It found that the two tests in tests/schema.rs fail if the template or the field rules break.

The QA check ran both Must scenarios against a fresh goodflows_web at origin/main 0457022, and both passed. The server accepted the template with carry = "unchanged_items" and stored it as version 1. It refused carry = "always" with HTTP 422 and the text `must be identical_diff or unchanged_items`.

The review check found no production risk. Servers older than the carry change refuse a `[review]` section, but the template marks every section optional and the deployed server accepts both keys.

No check reported not_verified.

The close gate passed fmt, clippy and doc. In the test job, `cargo nextest run --locked --workspace --no-fail-fast` ran 1046 tests: 1045 passed and 1 failed. The failure is tests/agents.rs::no_change_request_skill_asks_before_commit_push_open_or_ready. It is the known main breakage on base 15a032b, caused by a sentence in skills/gf-change-merge/SKILL.md that this change does not touch. Commit 19ba0fd fixes it on main separately.
