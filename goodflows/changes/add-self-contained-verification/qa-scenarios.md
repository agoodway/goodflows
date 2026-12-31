---
format: qa-scenarios/2
source: intent
change: "add-self-contained-verification"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Install and upgrade without GoodStack"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Install the shared verification skills", implied: true}
      - {capability: "change-skills", requirement: "Adopt existing project controls", implied: true}
  - id: 2
    name: "Create and audit two apps"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Generate controls for each application", implied: true}
      - {capability: "change-skills", requirement: "Inventory and prove the full application", implied: true}
  - id: 3
    name: "Refuse unsafe effects and captures"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Isolate application effects", implied: true}
      - {capability: "change-skills", requirement: "Retain only safe observable proof", implied: true}
  - id: 4
    name: "Grade a shared journey once"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Grade one set across applications", implied: true}
      - {capability: "change-skills", requirement: "Respect project execution preferences and isolation", implied: true}
  - id: 5
    name: "Resume a local regression safely"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Verify without a change request", implied: true}
      - {capability: "change-skills", requirement: "Resume only proven work", implied: true}
  - id: 6
    name: "Select across two maps before committing"
    priority: must
    covers:
      - {capability: "feature-index", requirement: "Select changed paths locally", implied: true}
      - {capability: "feature-index", requirement: "Report every affected feature and unmatched path", implied: true}
  - id: 7
    name: "Distinguish no changes from no answer"
    priority: must
    covers:
      - {capability: "feature-index", requirement: "Distinguish empty results from failed analysis", implied: true}
  - id: 8
    name: "Repair only a real gap"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Detect drift within build verification", implied: true}
      - {capability: "change-skills", requirement: "Repair instructions without hiding regressions", implied: true}
      - {capability: "change-skills", requirement: "Keep publication with the caller", implied: true}
  - id: 9
    name: "Keep a regression visible after analysis fails"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "Detect drift within build verification", implied: true}
      - {capability: "change-skills", requirement: "Repair instructions without hiding regressions", implied: true}
---

# QA: add-self-contained-verification

Use disposable Git checkouts and the isolated verification server only. Follow the installed skills in scratch sessions without global skills. Record commands, file changes and results. Use synthetic inputs and scripted setup answers. The sample apps are a local key-value CLI with put and get and a reader library sharing its disposable store.

## Scenarios

### 1. Install and upgrade without GoodStack (Must)

1. Run `goodflows skills install --harness codex`, then `goodflows skills update` with a custom project driver and a sentinel GoodStack file present. Repeat for Claude and Grok.
   - Expect: All three verification skills and referenced resources resolve in each installation. Both original files survive unchanged.
2. Follow setup with a compatible driver, then with one missing run support. Decline migration before accepting it in a separate copy.
   - Expect: The compatible driver works unchanged. Declining leaves the gap visible and files intact. Migration retains custom controls. Planning, local build and local merge verification can use the driver without a GoodStack installation or a server request.

### 2. Create and audit two apps (Must)

1. Accept setup's creation offer for the sample apps. Include a native iOS target with no simulator available and no permission for paid services or app dependencies.
   - Expect: Each project skill delegates to the shared runner. Both CLI commands and the library read have captured results, even outside the diff. The iOS skill names its missing prerequisite and remains unverified. No paid service or application dependency was added.
2. Add a CLI list command and request a full audit. Run `goodflows features validate` with one `--dir` per map.
   - Expect: Both operations report progress without a cost prompt. The audit exercises old and new commands. The maps describe how to drive them, have distinct IDs and relevant paths, and validate with exit 0 without skipped mapped journeys.

### 3. Refuse unsafe effects and captures (Must)

1. Point a sample mobile control at a recording stub marked production, then at an unknown target. Request a write and a paid provision without approval.
   - Expect: Zero writes or provisions. The report explains why execution stopped.
2. Drive an isolated sample that emits a synthetic token and private address beside a safe result, then one whose only proof would disclose the token. Inspect saved files, diagnostics and outgoing payloads for both canaries.
   - Expect: Neither canary appears. The first pass has nonempty sanitized proof. The second cannot pass. Owned resources are gone after success and controlled failure.
3. Supply an intent set containing a synthetic credential instead of a placeholder to standalone verification, build publication and merge verification separately.
   - Expect: No copy, drive or upload occurs. The request for a safe replacement omits the credential and leaves the input untouched.
4. Decline migration of a legacy driver whose only control always saves raw credentials. Ask for its journey.
   - Expect: The unsafe control never runs and the journey remains unverified.

### 4. Grade a shared journey once (Must)

1. Drive an intent set that writes a value with the CLI and reads it through the library, checks a deliberately wrong value, and requests the unavailable mobile target. Use a project preference for a reachable model. Record shared-store access and repeat with a diff set.
   - Expect: The preferred driver serializes conflicting access. Each set has one folder with an exact copy of its input and one result per ID: passed with both observations, failed at the wrong value, and not_run with the missing prerequisite. There is no direct upload.
2. Compare the recorded revision and dirty flag to the checkout at launch and run `goodflows cr validate` on each folder.
   - Expect: The facts agree and both validations exit 0.

### 5. Resume a local regression safely (Must)

1. Without reporting, a model preference or a change, ask `gf-verify` for get alone and then a full regression. Interrupt the latter after put passes. Resume unchanged with intact proof and the store still populated.
   - Expect: The current model runs without a selection prompt. Only the regression drives put and its successful invocation occurs once. The final local evidence covers each journey once without upload.
2. Repeat the interruption, changing the uncommitted implementation at the same HEAD before resuming. Separately change the seed or remove saved proof.
   - Expect: Each changed input or lost proof causes a fresh drive of put.
3. Repeat with the disposable store lost and no snapshot to restore.
   - Expect: The runner repeats put before the dependent get.

### 6. Select across two maps before committing (Must)

1. In a clean repository without reporting or config, commit maps `a` for `src/**/*.js` and `b` for `src/?.js` in directories `one` and `two`. Branch off main, advance main alone with `src/z.js`, then on the topic branch commit an edit to `src/a.js`, stage a rename from `src/b.js` to `lib/b.js`, delete tracked `src/sub/d.js` without staging, and add untracked `new.txt` and ignored `cache.tmp`.
   - Expect: Git shows changes on both branches and the working tree contains the rename, deletion and new file.
2. Run `goodflows features affected --base main --dir one --dir two --json` and repeat in text mode.
   - Expect: Exit 0. Both modes identify both map files. The features_affected event lists a once for src/a.js, src/b.js and src/sub/d.js, b once for only the two single-letter names, and only lib/b.js and new.txt as unmapped. Neither src/z.js nor cache.tmp appears.

### 7. Distinguish no changes from no answer (Must)

1. Run `goodflows features affected --base HEAD --json` in a clean checkout with one valid map, then add only an unmatched file and repeat.
   - Expect: Both exit 0. Initially both lists are empty. Only unmapped changes on the second run.
2. Omit `--base`, then try a nonexistent base, then use HEAD with duplicate mapped IDs and separately an invalid glob.
   - Expect: Exit codes are 2, 1, 1 and 1. Each failure identifies the problem and a remedy without a success event.

### 8. Repair only a real gap (Must)

1. Follow build verification for an internal refactor with an unmatched utility. Next introduce an intended list command in an already mapped file. Record reads and drives with unrelated feature recipes present.
   - Expect: The existing pass uses affected paths, leaves the refactor alone and catches list. No separate routine maintenance agent or whole-map context load occurs. Maintenance proves list or reuses applicable evidence without rerunning unrelated features. It returns only verification edits, with no commit, push or sync.
2. Follow publication against the isolated server with the reader skill naming a missing map outside default discovery. Then restore that directory and retry.
   - Expect: The first attempt names the missing directory and sends no replacement. The validated retry includes both apps, and the caller grades the new head after committing verification edits.
3. Repeat publication with an unsubmitted folder for the same HEAD from a dirty tree, then separately with a different set.
   - Expect: Neither stale folder is uploaded. The caller drives a fresh clean run of the current set in each case.

### 9. Keep a regression visible after analysis fails (Must)

1. Force an invalid map during a build where get unexpectedly returns the wrong value for a required scenario.
   - Expect: The agent reports the analysis error, checks the diff manually, retains the original expectation and blocks on the failed proof.
2. Restore get and the valid map and leave only an unrelated unverified mobile journey under a policy that does not require it.
   - Expect: The gap remains visible without an extra build gate.
