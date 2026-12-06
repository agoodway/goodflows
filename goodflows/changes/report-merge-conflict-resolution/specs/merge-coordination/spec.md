## ADDED Requirements

### Requirement: cr lease resolution reports a conflict resolution under a lease
Refs: D1, D2, G1, A2
`goodflows cr lease resolution <LEASE_ID> --commit <REV>` SHALL send `PUT merge-leases/<LEASE_ID>/resolution` with exactly `commit` (the full SHA of `<REV>`), `paths` and `patch_id`, where the automatic merge result is the tree `git merge-tree --write-tree` gives for the commit's first and second parent, `paths` are the files where the commit differs from that tree, and `patch_id` is `git patch-id --stable` of the diff from that tree to the commit limited to `paths`, or null when git prints no id. A commit without exactly two parents, or with no such path, SHALL exit 1 and send nothing. On success it SHALL print one `merge_resolution` event holding the response and exit 0.

### Requirement: cr lease resolution checks that the server has the route
Refs: D3, G2
Before sending, `goodflows cr lease resolution` SHALL check that the server's `/api/v1/openapi` describes `PUT /api/v1/projects/{project}/merge-leases/{lease_id}/resolution`. When it does not, it SHALL exit 1 with error code `unsupported`, say the server is older than this command, and send nothing else.

### Requirement: cr lease resolution explains each refusal
Refs: D4
`goodflows cr lease resolution` SHALL exit 1 on a refusal and name its cause: `409` `lease_not_active` as the other lease commands do, `409` `stale_head` with the change request's current head, `413` as a report with more paths than the server accepts, and `422` with each field the server names. With `--json` it SHALL print one error event whose code is the server's error (`lease_not_active`, `stale_head`, `too_large` or `invalid`).

### Requirement: A heartbeat refused for review says so
Refs: D5
When `goodflows cr lease heartbeat` gets `409` with `errors.error` `needs_review`, it SHALL exit 1 with error code `needs_review` and say that the server released the lease because the verdict needs review, and that the next step is to answer the review and acquire again.
