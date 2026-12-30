## MODIFIED Requirements

### Requirement: A taken slot names its holder
Refs: D1, G1
When acquire fails with `409` and `errors.error` `slot_taken`, goodflows SHALL exit 1. With a holder the message SHALL start `cr lease acquire failed: another lease holds the merge slot`, identify the holding change request and expiry and advise waiting for merge or expiry before acquiring again. Without a holder it SHALL report the unavailable slot, show `errors.next_change_request` and `errors.position` independently when present and direct the caller to the queue without inventing a holder or expiry.

#### Scenario: Holder known
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "holder": {"change_request": 3, "expires_at": "2026-11-21T10:10:00Z"}}}`
- **THEN** goodflows prints a message containing `cr lease acquire failed: another lease holds the merge slot` and `change request #3 holds it until 2026-11-21T10:10:00Z`, and exits 1

#### Scenario: Holder unknown
- **WHEN** the server responds `409` with `{"errors": {"error": "slot_taken", "next_change_request": 7, "position": 2}}`
- **THEN** goodflows reports that change request #7 is next and the caller is second, and exits 1

### Requirement: Acquire explains why the change request cannot merge
Refs: D1, G1
For `409` `not_mergeable`, `stale_head` or `not_open`, goodflows SHALL exit 1 and report `cr acquire failed: conflict (HTTP 409): ` followed by the normal server error detail, including the supplied reason and any state or head within the diagnostic limit.

#### Scenario: Not mergeable
- **WHEN** change request 42's verdict is `needs_review` and the server responds `409` with `{"errors": {"error": "not_mergeable", "state": "needs_review"}}`
- **THEN** the acquire conflict includes `not_mergeable` and `needs_review` and exits 1

#### Scenario: Draft change request
- **WHEN** the server responds `409` with `{"errors": {"error": "not_open"}}` for change request 42
- **THEN** the acquire conflict includes `not_open` and exits 1

### Requirement: Other acquire failures print as server errors
Refs: D1, G1, D4
For `409 stale_queue_entry`, goodflows SHALL exit 1 with a `cr lease acquire failed:` message identifying the lost turn, directing the caller to wait and acquire with the queue entry. Apart from that conflict and `409 slot_taken`, acquire failures SHALL use the normal server error rules naming `cr acquire` and exit 1. This includes a `slot_taken` code under any other status.

#### Scenario: Unknown conflict code
- **WHEN** acquire responds `409` with `{"errors": {"detail": "x", "error": "something_new"}}`
- **THEN** goodflows prints `cr acquire failed: conflict (HTTP 409): ` followed by the response body, and exits 1

### Requirement: A lease that is no longer active says so
Refs: D1, G1, D6
When heartbeat or release fails with `409` and `errors.error` `lease_not_active`, goodflows SHALL exit 1 and report `cr heartbeat failed: conflict (HTTP 409): ` or `cr release failed: conflict (HTTP 409): ` respectively with the server detail identifying `lease_not_active`. Other failures SHALL follow the change-requests server error rules except for the dedicated heartbeat review refusal.

#### Scenario: Releasing twice
- **WHEN** lease `7c0e` was already released and a user runs `goodflows cr lease release 7c0e`
- **THEN** the release conflict includes `lease_not_active` and exits 1

#### Scenario: Heartbeat after expiry
- **WHEN** lease `7c0e` expired and a user runs `goodflows cr lease heartbeat 7c0e`
- **THEN** the heartbeat conflict includes `lease_not_active` and exits 1

### Requirement: cr lease resolution explains each refusal
Refs: D1, G1
`goodflows cr lease resolution` SHALL exit 1 with code `runtime` on a refusal and name its cause in the message: `409` `lease_not_active` with the inactive lease id and advice to acquire a new lease, `409` `stale_head` with the change request's current head, `413` as a report larger than the server accepts, and `422` with each field the server names. The agents guide's server conflict table SHALL list each of these.
