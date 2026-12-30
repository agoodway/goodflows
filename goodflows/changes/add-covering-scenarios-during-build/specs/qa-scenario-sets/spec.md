## MODIFIED Requirements

### Requirement: Upload reports the version or that it was already stored
Refs: D3, D10, G2
On success `cr scenarios upload` SHALL exit 0 and emit a `scenario_set` event with `number`, `file`, `source`, `digest`, `scenarios` (the IDs), `version`, `duplicate` (true when the server answered `200`, not `201`) and `stored` (the server's data), and `change_approval` as the server answered it (null when the answer has none) when the upload sent `approval`, or `{"recorded": false, "reason": "server_unsupported"}` when it succeeded only on the retry without `approval`. A `change_approval` with `recorded` false SHALL NOT change the exit code; the text output SHALL name its `reason`, escaped, on a second line with a next step; for `content_differs` that step SHALL fit both a set that only adds scenarios, which a person approves with `goodflows cr scenarios approve`, and an edited set, which needs the change pushed and approved again. When `change_approval` has `recorded` true and a non-empty `added`, the text output SHALL name every added id, escaped. Text output SHALL be `Uploaded <source> set of change request #<n> as version <v> (digest <digest>)`, starting `Already stored:` in place of `Uploaded` for a duplicate.

#### Scenario: First upload
- **WHEN** the server answers `201` with version 1
- **THEN** the text reads `Uploaded intent set of change request #1 as version 1 (digest <sha256 of the file>)`

#### Scenario: Same bytes again
- **WHEN** the same file is uploaded again and the server answers `200` with version 1
- **THEN** `--json` shows `version` 1 and `duplicate` true
