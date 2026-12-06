## ADDED Requirements

### Requirement: cr lease resolution reports a conflict resolution under a lease
Refs: D1, D2, D11, D12, G1, A2
`goodflows cr lease resolution <LEASE_ID> --commit <REV>` SHALL send `PUT merge-leases/<LEASE_ID>/resolution` with exactly `commit` (the full SHA of `<REV>`), `paths` and `patch_id`. The automatic merge result is the tree `git merge-tree --write-tree` gives for the commit's first and second parent, in that order, with merge-style conflict markers; `paths` are the literal names of the files that differ between that tree and the commit, without rename detection; `patch_id` is `git patch-id --stable` of the diff from that tree to the commit limited to `paths`, with `a/` and `b/` prefixes, no rename detection, git's default diff algorithm and three lines of context, after the label following the marker is removed from every removed line that starts with `<<<<<<<` or `>>>>>>>`; or null when git prints no id. The same resolution SHALL get the same `patch_id` whatever the user's git config, and on a newer base that leaves the resolved files alone. Git older than 2.38, a commit without exactly two parents, no such path, more than 10,000 such paths, such a path that is not UTF-8, or a partial clone whose promisor remote cannot supply the objects the merge and the diff read SHALL exit 1 and send nothing. On success it SHALL print one `merge_resolution` event holding the response and exit 0.

### Requirement: cr lease resolution checks that the server has the route
Refs: D3, G2
Before sending, `goodflows cr lease resolution` SHALL check that the server's `/api/v1/openapi` describes `PUT /api/v1/projects/{project}/merge-leases/{lease_id}/resolution`. When it does not, it SHALL exit 1, say the server is older than this command, and send nothing else.

### Requirement: cr lease resolution explains each refusal
Refs: D4
`goodflows cr lease resolution` SHALL exit 1 with code `runtime` on a refusal and name its cause in the message: `409` `lease_not_active` with the message heartbeat and release give, `409` `stale_head` with the change request's current head, `413` as a report larger than the server accepts, and `422` with each field the server names. The agents guide's server conflict table SHALL list each of these.

### Requirement: A heartbeat refused for review says so
Refs: D5
When `goodflows cr lease heartbeat` gets `409` with `errors.error` `needs_review`, it SHALL exit 1 with code `runtime` and say that the server released the lease because the verdict needs review, and that the next step is to answer the review and acquire again. The agents guide's server conflict table SHALL list it.
