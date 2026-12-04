## MODIFIED Requirements

### Requirement: The front matter's source names the set
Refs: D1
The CLI SHALL NOT send a source: the server files the upload under the intent or diff set named by the content's `source`. The CLI MUST report that `source` as read from the file. An intent set is written from an OpenSpec change before code, and a diff set is written from the branch's change. The request body SHALL have only `content` and `sections`, plus `approval` when the upload asks the server to approve the set from its change.

#### Scenario: Intent set
- **WHEN** the user uploads `openspec/changes/add-login/qa-scenarios.md` with `source: intent` and the checkout has no change `add-login`
- **THEN** the request body has only `content` and `sections`, and the event's `source` is `intent`

## ADDED Requirements

### Requirement: Upload of an approved change's intent set asks for approval from the change
Refs: D1, D2, D5, D6, G1, A1
When `cr scenarios upload` sends a set whose `source` is `intent` and whose `change` names a change in the checkout, at `goodflows/changes/<id>/` or the one archived directory for that id, whose `change.md` has `status: approved` or `status: archived`, and whose `qa-scenarios.md` has exactly the bytes being uploaded, the CLI SHALL first push that change with the request `goodflows change push <id>` sends, and then SHALL send `"approval": "change"` in the upload body. In every other case it SHALL NOT send `approval`. When the push fails, the CLI SHALL still send the upload with `approval` and SHALL NOT fail because of the push.

### Requirement: Upload reports whether the set was approved from the change
Refs: D3, D9
The `scenario_set` event SHALL carry `change_approval`: null for a diff set or an intent set without `change`, else an object with `requested` (whether `approval` was sent), `recorded` (true only when the server's `change_approval.recorded` is true), `reason` (null when recorded), `change` (the change id) and `change_version` (the version the push stored, or null), plus `change_push_error` with the push's error when the push failed. When the CLI did not ask, `reason` SHALL be `change_not_found`, `change_not_approved` or `content_differs`; when it asked, `reason` SHALL be the server's `change_approval.reason` as sent, whatever its value. Text output SHALL add one line saying the set was approved from the change, or that it was not, with the reason, and that a person approves it with gf-change-land. A reason the CLI does not know SHALL be shown as sent, and the command SHALL still exit 0.

### Requirement: Upload works with servers that do not approve from a change
Refs: D4, A2
When the server refuses an upload that carried `approval` with HTTP 400 or 422, the CLI SHALL send the same upload once more without `approval` and report `reason` `server_unsupported` when that one succeeds; when it fails too, that failure SHALL be the command's error. When the server accepts an upload that carried `approval` but its data has no `change_approval` object, the upload SHALL succeed with `recorded` false and `reason` `server_unsupported`.
