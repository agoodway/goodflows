---
format: qa-scenarios/2
source: intent
change: "move-skill-helpers-to-blood"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Install and upgrade without Python"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Run bundled operations without Python", implied: true}
      - {capability: "change-skills", requirement: "Retire obsolete helpers safely", implied: true}
  - id: 2
    name: "Read base preferences without a workflow directory"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Resolve preferences without planning jobs", implied: true}
  - id: 3
    name: "Distinguish incomplete records from generated reviews"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Exclude only valid generated reviews", implied: true}
  - id: 4
    name: "Retry only the bad reviewer"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Recover from malformed replies", implied: true}
  - id: 5
    name: "Hold and reconcile an uncertain review"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Coordinate build rounds in Blood", implied: true}
      - {capability: "change-skills", requirement: "Require conclusive upload recovery", implied: true}
  - id: 6
    name: "Resume only with the same staged input"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Grade observations outside project execution", implied: true}
      - {capability: "change-skills", requirement: "Bind verification to staged content", implied: true}
  - id: 7
    name: "Show the old path that changed coverage"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Explain policy replay across renames", implied: true}
---

# QA: move-skill-helpers-to-blood

Use the built binary and installed examples in disposable Git repositories with Git and no Python on the child PATH. Supply synthetic reviewer replies and a recording loopback server with disposable credentials only.

## Scenarios

### 1. Install and upgrade without Python (Must)

1. Run `goodflows skills install --harness amp` in a fresh checkout.
   - Expect: No bundled Python files or instructions invoking the retired scripts. The installed examples drive all four operations in the following scenarios.
2. Run `goodflows skills update` over a previous install with one edited helper, one linked helper, two original helpers and a custom driver.
   - Expect: Only the originals disappear. The edited and linked files are reported and the driver remains intact.
3. Request publication using the installed build example with an unsupported protocol version.
   - Expect: Exit 2, one JSON error with update guidance, no ledger change or request.

### 2. Read base preferences without a workflow directory (Must)

1. Commit model A in code_review and a ci workflow with settings.workdir set to app and a job that writes a marker. On a branch change the model to B and remove app. Request a review snapshot against the base.
   - Expect: Exit 0, model A and no marker. Ordinary config show still rejects the missing directory.
2. Snapshot an edit against a preferences-only base with an invalid review provider.
   - Expect: The reviewer rejects the provider and saves no review.

### 3. Distinguish incomplete records from generated reviews (Must)

1. Review a tracked edit to completion with synthetic clean replies. Snapshot again alongside an untracked UUID JSON file in .goodflows/reviews containing only matching review_id, format code-review/1 and reviewer.name gf-review.
   - Expect: The tracked edit and incomplete file appear. The completed record passes `goodflows cr validate` and stays outside the snapshot.

### 4. Retry only the bad reviewer (Must)

1. Dispatch correctness and Fresh Eyes with a spare eligible model. Return valid Fresh Eyes coverage and a correctness reply with null paths. Repeat independently with null cleanup and otherwise valid coverage.
   - Expect: Only correctness retries on another model. Fresh Eyes retains credit and no candidate from the bad reply survives.
2. Return a valid candidate on retry and malformed verdicts on every refutation route.
   - Expect: Exhaustion identifies incomplete work and creates no report file.

### 5. Hold and reconcile an uncertain review (Must)

1. Resume a trusted legacy ledger with an uncertain review for a linked draft and a clean final round. Request publication with an unresolved nonexempt question.
   - Expect: The hold prevents uploads.
2. Clear the hold and simulate a member 404 followed by a list containing a different ID with null reviewer and poster.
   - Expect: No POST. The original ID stays uncertain with a next step.
3. Resume in a new invocation with the same 404 and an unredacted empty list, then return a matching success and resume again.
   - Expect: Exactly one POST of the original bytes to the original draft. The confirmed entry never posts again.

### 6. Resume only with the same staged input (Must)

1. Stage content one, overwrite it on disk with disk, and record a successful blue observation for a one-scenario set expecting blue. Close and resume with verified prerequisites.
   - Expect: The intact success is reusable without observation. A concurrent second owner cannot write.
2. Close, stage content two and restore disk without changing HEAD, status flags, scope or environment. Resume and supply red.
   - Expect: A fresh attempt requires observation. Final notes fail the scenario with red evidence, pass `goodflows cr validate` and leave prior proof untouched.

### 7. Show the old path that changed coverage (Must)

1. Commit a pure rename from docs/guide.md to README.md. Replay the latest landing with only README.md ignored and a path rule for docs/**.
   - Expect: One changed file, zero changed lines, the path rule fires and the version-zero-only coverage explanation lists both names.
2. Add docs/** to the ignore list and replay again.
   - Expect: The rename now qualifies for earlier evidence. Neither replay contacts a server.
