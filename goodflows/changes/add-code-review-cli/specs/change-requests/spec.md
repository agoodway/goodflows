## MODIFIED Requirements

### Requirement: Server errors name the command, status and bounded body
Refs: D6, D8, G3
A non-`2xx` response MUST fail with `<command> failed: <reason> (HTTP <code>)`, where the reason is `redirect not followed` (3xx), `bad request`, `unauthorized`, `forbidden`, `not found`, `not acceptable`, `conflict`, `gone`, `body too large`, `unsupported media type`, `request rejected` (422), `server error` (5xx) or `unexpected response`. Redirects SHALL NOT be followed. The URL and key MUST never appear. For intermediate POST failures and reconciliation responses in code review upload recovery, the recovery rule SHALL decide the final result instead.

#### Scenario: A conflict
- **WHEN** `goodflows cr ready -n 4 --json` gets `409` with body `{"errors":{"detail":"invalid transition"}}`
- **THEN** it exits 1 and the event's `message` is `cr ready failed: conflict (HTTP 409): {"errors":{"detail":"invalid transition"}}`

#### Scenario: Empty body
- **WHEN** `cr ready` gets `404` with an empty body
- **THEN** the message is `cr ready failed: not found (HTTP 404)` with nothing after it

### Requirement: Quoted server bodies are escaped and bounded
Refs: D8, G3
For `cr code-reviews` the CLI SHALL omit raw response bodies, including on lookup failures. For other commands, when a failed response has a JSON body, the message SHALL append `: ` and the body re-serialized as compact JSON, cut to at most 2048 bytes on a character boundary with `…` added when cut, and with control characters escaped. A non-JSON body SHALL be left out. A single server value quoted in a rewritten message SHALL be cut to 256 bytes and escaped, and a null value SHALL read `unknown`.

#### Scenario: Escape sequence in the body
- **WHEN** `cr claims` gets `422` with `{"errors":{"head":["does not match\u001b[2J"]}}`
- **THEN** the message is `cr claims failed: request rejected (HTTP 422): {"errors":{"head":["does not match\u001b[2J"]}}`, with the escape printed as `\u001b`, not sent raw

#### Scenario: Long body
- **WHEN** another command receives a `409` whose body is a JSON string of 3000 `é` characters
- **THEN** the message ends with `…` and is shorter than 2148 bytes

### Requirement: Transport failures have fixed messages
Refs: D6, G3
Except for failures handled by code review upload recovery, a command MUST fail with exit code 1 and `<command> failed: timed out` after 3 seconds to connect or 120 seconds for the exchange, `<command> failed: could not reach the server`, `<command> failed: the response exceeds 16 MiB`, `<command> failed: the server's response is not JSON` for a non-JSON `2xx` body, or `failed: the server's response has no data` when a `2xx` body has no non-null `data`. No request SHALL be retried except under the code review upload recovery rule.

#### Scenario: Unreachable server
- **WHEN** `GOODFLOWS_URL` is `https://127.0.0.1:1` and `goodflows cr status -n 3` runs
- **THEN** it exits 1 with `cr status failed: could not reach the server`

### Requirement: cr validate checks files without a server or config
Refs: D3, D4, G2
`cr validate [<path>...]` SHALL send no request and need neither an API key nor `goodflows.toml`. It SHALL print `cr_validation` with `ok` and one entry per path: `file`, `kind` (`claims`, `scenario_set`, `verify_run`, `change_summary`, `code_review` or `unknown`), `ok`, `errors` and `warnings`, and exit 1 when any file has errors, else 0.

#### Scenario: Text summary
- **WHEN** `cr validate n.txt` checks a file without front matter
- **THEN** it prints `failed n.txt (unknown)`, `  error: n.txt: the front matter's format must be change-claims/2, qa-scenarios/2, verify-run-notes/1 or goodflows-change-summary/1`, `1 checked: 0 ok, 1 failed` and exits 1

### Requirement: cr validate picks each file's kind
Refs: D3, D4, G2
A directory SHALL be a run folder when it holds `run.md`, else an error `<dir> is a directory without run.md; ...`. An explicitly named readable `.json` file SHALL be checked as `code_review`, including malformed JSON. For other files, the kind SHALL come from front matter `format`, else the name (`cr.md`, a name ending `scenarios.md`, `run.md`). A non-`.json` file in a `verify-*/features` directory SHALL fail with `<file> is a feature file; check it with goodflows features validate`. An unreadable file SHALL report `could not read <file>: ...`.

#### Scenario: Missing file
- **WHEN** `cr validate nothere.md --json` runs
- **THEN** the entry has `kind` `unknown`, `ok` false and an error starting `could not read nothere.md` and it exits 1
