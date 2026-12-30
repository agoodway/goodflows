---
format: qa-scenarios/2
source: intent
change: "fix-merge-queue-release"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Contention and lost turns"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "A taken slot names its holder", scenario: "Holder known"}
      - {capability: "merge-coordination", requirement: "A taken slot names its holder", scenario: "Holder unknown"}
      - {capability: "merge-coordination", requirement: "Other acquire failures print as server errors", implied: true}
  - id: 2
    name: "Ordinary lease conflicts"
    priority: must
    covers:
      - {capability: "merge-coordination", requirement: "Acquire explains why the change request cannot merge", scenario: "Not mergeable"}
      - {capability: "merge-coordination", requirement: "Acquire explains why the change request cannot merge", scenario: "Draft change request"}
      - {capability: "merge-coordination", requirement: "Other acquire failures print as server errors", scenario: "Unknown conflict code"}
      - {capability: "merge-coordination", requirement: "A lease that is no longer active says so", scenario: "Releasing twice"}
      - {capability: "merge-coordination", requirement: "A lease that is no longer active says so", scenario: "Heartbeat after expiry"}
      - {capability: "merge-coordination", requirement: "cr lease resolution explains each refusal", implied: true}
  - id: 3
    name: "Review stops and misleading failures"
    priority: must
    covers:
      - {capability: "change-merge", requirement: "Only the current lease's dedicated heartbeat failure names review", implied: true}
  - id: 4
    name: "Watch recovery across reload"
    priority: must
    covers:
      - {capability: "amp-plugin", requirement: "A malformed watch container cannot swallow new registrations", implied: true}
  - id: 5
    name: "Packaged handoff in two orbs"
    priority: should
    covers:
      - {capability: "amp-plugin", requirement: "A malformed watch container cannot swallow new registrations", implied: true}
---

# QA: fix-merge-queue-release

Use the rebuilt Blood CLI, installed merge skill, disposable verify project and isolated Amp test host. Use real server responses where available and loopback fixtures for errors the server cannot produce on demand. Compare human output and decoded `--json` runtime errors against the spec for each lease refusal.

## Scenarios

### 1. Contention and lost turns (Must)

1. Run `goodflows cr lease acquire` for a second eligible request while another holds the target. Repeat while a different queued request has the turn but no lease.
   - Expect: Both exit 1 with `cr lease acquire failed:`. Only the first names the holder and expiry. The second explains how to queue and reports the supplied next request and position without inventing either.
2. Acquire with `--queue-entry` for a removed entry after the target frees.
   - Expect: Exit 1 identifies `stale_queue_entry`, advises waiting and conditional acquisition, and sends no unconditional retry.

### 2. Ordinary lease conflicts (Must)

1. Exercise acquire against 409 responses for `not_open`, `not_mergeable` with state `needs_review`, `stale_head` with a head, and `something_new`.
   - Expect: Each exits 1 with `cr acquire failed: conflict (HTTP 409): ` and the supplied reason and state or head where present. None signals contention.
2. Release a lease twice and heartbeat an expired lease.
   - Expect: The second release and the heartbeat exit 1 with `lease_not_active` in the HTTP 409 detail, naming `cr release` and `cr heartbeat` respectively.
3. Submit a valid scratch merge resolution with `goodflows cr lease resolution` after releasing its lease.
   - Expect: Exit 1 identifies the inactive lease by id and advises acquiring another lease.

### 3. Review stops and misleading failures (Must)

1. Drive the installed loop with the current lease's dedicated Blood review refusal first, then in a fresh attempt after one timeout.
   - Expect: One and two calls respectively. The saved failure retains the review refusal. The agent routes to review without restart or push.
2. Give the loop a generic 409 quoting the entire review diagnostic followed by success. Repeat with a different lease's dedicated refusal and with malformed output containing `needs_review`.
   - Expect: Each retries once after five seconds and continues without a failure marker. Two consecutive generic conflicts instead record lease loss without routing to review or pushing on that lease.
3. At the post-gate and pre-push checks separately, supply the dedicated refusal and then, in another run, the quoting conflict. Repeat each check with no answer.
   - Expect: Only the dedicated refusal routes to review. Neither server refusal retries. Only the post-gate timeout retries once after five seconds. No terminal failure permits a push on that lease.

### 4. Watch recovery across reload (Must)

1. In the plugin test host, seed each store in turn with `{"threads":[]}`, null or scalar `threads`, a missing key, an array or null root and broken JSON containing a harmless marker. Keep a valid watch in the other store.
   - Expect: Loading each damaged store warns which watches need registration without printing the marker or emitting a spurious wake. A missing file starts silently.
2. For each case start two distinct owners' registrations together in one host process sharing the affected store, reload the plugin and deliver each matching event twice, including a current approved version for approval watches. Exercise the unaffected watch too.
   - Expect: The saved thread map retains both owners. Each intended owner receives one matching wake, the neighboring store still works and no other thread receives it.

### 5. Packaged handoff in two orbs (Should)

Real Amp access requires a person to authorize the private test environment. Run before publication with disposable data.

1. Hold a target in one orb. In the waiting orb seed an array-valued thread map before registration, then watch and queue an authorized request with the packaged candidate. Reload before releasing the holder.
   - Expect: The original waiting thread wakes once on promotion, confirms its current authorization, head, target and entry, then acquires the matching lease. Release the test lease without pushing.
