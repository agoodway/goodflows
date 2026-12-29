# merge-coordination Specification

## Purpose

Defines how `goodflows cr lease` acquires, renews and releases the merge slot lease of a target branch, how it picks the base commit, and how it explains a refused lease.

## Requirements

### Requirement: cr lease acquire asks for the merge slot at HEAD
`goodflows cr lease acquire` SHALL pick the change request as the change-requests capability specifies and send `POST change-requests/<N>/merge-lease` with JSON body `{"head": <HEAD>, "base": <base>}`, where `head` is the full SHA of this checkout's `HEAD` commit and `base` is the full SHA of the target branch commit the merge goes onto. Only when given `--queue-entry ID` SHALL it also send `queue_entry` equal to that entry_id. On `409 stale_queue_entry` exit 1 under existing server error rules. Never retry without the condition.

#### Scenario: Acquire for change request 7
- **WHEN** a user runs `goodflows cr lease acquire -n 7 --base main`
- **THEN** goodflows sends `POST /api/v1/projects/<project>/change-requests/7/merge-lease` whose `head` is the output of `git rev-parse HEAD` and whose `base` is the output of `git rev-parse main`

### Requirement: --base names the base commit
With `--base REV`, goodflows SHALL resolve REV to a full commit SHA in this checkout, without reading the change request or fetching. When REV names no commit it SHALL fail with exit 1 and a message starting `<REV> does not name a commit`, and send no lease request. `--base` and `--no-fetch` SHALL NOT be given together; that is a usage error with exit 2.

#### Scenario: A revision expression
- **WHEN** a user runs `goodflows cr lease acquire -n 42 --base 'main~0'` while `origin/main` points at a different commit than `main`
- **THEN** goodflows sends only the lease request, and its `base` is the SHA of local `main`, not of `origin/main`

#### Scenario: Unknown revision
- **WHEN** a user runs `goodflows cr lease acquire -n 42 --base nope`
- **THEN** goodflows prints an error starting `nope does not name a commit`, sends no `merge-lease` request and exits 1

#### Scenario: Both flags
- **WHEN** a user runs `goodflows cr lease acquire --base main --no-fetch`
- **THEN** goodflows reports that `--base <REV>` cannot be used with `--no-fetch` and exits 2

### Requirement: The default base is the target branch, origin first
Without `--base`, goodflows SHALL read `GET change-requests/<N>` for its `target_branch`, then use `refs/remotes/origin/<target>` when this checkout has it, else `refs/heads/<target>`. When it has neither it SHALL fail with exit 1: `the target branch <target> is not in this checkout as origin/<target> or <target>; fetch it first`.

#### Scenario: origin/main ahead of main
- **WHEN** change request 42 targets `main`, `origin/main` and `main` point at different commits, and a user runs `goodflows cr lease acquire -n 42 --no-fetch`
- **THEN** the lease request's `base` is the SHA of `origin/main`

#### Scenario: Only a local branch
- **WHEN** change request 42 targets `main`, the checkout has no `origin/main`, and a user runs `goodflows cr lease acquire -n 42 --no-fetch`
- **THEN** the lease request's `base` is the SHA of local `main`

### Requirement: The default base is fetched first unless --no-fetch
Without `--base` or `--no-fetch`, when the checkout has an `origin` remote, goodflows SHALL run `git fetch --quiet origin +refs/heads/<target>:refs/remotes/origin/<target>` with `GIT_TERMINAL_PROMPT=0` before choosing the base. A failed fetch SHALL fail with exit 1, `git fetch origin <target> failed: <git stderr>; pass --no-fetch to use the refs this checkout has`, and no lease request. Without `origin` it SHALL not fetch.

#### Scenario: Unreachable origin
- **WHEN** change request 42 targets `main`, `origin` points at a path that is not a repository, and a user runs `goodflows cr lease acquire -n 42`
- **THEN** goodflows prints an error starting `git fetch origin main failed:` and ending `; pass --no-fetch to use the refs this checkout has`, sends no `merge-lease` request and exits 1

#### Scenario: Skip the fetch
- **WHEN** the same user runs `goodflows cr lease acquire -n 42 --no-fetch`
- **THEN** goodflows runs no `git fetch` and sends the lease request with the base it finds locally

### Requirement: A taken slot names its holder
When acquire fails with `409` and `errors.error` `slot_taken`, goodflows SHALL fail with exit 1 and, with a `holder` object, print `cr lease acquire failed: another lease holds the merge slot of the target branch: change request #<holder.change_request> holds it until <holder.expires_at>; wait for it to merge or expire, then acquire again`. Without a holder it SHALL report the unavailable slot, show `errors.next_change_request` and `errors.position` independently when present and direct the caller to the queue without inventing a holder or expiry.

#### Scenario: Holder known
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "holder": {"change_request": 3, "expires_at": "2026-11-21T10:10:00Z"}}}`
- **THEN** goodflows prints a message containing `cr lease acquire failed: another lease holds the merge slot` and `change request #3 holds it until 2026-11-21T10:10:00Z`, and exits 1

#### Scenario: Holder unknown
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "next_change_request": 7, "position": 2}}`
- **THEN** goodflows reports that change request #7 is next and the caller is second, and exits 1

### Requirement: Acquire explains why the change request cannot merge
For a `409` acquire, goodflows SHALL print `cr lease acquire failed: ` and, by `errors.error`: `not_mergeable`, `change request #<N> is not mergeable (verdict <errors.state>); see goodflows cr verdict`; `stale_head`, `HEAD is not the reported head of change request #<N>, which is <errors.head>; run goodflows cr push or goodflows cr claims, or check out that head`; `not_open`, `change request #<N> is not open; it must be ready first (goodflows cr ready)`.

#### Scenario: Not mergeable
- **WHEN** change request 42's verdict is `needs_review` and the server responds `409` with `{"errors": {"error": "not_mergeable", "state": "needs_review"}}`
- **THEN** goodflows prints `cr lease acquire failed: change request #42 is not mergeable (verdict needs_review); see goodflows cr verdict` and exits 1

#### Scenario: Draft change request
- **WHEN** the server responds `409` with `{"errors": {"error": "not_open"}}` for change request 42
- **THEN** goodflows prints `cr lease acquire failed: change request #42 is not open; it must be ready first (goodflows cr ready)`

### Requirement: Other acquire failures print as server errors
A `409` whose `errors.error` is not `slot_taken`, `not_mergeable`, `stale_head` or `not_open`, and any other failed status, SHALL print as the change-requests capability specifies for server errors, naming `cr lease acquire`, and exit 1.

#### Scenario: Unknown conflict code
- **WHEN** acquire responds `409` with `{"errors": {"detail": "x", "error": "something_new"}}`
- **THEN** goodflows prints `cr lease acquire failed: conflict (HTTP 409): ` followed by the response body, and exits 1

### Requirement: cr lease heartbeat extends a lease by id
`goodflows cr lease heartbeat <LEASE_ID>` SHALL send `POST merge-leases/<LEASE_ID>/heartbeat` with no body. It SHALL take no change request number and look up no branch, so it sends exactly that one request.

#### Scenario: Heartbeat
- **WHEN** a user runs `goodflows cr lease heartbeat 7c0e`
- **THEN** goodflows sends exactly one request, `POST /api/v1/projects/<project>/merge-leases/7c0e/heartbeat`

### Requirement: cr lease release frees a lease by id
`goodflows cr lease release <LEASE_ID>` SHALL send `DELETE merge-leases/<LEASE_ID>` and nothing else. On success it SHALL print the lease as `{"id": <LEASE_ID>, "state": "released"}`, built by goodflows whatever the success body is, so a `204` with no body prints the same as any other success.

#### Scenario: Release with 204
- **WHEN** a user runs `goodflows cr lease release 7c0e --json` and the server responds `204` with no body
- **THEN** goodflows sends `DELETE /api/v1/projects/<project>/merge-leases/7c0e`, prints a JSON event with `type` `merge_lease`, `action` `release` and `lease` `{"id": "7c0e", "state": "released"}`, and exits 0

#### Scenario: Release as text
- **WHEN** the same release runs without `--json`
- **THEN** goodflows prints `id: 7c0e` and `state: released`

### Requirement: A lease that is no longer active says so
When heartbeat or release fails with `409` and `errors.error` `lease_not_active`, goodflows SHALL fail with exit 1 and print `cr lease <heartbeat|release> failed: lease <LEASE_ID> is no longer active (unknown, released or expired); acquire a new one with goodflows cr lease acquire`. Other failures SHALL print as the change-requests capability specifies.

#### Scenario: Releasing twice
- **WHEN** lease `7c0e` was already released and a user runs `goodflows cr lease release 7c0e`
- **THEN** goodflows prints `cr lease release failed: lease 7c0e is no longer active (unknown, released or expired); acquire a new one with goodflows cr lease acquire` and exits 1

#### Scenario: Heartbeat after expiry
- **WHEN** lease `7c0e` expired and a user runs `goodflows cr lease heartbeat 7c0e`
- **THEN** the message starts `cr lease heartbeat failed: lease 7c0e is no longer active`

### Requirement: Lease commands print the lease
A successful lease command SHALL print one `merge_lease` event with `action` (`acquire`, `heartbeat` or `release`) and `lease`: the response's `data` for acquire and heartbeat, and exit 0. The text output SHALL print the lease's fields as `key: value` lines in key order, nested values indented.

#### Scenario: Heartbeat as text
- **WHEN** a heartbeat for `7c0e` responds `200` with `{"data": {"id": "7c0e", "state": "active", "expires_at": "2026-11-21T10:20:00Z"}}`
- **THEN** goodflows prints `expires_at: 2026-11-21T10:20:00Z`, `id: 7c0e` and `state: active`, in that order, and exits 0

#### Scenario: Acquire as JSON
- **WHEN** acquire for change request 42 responds with lease `{"id": "7c0e", "state": "active"}` and the user passed `--json`
- **THEN** goodflows prints a JSON event with `type` `merge_lease`, `action` `acquire` and that `lease`

### Requirement: cr lease resolution reports a conflict resolution under a lease
`goodflows cr lease resolution <LEASE_ID> --commit <REV>` SHALL send `PUT merge-leases/<LEASE_ID>/resolution` with exactly `commit` (the full SHA of `<REV>`), `paths` and `patch_id`. The automatic merge result is the tree `git merge-tree --write-tree` gives for the commit's first and second parent, in that order, with merge-style conflict markers; `paths` are the literal names of the files that differ between that tree and the commit, without rename detection; `patch_id` is `git patch-id --stable` of the diff from that tree to the commit limited to `paths`, with `a/` and `b/` prefixes, no rename detection, git's default diff algorithm and three lines of context, after the label following the marker is removed from every removed line that starts with `<<<<<<<` or `>>>>>>>`; or null when git prints no id. The same resolution SHALL get the same `patch_id` whatever the user's git config, and on a newer base that leaves the resolved files alone. Git older than 2.38, a commit without exactly two parents, no such path, more than 10,000 such paths, such a path that is not UTF-8, or a partial clone whose promisor remote cannot supply the objects the merge and the diff read SHALL exit 1 and send nothing. On success it SHALL print one `merge_resolution` event holding the response and exit 0.

### Requirement: cr lease resolution checks that the server has the route
Before sending, `goodflows cr lease resolution` SHALL check that the server's `/api/v1/openapi` describes `PUT /api/v1/projects/{project}/merge-leases/{lease_id}/resolution`. When it does not, it SHALL exit 1, say the server is older than this command, and send nothing else.

### Requirement: cr lease resolution explains each refusal
`goodflows cr lease resolution` SHALL exit 1 with code `runtime` on a refusal and name its cause in the message: `409` `lease_not_active` with the message heartbeat and release give, `409` `stale_head` with the change request's current head, `413` as a report larger than the server accepts, and `422` with each field the server names. The agents guide's server conflict table SHALL list each of these.

### Requirement: A heartbeat refused for review says so
When `goodflows cr lease heartbeat` gets `409` with `errors.error` `needs_review`, it SHALL exit 1 with code `runtime` and say that the server released the lease because the verdict needs review, and that the next step is to answer the review and acquire again. The agents guide's server conflict table SHALL list it.

### Requirement: Queue commands report the server's turn
All entries and both queue event payloads SHALL include the server's opaque string `entry_id`, unchanged on duplicate join and new on rejoin.
`goodflows cr queue join|leave|status|wait` SHALL take `-n N` for one change request; without it they use the one draft or open change request of the current branch, as other cr commands do. `list` SHALL take no CR number. All five SHALL exit 0 on success and show the result as text or, with `--json`, one event with `type` `merge_queue`, `action` equal to the verb and `data` equal to the result. Each entry SHALL show `change_request`, `head`, `target_branch`, one-based `position`, `state` (`waiting` or `ready`) and `claim_by` (null while waiting, UTC ISO 8601 deadline five minutes from promotion when ready). No queue command SHALL acquire a lease or offer a bypass.

### Requirement: Join uses the reported revision
`join` SHALL read the selected change request and POST only its reported `head` and `target_branch` to the project's `change-requests/<N>/merge-queue`. When the change request has no reported head or no `target_branch`, it SHALL exit 1 and post nothing. It SHALL return the entry in `data` for both 201 and duplicate 200. It SHALL exit 1 and identify the conflict on 409 `not_open`, `stale_head`, `target_changed`, `not_mergeable` or `already_leased`, without resubmitting a different revision.

### Requirement: Status distinguishes absence from failure
`status` SHALL GET `change-requests/<N>/merge-queue` in the project and return `data`, either an entry or null for no turn. It SHALL report a failed read as an error with exit 1, not as absence.

### Requirement: List preserves each target's queue order
`list` SHALL GET the project's `merge-queue` and return the `data` array in server order, FIFO within each target branch, without renumbering across branches.

### Requirement: Leave succeeds even when absent
`leave` SHALL DELETE `change-requests/<N>/merge-queue` in the project and report null `data` as success whether or not the change request was queued.

### Requirement: Wait confirms the original turn against current status
Bind the wait to the first status entry's `entry_id`. A different ID is a replacement even for identical revisions. A status entry with the bound entry_id but a different head or target_branch is a replacement too. For exit 1, the standard JSON error event SHALL use `code` `queue_replaced` on replacement, `queue_expired` on ready status already at or past `claim_by`, `queue_removed` for absence with a matching removal event (include the removal event's `reason`, and leave `reason` out when that event has none), `queue_absent` for other absence and `runtime` for operational failure. Never succeed at or past the deadline.
`wait` SHALL check status first. While waiting it SHALL long-poll the existing project `events` feed for that CR, starting at the oldest kept event and advancing by `next_cursor`. When an empty page returns in under one second, wait SHALL pause one second before the next poll. A matching event is a `merge_queue_ready` or `merge_queue_removed` event of that CR whose `data` `entry_id` is the bound entry's. Other events SHALL NOT trigger a status read. It SHALL recheck status on a matching event, a quiet poll or a retention gap, resuming after `latest_cursor` on retention loss. Both `merge_queue_ready` and `merge_queue_removed` carry `head` and `target_branch` in `data`. Ready adds `claim_by`. Removed adds `reason` (`left`, `closed`, `merged`, `head_changed`, `retargeted`, `ineligible` or `claim_expired`). Events alone SHALL NOT decide the outcome. Only current `ready` status for the original CR, head and target SHALL return the entry and exit 0. The CLI SHALL never rejoin on its own.
