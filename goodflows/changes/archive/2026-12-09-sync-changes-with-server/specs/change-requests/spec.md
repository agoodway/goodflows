## MODIFIED Requirements

### Requirement: Commands use the reporting project, URL and key
Refs: D10, D6, D7
Every `cr`, `policy`, `features` and `events` command that talks to the server, and `change push`, `change list`, `change show`, `change pull`, `change versions`, `change delete`, `change status`, `change new` and `change archive` without `--local`, SHALL use the config's top-level `[reporting]` block, as `history` does: its `project`, the URL in the variable named by `url_env` and the key in the variable named by `token_env` (`GOODFLOWS_URL` and `GOODFLOWS_API_KEY` by default). Each request SHALL go to `/api/v1/projects/<project>/...` with each path segment escaped and the key sent as `Authorization: Bearer <key>`.

#### Scenario: Key and path
- **WHEN** `[reporting]` names project `goodcases`, `GOODFLOWS_API_KEY` is `sk_test` and `goodflows cr ready -n 4` runs
- **THEN** it sends `POST /api/v1/projects/goodcases/change-requests/4/ready` with header `authorization: Bearer sk_test`

#### Scenario: A branch name is escaped
- **WHEN** the current branch is `feat/login` and a command looks up its change request
- **THEN** the query string carries `source_branch=feat%2Flogin`

### Requirement: JSON output is one event
Refs: D22
With `--json`, a command SHALL print exactly one JSON object on one stdout line: its result event with `type` and `schema_version` `1`, or the version a command's own capability gives, or on failure an `error` event with `code` and `message` and `schema_version` `1`. Text output SHALL go to stdout for results and to stderr, prefixed `Error: `, for failures. Values from the server or a file SHALL be printed with control characters escaped.

#### Scenario: Failure as JSON
- **WHEN** `goodflows --json cr status -n 3` cannot reach the server
- **THEN** stdout is `{"code":"runtime","message":"cr status failed: could not reach the server","schema_version":1,"type":"error"}` and it exits 1
