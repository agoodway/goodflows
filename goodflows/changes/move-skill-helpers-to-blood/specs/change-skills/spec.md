## ADDED Requirements

### Requirement: Run bundled operations without Python
Refs: D1, D2, G1
Bundled skills and all callers SHALL use Blood for every operation formerly supplied by review.py, round.py, session.py and replay.py. The private interface takes one versioned JSON request on stdin and returns one JSON event. Exit 0 for a processed decision including a negative result, 2 for invalid input or incompatible protocol and 1 for operational failure. Reject incompatible requests before side effects with safe update guidance. Keep existing public commands intact. No bundled operation may require Python or a source checkout.

### Requirement: Retire obsolete helpers safely
Refs: D3, G1
Fresh installs SHALL omit the four scripts. Updates SHALL remove only recognized unchanged bundled copies, report and leave modified or linked copies untouched, and never invoke leftovers. Preserve project drivers and custom helpers. Leave completed code-review/1 and verify-run-notes/1 evidence readable and unchanged.

### Requirement: Coordinate build rounds in Blood
Refs: D1, D3, G1
Blood SHALL handle local archive validation, round reuse, severity routing, repair and clean final review transitions and publication holds. Preserve trusted ledger entries and original destinations across upgrades. Serialize writers and atomically save transitions before uncertain writes. Recheck the linked active request, holds, reviewed head and proof before publication. Never publish in local mode.

### Requirement: Require conclusive upload recovery
Refs: D1, D3, G1
Blood SHALL use the CLI's recovery rules for uncertain reviews. After a member 404, a redacted, failed or inconclusive list leaves the entry uncertain with a safe next step and no upload. Only proven absence permits a retry with the original bytes and ID under the existing retry budget. Confirm matching evidence without reposting. Never retry permanent refusals automatically.

### Requirement: Grade observations outside project execution
Refs: D1, D4, G1
Blood SHALL support consent-based additive driver adoption, driver selection, feature inventory and affected-path fallback, standalone and scenario runs, comparison, skips, required gaps and final validation. The harness supplies safe observations and prerequisite state, never executable callbacks. Blood SHALL protect single ownership across calls, reject unsafe proof before persistence, checkpoint each result and retain existing evidence formats. Only the caller may upload.

### Requirement: Bind verification to staged content
Refs: D3, D4, G1
Blood SHALL include staged paths, modes and blob identities alongside working files, revision, scope, scenario bytes and environment when checking stability and reuse. Reject drift before recording or finishing. On resume start a separate attempt for changed or unverifiable inputs, including legacy checkpoints without index proof. Reuse only intact successes with matching expectations and verified prerequisites.

### Requirement: Explain policy replay across renames
Refs: D1, G1
Blood SHALL report first-parent landing sizes and replay size, path and evidence rules offline with existing defaults, branch and limit selection. Match path rules on either side of a rename and ignore it only if both sides qualify. Show both names when explaining changed coverage, including differences from version zero. Never write a policy during replay.
