---
format: qa-scenarios/2
source: intent
change: "add-review-carry-to-policy-schema"
specs: 901802402ec8465a5f323f9fc556ff051ddf6b88
review: null
scenarios:
  - id: 1
    name: "The schema shows review.carry and coverage.ignore_paths and its template is accepted by the server"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "schema show prints what an agent needs to write the file"
        implied: true
  - id: 2
    name: "The value the schema refuses is the one the server refuses"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "schema show prints what an agent needs to write the file"
        implied: true
---

# QA: add-review-carry-to-policy-schema

Run these with this checkout's `goodflows` and an isolated GoodFlows Web server at goodflows_web main, launched by verify-goodflows-cli.

## Scenarios

### 1. The schema shows review.carry and coverage.ignore_paths and its template is accepted by the server (Must)

1. Run `goodflows schema show review-policy/1 --json`.
   - Expect: exit 0; the template has a `[review]` section with `carry = "identical_diff"` and a `coverage.ignore_paths` equal to the server's version 0 list, and the field rules name `review.carry` with both values, what each carries and the default, and `coverage.ignore_paths`.
2. Save the template with `carry = "unchanged_items"` and run `goodflows policy set` with it.
   - Expect: exit 0, and `goodflows policy get --effective --json` shows `review.carry` `unchanged_items` and the template's `coverage.ignore_paths`.

### 2. The value the schema refuses is the one the server refuses (Must)

1. Set `carry = "always"` in the template and run `goodflows policy set`.
   - Expect: exit 1, and the error names `policy.review.carry` with `must be identical_diff or unchanged_items`, the text the field rules print.
