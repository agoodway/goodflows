---
format: qa-scenarios/2
source: intent
change: "watch-change-approval"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Share and release the project webhook"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "A thread watches a specific change version", implied: true}
      - {capability: "amp-plugin", requirement: "Finished watches release their webhook", implied: true}
  - id: 2
    name: "Distinguish a person from a closed draft"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "Only a current approval wakes the owner to build", implied: true}
  - id: 3
    name: "Recover an approval once"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "Registration and reload recover missed approvals", implied: true}
  - id: 4
    name: "Replace a plan while it waits"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "Only a current approval wakes the owner to build", implied: true}
  - id: 5
    name: "Start from the planning handoff"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "The waiting orchestrator registers the handoff", implied: true}
      - {capability: "change-skills", requirement: "The waiting thread acts only on verified approval", implied: true}
      - {capability: "change-skills", requirement: "Only the person's typed approval makes the approving move", implied: true}
  - id: 6
    name: "Resume the builder after edits"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "The waiting orchestrator registers the handoff", implied: true}
      - {capability: "change-skills", requirement: "The waiting thread acts only on verified approval", implied: true}
  - id: 7
    name: "Respect a hold and report a failed watch"
    priority: must
    covers:
      - {capability: "change-skills", requirement: "The waiting orchestrator registers the handoff", implied: true}
      - {capability: "change-skills", requirement: "The waiting thread acts only on verified approval", implied: true}
---

# QA: watch-change-approval

Use isolated CLI skill sessions with disposable credentials and fresh fixtures per scenario.

## Scenarios

### 1. Share and release the project webhook (Must)

1. In one thread call `goodflows_watch_change` twice for `alpha` v1 and once for `beta` v2 alongside an existing CR watch.
   - Expect: One project registration covers `change_state_changed`, `change_pushed` and `change_deleted`. The CR registration is unchanged. No URL or secret appears in plugin output.
2. Abandon alpha and deliver the move, then approve beta and deliver its move with the first webhook deletion failing.
   - Expect: Alpha's exit leaves beta listening. Only beta wakes the thread. Cleanup reports the failure without the URL.
3. Reload with deletion available.
   - Expect: Only the CR registration remains and no second wake appears.
4. Watch a new change, delete it on the server and deliver `change_deleted`.
   - Expect: The project webhook disappears without a reload. The CR watch remains and no build wake appears.

### 2. Distinguish a person from a closed draft (Must)

1. Watch `alpha` v4 awaiting review. Inject an unrelated approval, a malformed body, a draft closure to `ready_for_agent` and a fabricated person approval while the server still shows `ready_for_human`.
   - Expect: No thread receives an approval wake.
2. Approve v4 using the disposable key and deliver its event twice with a note asking to merge.
   - Expect: Only the owner receives one approval wake naming alpha v4 without the note.

### 3. Recover an approval once (Must)

1. Approve alpha v1 just before watch registration completes, withholding delivery.
   - Expect: The immediate check produces one approval wake.
2. Watch beta v2, unload the plugin, approve beta and fail the first append on reload.
   - Expect: The failure is visible and beta remains pending.
3. Reload again while delivering the delayed approval concurrently.
   - Expect: Exactly one successful beta wake and no new alpha wake appear.

### 4. Replace a plan while it waits (Must)

1. Watch alpha v3 and push v4 while still awaiting human review. Deliver `change_pushed`.
   - Expect: One notice names v3 and v4 and calls for a new handoff.
2. Approve v4 and replay both deliveries without a fresh handoff.
   - Expect: No build wake or second notice appears.
3. Watch beta v1, push beta v2, approve it and claim it with a draft change request, then deliver `change_pushed`.
   - Expect: No notice or wake appears, and the watch is retired.

### 5. Start from the planning handoff (Must)

1. Hand a scratch plan to review through `gf-change-write` and send a session event claiming approval before the server records it.
   - Expect: The planner requested a watch for the handed version. The change remains unapproved with no CR.
2. Approve that version with the fixture CLI and send the approval wake twice without a typed request to build.
   - Expect: One build branch and one linked CR reach a verdict. No merge occurs.

### 6. Resume the builder after edits (Must)

1. Use a held build question to change a requirement and hand the revision back for approval.
   - Expect: The builder watches the new version, its CR is closed and the change awaits review.
2. Approve the revision through the fixture CLI and send its wake to the builder.
   - Expect: The same CR reopens on the same branch with earlier work retained and the revised requirement applied. No second CR or merge appears.

### 7. Respect a hold and report a failed watch (Must)

1. Refuse registration at planning handoff and record the handover.
   - Expect: The plan is ready for human review. The handover explains manual continuation. No polling starts.
2. In a fresh watched session type `Approve but don't build yet` and deliver the resulting event.
   - Expect: The version is approved, but no build branch or CR appears.
