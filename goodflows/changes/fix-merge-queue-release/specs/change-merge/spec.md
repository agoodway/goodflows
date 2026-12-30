## ADDED Requirements

### Requirement: Only the current lease's dedicated heartbeat failure names review
Refs: D2, G2, A1
For loop, saved and direct heartbeat failures, `gf-change-merge` SHALL count a failure as naming `needs_review` exactly when the decoded CLI runtime error message starts with `cr lease heartbeat failed: the verdict of lease <id>'s change request needs review (needs_review)` for the current lease. It SHALL preserve that refusal on either attempt and stop for review without another retry or restart. Other text, malformed output and other lease ids SHALL follow ordinary failure handling. The loop SHALL retry an ordinary failure once after five seconds while still current. The post-gate check SHALL retry only a missing answer once after five seconds. The final pre-push check SHALL NOT retry. A terminal failure SHALL prevent a push on that lease.
