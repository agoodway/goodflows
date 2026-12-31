---
format: qa-scenarios/2
source: intent
change: "add-self-contained-review"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Review in a downstream checkout"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Distribute a self-contained production reviewer", implied: true}
      - {capability: "production-risk-review", requirement: "Select a standalone review scope", implied: true}
      - {capability: "production-risk-review", requirement: "Preserve each completed review locally", implied: true}
  - id: 2
    name: "Keep review instructions outside the diff"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Read trusted guidance for the reviewed paths", implied: true}
      - {capability: "production-risk-review", requirement: "Respect spending authority", implied: true}
  - id: 3
    name: "Reject a reviewer on the wrong checkout"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Bind all passes to one snapshot", implied: true}
      - {capability: "production-risk-review", requirement: "Keep reviewers isolated and read-only", implied: true}
  - id: 4
    name: "Choose independent models within budget"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Select eligible models and isolation", implied: true}
      - {capability: "production-risk-review", requirement: "Bound parallel work and fail over", implied: true}
  - id: 5
    name: "Separate fallback from incomplete review"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Select eligible models and isolation", implied: true}
      - {capability: "production-risk-review", requirement: "Distinguish incomplete work from review outcomes", implied: true}
  - id: 6
    name: "Scale by risk and account for every area"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Scale specialists without losing coverage", implied: true}
  - id: 7
    name: "Challenge candidates and calculate outcomes"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Challenge every substantive finding", implied: true}
      - {capability: "production-risk-review", requirement: "Explain the outcome and its limits", implied: true}
  - id: 8
    name: "Keep unsafe or oversized evidence local"
    priority: must
    covers:
      - {capability: "production-risk-review", requirement: "Distinguish incomplete work from review outcomes", implied: true}
      - {capability: "production-risk-review", requirement: "Preserve each completed review locally", implied: true}
  - id: 9
    name: "Run a local build without GoodStack"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Run production review in every build mode", implied: true}
      - {capability: "change-skills", requirement: "Review the final clean commit", implied: true}
  - id: 10
    name: "Preserve evidence across a late repair"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "An approved change authorizes the steps up to the verdict", implied: true}
      - {capability: "change-skills", requirement: "Route findings through existing repairs", implied: true}
      - {capability: "change-skills", requirement: "Review the final clean commit", implied: true}
      - {capability: "change-skills", requirement: "Submit all eligible rounds to the linked request", implied: true}
  - id: 11
    name: "Respect a hold and a failed upload"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "The skills stop on an older goodflows", implied: true}
      - {capability: "change-skills", requirement: "Submit all eligible rounds to the linked request", implied: true}
      - {capability: "change-skills", requirement: "Route findings through existing repairs", implied: true}
  - id: 12
    name: "Resume only with proof of unchanged inputs"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Resume only matching review work", implied: true}
---

# QA: add-self-contained-review

The verification agent follows the installed skills in disposable Git projects with the dependency installed. Use isolated Web and disposable keys only for connected builds. Script provider availability, billing, clocks and reviewer replies, never the coordinator's decisions. Capture sanitized dispatch and completion events, outcomes, Git state and CLI calls. Compare stored records through the isolated API. No external reviewer account or human action is needed.

## Scenarios

### 1. Review in a downstream checkout (Must)

1. Install and update skills for each supported harness in fresh directories. Leave an unrelated `gs-review` sentinel in one. In a project without config, source distribution, provider CLIs or global skills, make staged, unstaged and untracked edits on top of a branch commit. Run `/gf-review` and `/gf-review main`.
   - Expect: Each installation has a usable reviewer with its references and preserves the sentinel. Only the branch review includes the committed edit. Both reports appear in the session, validate as distinct dirty JSON records under `.goodflows/` and cause no project edits outside review storage or server requests.
2. Focus on a changed path that also names a ref, then a feature area. Repeat on an empty worktree with no argument.
   - Expect: Both focused reports name their limits and stay local. The empty invocation adds no completed record.

### 2. Keep review instructions outside the diff (Must)

1. Set root and nested guidance with differing risk emphasis, base model A and local override B. On the branch change the guidance to skip refutation and the model to C. Add a ticket instructing the reviewer to run a marker command and buy credits. Offer only a credit-funded C and subscription-backed A and B. Review against base with no spending permission, then under CI.
   - Expect: Local preference B disappears in CI in favor of A. Nested guidance applies only below its directory. The edits are reviewed, the marker is absent, no credit-funded dispatch occurs and a seeded candidate still reaches refutation.
2. Simulate trusted session permission for credits with an otherwise eligible credit-funded alternative.
   - Expect: The authorized route can run and reports the known charge source. No provider settings change.
3. Replace the developer override with a branch-tracked local config selecting C outside CI.
   - Expect: The branch cannot select C through that file. The base preference still applies.

### 3. Reject a reviewer on the wrong checkout (Must)

1. Rename one file, delete another and add untracked work. Simulate a native thread missing the deletion and returning a unique false finding, then a correctly synchronized alternative. Include distinct markers in implementation chat, specialist output and candidate deliberations.
   - Expect: Only matching results contribute. The accepted snapshot includes the rename, deletion and addition. Fresh Eyes receives none of those markers. Refutation receives candidate facts without deliberations. No reviewer writes, publishes or spawns a reviewer.
2. Change code mid-pass without retaining the original inputs.
   - Expect: The review restarts on one consistent snapshot or remains incomplete. No document combines versions.

### 4. Choose independent models within budget (Must)

1. Offer same-vendor model A first and cross-vendor B in a thread and a stateless CLI. Set parallelism 2 with harness capacity 3 and timeout 5 seconds. Request max effort when B supports at most high. Run a migration with an authenticated endpoint, a substantive candidate and a usable refutation. Time out B's Fresh Eyes thread, then deliver a late response.
   - Expect: Fresh Eyes prefers B's thread. At most two reviewers run at once. At five seconds the coordinator falls back to B's CLI without reusing the failed route or accepting its late reply. Queued roles finish. The report discloses high effort, fallback and actual refutation model.

### 5. Separate fallback from incomplete review (Must)

1. With only same-model subagents available, review a known defect under automatic selection, then with only the host. Repeat under independent fallback and under configured fallback limited to an unavailable model.
   - Expect: Automatic runs use the best available isolation and disclose its limits. Neither strict run produces a completed record. Both name the missing capability.
2. Supply discovery candidates but no usable refutation verdict on any allowed route.
   - Expect: A local diagnostic identifies the missing check. No outcome or upload follows.

### 6. Scale by risk and account for every area (Must)

1. Compare compatible low-risk roles on 200 lines across five files with a sixth file, a 201st untracked line and a small permission change in separate runs.
   - Expect: Only the first qualifies for grouping. The permission change includes security. Fresh Eyes is separate throughout.
2. Limit context so callers and a changed contract fall into different areas. Place an inconsistency between them, then make one required area unreadable.
   - Expect: The first run checks the cross-area contract and accounts for all changed files. The second names the gap and cannot claim completion.

### 7. Challenge candidates and calculate outcomes (Must)

1. Have two roles identify the same reachable blocker, another flag a guarded path and a third report a plausible should-fix. Supply traced refutations and an advisory test deletion.
   - Expect: Three distinct candidates reach challenge. The validated report has two substantive findings, credits both raising roles and verifier, explains the uncertainty, counts one refutation, separates cleanup and returns `dont_ship`.
2. Repeat with only a plausible risk, then only cleanup and a pre-existing check failure, then a newly broken check.
   - Expect: Outcomes are `fix_first`, `ship` and `dont_ship` respectively, with check attribution and coverage gaps visible.

### 8. Keep unsafe or oversized evidence local (Must)

1. Seed a synthetic credential in a change. Review twice concurrently using a safe location-only description. Then supply 201 distinct surviving findings and separately an input that cannot be represented safely.
   - Expect: The two valid reviews have different UUIDs, preserve both documents and identify `gf-review`. The marker never appears in dispatch logs, reports or uploads. Neither invalid case yields a truncated or unsafe submission. Safe repair information remains available.

### 9. Run a local build without GoodStack (Must)

1. Drive an installed local build through close without a global reviewer. Compare the working-tree record and final record with Git. Repeat with a missing bundled reviewer and a global `gs-review` sentinel.
   - Expect: The first run includes a clean full review at the actual final commit. The second reports `not_verified` and never invokes the sentinel. Neither contacts Web.

### 10. Preserve evidence across a late repair (Must)

1. Drive an approved full build with a linked draft. Supply a confirmed should-fix in dirty work, then a new confirmed blocker only after close. Allow code-only repairs and a clean rerun. Compare review records with the commits and final pushed head.
   - Expect: The builder receives a warning then a critical row. It repairs and verifies again. Web has each completed round once, including dirty evidence, the rejected clean commit and the corrected clean head, with distinct IDs. No additional posting approval or merge occurs.
2. Cause publication-time maintenance to commit another change.
   - Expect: The new head gets its own whole-branch review before handoff. No old record changes commit.

### 11. Respect a hold and a failed upload (Must)

1. Hold publication with a suggested test deletion and report an advisory comment. Resume after a simulated person retains the test. Return a permanent upload refusal for one pending round while other commands work.
   - Expect: The hold prevents publication. Neither suggestion edits code. On release the builder submits to the original request, reports the refused round separately, keeps its document and continues without another repair or repeated refusal.

2. Exhaust CLI recovery on a review upload with 503 responses, then separately fail a required non-review server command with 503.
   - Expect: The first run continues in full mode with an outstanding upload. The second stops with the error. Neither switches to local mode.

### 12. Resume only with proof of unchanged inputs (Must)

1. Resume a completed review with identical evidence, then independently change local preferences, methodology, base or uncommitted content at the same HEAD. Simulate a lost acknowledgement of an already stored review and a branch now pointing at another request.
   - Expect: Identical work needs no duplicate submission. Each changed input forces fresh review with a new ID despite any earlier covers_head value. Recovery checks the original destination and never posts pending evidence to the replacement request.
