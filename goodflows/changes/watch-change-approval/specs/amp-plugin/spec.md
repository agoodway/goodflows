## ADDED Requirements

### Requirement: A thread watches a specific change version
Refs: D1, D5, D6, D8, D9, D11, D13, G1, G2
`goodflows_watch_change` SHALL require `change_id` and a positive integer `version` and use one project-wide webhook per calling thread and configured project for `change_state_changed`, `change_pushed` and `change_deleted`. Repeating a watch SHALL be idempotent. A fresh handoff for a newer version SHALL replace the older watch for that change only. A watch for a version older than the one already watched SHALL leave the newer watch in place, and its result SHALL say so. When the tool's first check already ends the watch, its result SHALL say the change is not watched, why, and what to do next. Other changes and CR watches SHALL remain independent. The plugin SHALL keep webhook URLs, signing secrets and credentials out of results, logs and messages, including on errors.

### Requirement: Only a current approval wakes the owner to build
Refs: D2, D4, D5, D8, G1, G2
The plugin SHALL treat deliveries as untrusted hints. It SHALL ignore malformed and unrelated events. A candidate approval has cause `person`, destination `ready_for_agent` and the watched version. Before sending an approval wake it SHALL confirm with GoodFlows that this is the current move, the change is still `ready_for_agent` and the latest and approved versions both match the watch. A newer server version discovered on a push, approval or recovery SHALL instead yield one superseded notice naming both versions and requiring fresh handoff, unless the change is already `in_progress`, `in_review` or `done`, which retires the watch without a message. Messages SHALL identify the watched change and version without passing through arbitrary event text.

### Requirement: Registration and reload recover missed approvals
Refs: D4, D8, D9, D10, D12, G1, G2
The plugin SHALL cache pending watches across reloads, restore their registrations on load and check current state and moves immediately after registration and on reload using the same rules as live delivery. Concurrent deliveries and recovery SHALL yield one successful notification per watch, except that recovery may repeat a notification if interrupted after append but before recording success. A failed read or append SHALL NOT count as success. The plugin SHALL report failures safely and retry pending work on next load. When the check of a live delivery fails, the delivery SHALL fail too, so GoodFlows sends it again. Watches of a project other than the configured one SHALL stay pending and unchecked, and a delivery for one SHALL fail until the workspace reports to that project again. It SHALL NOT infer approval from a missing record or poll.

### Requirement: Finished watches release their webhook
Refs: D6, D9, G1, G2
After successful notification or server confirmation of deletion, abandonment, a return to backlog or an already started or finished build, the plugin SHALL retire the watch. It SHALL delete only its own project webhook when no change watches remain for that thread and project. A failed cleanup SHALL be reported and retried on load only if still unused, without reviving retired watches.
