## ADDED Requirements

### Requirement: Validate the complete code-review/1 document
Refs: D3, D4, D8, G2
`cr validate` and `cr code-reviews upload` SHALL enforce the same rules before any network request. Accept exactly one strict UTF-8 JSON object of at most 2,097,152 input bytes. Reject duplicate keys, unknown keys, nulls, U+0000, non-integer numbers, integers outside the safe JSON range and nesting beyond eight levels. Optional fields must be absent when unused. Invalid documents SHALL fail with exit 1 and a safe location, without quoting submitted values or unknown keys.

The required fields are `format` equal to `code-review/1`, `review_id` (lowercase hex UUID in 8-4-4-4-12 form), `commit` (40 or 64 lowercase hex characters), boolean `dirty`, `reviewer`, `outcome` (`ship`, `fix_first`, `dont_ship`), `findings` (array of 0 to 200 objects) and `report` (nonblank Markdown string up to 1,048,576 UTF-8 bytes). `reviewer` requires `name` and allows `model`, each a nonblank string up to 128 bytes without C0, DEL or C1 controls.

Each finding requires `severity` (`blocker`, `should_fix`, `note`), `confidence` (`confirmed`, `plausible`), nonblank string `title` up to 300 bytes and nonblank string `description`. Optional `path` is a 1 to 4,096 byte string without a leading slash or those controls. Optional `line` requires `path` and an integer from 1 through 9,007,199,254,740,991. Optional `suggested_fix` is a nonblank string. All string limits count UTF-8 bytes. The CLI SHALL NOT infer the outcome, check local path existence or require a match to local Git history.

### Requirement: Upload the supplied review without changing attribution
Refs: D5, D7, D8, D9, D12, G3
`goodflows cr code-reviews upload <file>` SHALL POST the validated JSON snapshot to `change-requests/<N>/code-reviews` under the project's API route without altering the file, including for dirty or historical reviews. Support the full body limit regardless of transport escaping. A new record (201) and an identical replay (200) SHALL both return success with `code_review_uploaded`, `number` and `review` containing the returned summary only. New rounds require a new caller-supplied ID. All three commands SHALL follow the change-requests rules for reporting credentials, `-n/--number`, branch lookup, escaping, `--json` and exit codes. They SHALL NOT answer human reviews or change verdicts.

For all three commands the CLI SHALL read `data` as defined by Web API 1.12.0 `CodeReviewResponse` or `CodeReviewListResponse`. Counts include `blocker`, `should_fix` and `note`. `posted_by` holds separately nullable `user_id` and `key_id`. Public reads null the reviewer, poster and any findings and report. Reject missing or malformed required data and wrong member IDs with exit 1. For both direct and recovered success, require a full unredacted review matching every submitted field except `format`, which Web omits. Ignore object key order and extra server metadata, preserving array order and optional field presence.

### Requirement: Recover an uncertain upload without duplicating evidence
Refs: D6, D7, D8, D11, D12, G3
The CLI SHALL interpret Retry-After as seconds or an HTTP date, wait zero for a past date and one second for missing or invalid guidance. If the delay exceeds ten seconds, stop before recovery with the original ID and instructions to check later.

After lost transport, timeout, HTTP 408, 429 or 5xx on POST, the CLI SHALL honor Retry-After before recovery and GET the same review on the same resolved project and CR. A matching record succeeds as an identical replay. A mismatch fails as a conflict. On a member 404, GET the collection. Only a valid list without the ID permits another POST, with the original snapshot and ID, at most three POSTs total. Reconcile even the last uncertain POST. An inconclusive or redacted lookup, an invalid success response or exhausted attempts SHALL report uncertainty or failure with the original ID and a safe next step. An explicit interruption SHALL stop recovery. Never mint an ID, reselect the branch or reread changed input to retry.

### Requirement: Explain permanent refusals without leaking evidence
Refs: D6, D8, G3
The CLI SHALL stop on permanent failure, including absent routes, forbidden writes, and 409 `review_id_conflict`, `change_request_not_active`, `code_review_limit` (100 records) or `project_archived`. Distinguish these causes when supplied, keep the input intact and direct the caller to inspect conflicts rather than bypass them. A missing route or record SHALL NOT appear as an empty list. Text and JSON errors and logs SHALL omit credentials, review content and raw response bodies.

### Requirement: List code reviews with current coverage
Refs: D5, D9, G3
`goodflows cr code-reviews list` SHALL GET the collection and return `code_reviews` with `number` and `reviews` containing the server summaries newest first, including an empty list. Summary fields are `review_id`, `commit`, `dirty`, `covers_head`, `outcome`, `finding_counts`, `reviewer`, `posted_by` and `inserted_at`. Preserve server values, including redactions. Text SHALL identify each review, outcome, commit, counts, dirty state and server coverage separately.

### Requirement: Read one stored review by ID
Refs: D5, D9, G3
`goodflows cr code-reviews show <review-id>` SHALL GET the collection member with that canonical UUID and return `code_review` with `number` and `review` containing the summary plus `findings` and `report`. Invalid UUID arguments SHALL fail with exit 2 before lookup. Text SHALL distinguish self-reported reviewer from authenticated poster, show commit, dirty state, coverage, outcome and available evidence, and distinguish restricted content from an empty finding list. Both reads SHALL work by number after closure or merge and preserve nulls without filling them from local files.
