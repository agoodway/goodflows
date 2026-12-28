## ADDED Requirements

### Requirement: Upload retries without approval when the server refuses it
Refs: D1, D2, G1, A1
When the server answers HTTP 400 or 422 to a `cr scenarios upload` that carried `approval`, the CLI SHALL send the same upload once more, with the same `content` and `sections` and without `approval`. When that upload succeeds, the command SHALL report it as *Upload reports the version or that it was already stored* says. When it fails, its failure SHALL be the command's error. Any other refusal of an upload that carried `approval` SHALL be the command's error with no retry, and an upload without `approval` SHALL never be retried.

## MODIFIED Requirements

### Requirement: Upload sends the set file byte for byte
Refs: D1
`goodflows cr scenarios upload [FILE]` SHALL read FILE as bytes and MUST send them unchanged as `content` in `POST /api/v1/projects/{project}/change-requests/{number}/scenario-sets`, with JSON body `{content, sections}`, adding `approval` `"change"` exactly when the file's front matter `source` is `intent` and the change request has a `change_id`, as the branch's listing shows it, or one read of the change request when `--number` picks it, except on the retry that *Upload retries without approval when the server refuses it* describes; a diff set reads nothing more. It MUST NOT normalize line endings, trailing whitespace or the final newline. A file that is not UTF-8 SHALL be refused with `<file> is not UTF-8`. The change request is picked as the change-requests capability specifies.

#### Scenario: CRLF and trailing spaces are kept
- **WHEN** `qa.md` uses CRLF line endings and its title line is `# QA: add-login  ` with two trailing spaces, and the user runs `goodflows cr scenarios upload qa.md --json` on a branch whose draft change request is 7
- **THEN** the CLI posts to `/api/v1/projects/goodcases/change-requests/7/scenario-sets` and the body's `content` equals the file's bytes, CRLF and trailing spaces included

### Requirement: Upload reports the version or that it was already stored
Refs: D1, D3
On success `cr scenarios upload` SHALL exit 0 and emit a `scenario_set` event with `number`, `file`, `source`, `digest`, `scenarios` (the IDs), `version`, `duplicate` (true when the server answered `200`, not `201`) and `stored` (the server's data), and `change_approval` as the server answered it (null when the answer has none) when the upload sent `approval`, or `{"recorded": false, "reason": "server_unsupported"}` when it succeeded only on the retry without `approval`. A `change_approval` with `recorded` false SHALL NOT change the exit code; the text output SHALL name its `reason`, escaped, on a second line with a next step. Text output SHALL be `Uploaded <source> set of change request #<n> as version <v> (digest <digest>)`, starting `Already stored:` in place of `Uploaded` for a duplicate.

#### Scenario: First upload
- **WHEN** the server answers `201` with version 1
- **THEN** the text reads `Uploaded intent set of change request #1 as version 1 (digest <sha256 of the file>)`

#### Scenario: Same bytes again
- **WHEN** the same file is uploaded again and the server answers `200` with version 1
- **THEN** `--json` shows `version` 1 and `duplicate` true
