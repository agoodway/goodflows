## ADDED Requirements

### Requirement: Resolve preferences without planning jobs
Refs: D1, G1
Blood SHALL resolve effective review settings and layer states from the trusted base and eligible local overrides using normal merge, CI and review validation rules. Neither jobs nor workflow directories are prerequisites. Never execute jobs, substitute branch settings for the base or weaken normal workflow validation.

### Requirement: Exclude only valid generated reviews
Refs: D1, G1
Blood SHALL exclude an untracked generated review only for a regular unlinked UUID record in the review directory with matching ID, gf-review attribution and valid code-review/1 contents. Other review directory files remain in scope. Preserve scope, guidance and drift checks, binding snapshots to the current review methodology.

### Requirement: Recover from malformed replies
Refs: D1, G1
Blood SHALL validate each reply before counting coverage or merging findings. Treat malformed discovery or refutation data as a failed attempt, retain other work and retry only affected assignments under existing route, timeout, capacity and spending rules. Exhaustion leaves the review incomplete. Only complete evidence may produce a validated local review.
