---
format: qa-scenarios/2
source: intent
change: "sync-several-feature-dirs"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Two directories sync as one index in --dir order"
    priority: must
    covers:
      - capability: "feature-index"
        requirement: "Feature commands find one features directory"
        scenario: "Two directories"
      - capability: "feature-index"
        requirement: "features sync uploads the files with paths"
        scenario: "Directory order"
      - capability: "feature-index"
        requirement: "features sync prints the new index version"
        scenario: "JSON output for two directories"
  - id: 2
    name: "An id shared across directories fails with both files named"
    priority: must
    covers:
      - capability: "feature-index"
        requirement: "The directory needs distinct ids and some paths"
        scenario: "Shared id across directories"
      - capability: "feature-index"
        requirement: "features validate prints a summary"
        implied: true
  - id: 3
    name: "One directory behaves as before"
    priority: must
    covers:
      - capability: "feature-index"
        requirement: "Feature commands find one features directory"
        scenario: "Two skills"
      - capability: "feature-index"
        requirement: "features sync prints the new index version"
        scenario: "JSON output"
  - id: 4
    name: "The same directory twice is read once"
    priority: should
    covers:
      - capability: "feature-index"
        requirement: "Feature commands find one features directory"
        scenario: "Same directory twice"
---

# QA: sync-several-feature-dirs

Run the CLI against a mock or test GoodFlows server that records request bodies, in a scratch git checkout with `.claude/skills/verify-goodbase/features/members.md` (front matter `paths: [lib/members/**]`) and `app/apps/shop/verify/orders.md` (front matter `paths: [lib/orders/**]`).

## Scenarios

### 1. Two directories sync as one index in --dir order (Must)

1. Run `goodflows features sync --json --dir app/apps/shop/verify --dir .claude/skills/verify-goodbase/features`.
   - Expect: exit code 0, one `POST feature-index` whose `features` lists `orders` then `members`, and an event whose `dirs` lists both directories in that order and that has no `dir` key.

### 2. An id shared across directories fails with both files named (Must)

1. Add `app/apps/shop/verify/members.md` with front matter `paths: [lib/shop/members/**]`.
2. Run `goodflows features validate --json --dir .claude/skills/verify-goodbase/features --dir app/apps/shop/verify`.
   - Expect: exit code 1 and one directory error naming the upstream `members.md` then the product `members.md`.
3. Run `goodflows features sync` with the same two `--dir` values.
   - Expect: exit code 1, the same error on stderr, and no request reaches the server.

### 3. One directory behaves as before (Must)

1. Remove the product `members.md`, then run `goodflows features sync --json` with no `--dir`, with only `.claude/skills/verify-goodbase/features` present as a verify skill.
   - Expect: exit code 0, the body holds only `members`, and the event has `dir` as a string and `dirs` as a one-entry list.
2. Add `.agents/skills/verify-web/features/` and run `goodflows features sync` with no `--dir`.
   - Expect: exit code 1 with a message starting `found several feature directories`, and no request.

### 4. The same directory twice is read once (Should)

1. Run `goodflows features validate --dir app/apps/shop/verify --dir app/apps/shop/verify`.
   - Expect: exit code 0 and no shared-id error.
