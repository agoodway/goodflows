## ADDED Requirements

### Requirement: Queue commands report the server's turn
Refs: D1, D4, D5, D10, G1, G2
All entries and both queue event payloads SHALL include the server's opaque string `entry_id`, unchanged on duplicate join and new on rejoin.
`goodflows cr queue join|leave|status|wait` SHALL take `-n N` for one change request; without it they use the one draft or open change request of the current branch, as other cr commands do. `list` SHALL take no CR number. All five SHALL exit 0 on success and show the result as text or, with `--json`, one event with `type` `merge_queue`, `action` equal to the verb and `data` equal to the result. Each entry SHALL show `change_request`, `head`, `target_branch`, one-based `position`, `state` (`waiting` or `ready`) and `claim_by` (null while waiting, UTC ISO 8601 deadline five minutes from promotion when ready). No queue command SHALL acquire a lease or offer a bypass.

### Requirement: Join uses the reported revision
Refs: D1, D2, D8, D9, G1
`join` SHALL read the selected change request and POST only its reported `head` and `target_branch` to the project's `change-requests/<N>/merge-queue`. When the change request has no reported head or no `target_branch`, it SHALL exit 1 and post nothing. It SHALL return the entry in `data` for both 201 and duplicate 200. It SHALL exit 1 and identify the conflict on 409 `not_open`, `stale_head`, `target_changed`, `not_mergeable` or `already_leased`, without resubmitting a different revision.

### Requirement: Status distinguishes absence from failure
Refs: D1, D2, G1
`status` SHALL GET `change-requests/<N>/merge-queue` in the project and return `data`, either an entry or null for no turn. It SHALL report a failed read as an error with exit 1, not as absence.

### Requirement: List preserves each target's queue order
Refs: D1, D2, G1
`list` SHALL GET the project's `merge-queue` and return the `data` array in server order, FIFO within each target branch, without renumbering across branches.

### Requirement: Leave succeeds even when absent
Refs: D1, D2, G1
`leave` SHALL DELETE `change-requests/<N>/merge-queue` in the project and report null `data` as success whether or not the change request was queued.

### Requirement: Wait confirms the original turn against current status
Refs: D1, D3, D4, D5, D8, D9, D10, G2
Bind the wait to the first status entry's `entry_id`. A different ID is a replacement even for identical revisions. A status entry with the bound entry_id but a different head or target_branch is a replacement too. For exit 1, the standard JSON error event SHALL use `code` `queue_replaced` on replacement, `queue_expired` on ready status already at or past `claim_by`, `queue_removed` for absence with a matching removal event (include the removal event's `reason`, and leave `reason` out when that event has none), `queue_absent` for other absence and `runtime` for operational failure. Never succeed at or past the deadline.
`wait` SHALL check status first. While waiting it SHALL long-poll the existing project `events` feed for that CR, starting at the oldest kept event and advancing by `next_cursor`. When an empty page returns in under one second, wait SHALL pause one second before the next poll. A matching event is a `merge_queue_ready` or `merge_queue_removed` event of that CR whose `data` `entry_id` is the bound entry's. Other events SHALL NOT trigger a status read. It SHALL recheck status on a matching event, a quiet poll or a retention gap, resuming after `latest_cursor` on retention loss. Both `merge_queue_ready` and `merge_queue_removed` carry `head` and `target_branch` in `data`. Ready adds `claim_by`. Removed adds `reason` (`left`, `closed`, `merged`, `head_changed`, `retargeted`, `ineligible` or `claim_expired`). Events alone SHALL NOT decide the outcome. Only current `ready` status for the original CR, head and target SHALL return the entry and exit 0. The CLI SHALL never rejoin on its own.

## MODIFIED Requirements

### Requirement: cr lease acquire asks for the merge slot at HEAD
Refs: D7, G2
`goodflows cr lease acquire` SHALL pick the change request as the change-requests capability specifies and send `POST change-requests/<N>/merge-lease` with JSON body `{"head": <HEAD>, "base": <base>}`, where `head` is the full SHA of this checkout's `HEAD` commit and `base` is the full SHA of the target branch commit the merge goes onto. Only when given `--queue-entry ID` SHALL it also send `queue_entry` equal to that entry_id. On `409 stale_queue_entry` exit 1 under existing server error rules. Never retry without the condition.

#### Scenario: Acquire for change request 7
- **WHEN** a user runs `goodflows cr lease acquire -n 7 --base main`
- **THEN** goodflows sends `POST /api/v1/projects/<project>/change-requests/7/merge-lease` whose `head` is the output of `git rev-parse HEAD` and whose `base` is the output of `git rev-parse main`

### Requirement: A taken slot names its holder
Refs: D5, D6, G2
When acquire fails with `409` and `errors.error` `slot_taken`, goodflows SHALL fail with exit 1 and, with a `holder` object, print `cr lease acquire failed: another lease holds the merge slot of the target branch: change request #<holder.change_request> holds it until <holder.expires_at>; wait for it to merge or expire, then acquire again`. Without a holder it SHALL report the unavailable slot, show `errors.next_change_request` and `errors.position` independently when present and direct the caller to the queue without inventing a holder or expiry.

#### Scenario: Holder known
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "holder": {"change_request": 3, "expires_at": "2026-11-21T10:10:00Z"}}}`
- **THEN** goodflows prints a message containing `cr lease acquire failed: another lease holds the merge slot` and `change request #3 holds it until 2026-11-21T10:10:00Z`, and exits 1

#### Scenario: Holder unknown
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "next_change_request": 7, "position": 2}}`
- **THEN** goodflows reports that change request #7 is next and the caller is second, and exits 1
