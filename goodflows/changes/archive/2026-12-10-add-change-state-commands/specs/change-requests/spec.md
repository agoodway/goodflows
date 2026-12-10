## MODIFIED Requirements

### Requirement: Commands use the reporting project, URL and key
Refs: D1, D3, D4, D6, D7, D8
Every `cr`, `policy`, `features` and `events` command that talks to the server, and `change push`, `change list`, `change show`, `change pull`, `change versions`, `change delete`, `change status`, `change new`, `change move`, `change set`, `change tags`, `change moves`, `change specs push`, and `change archive` and `change validate` without `--local`, SHALL use the config's top-level `[reporting]` block, as `history` does: its `project`, the URL in the variable named by `url_env` and the key in the variable named by `token_env` (`GOODFLOWS_URL` and `GOODFLOWS_API_KEY` by default). Each request SHALL go to `/api/v1/projects/<project>/...` with each path segment escaped and the key sent as `Authorization: Bearer <key>`.

#### Scenario: Key and path
- **WHEN** `[reporting]` names project `goodcases`, `GOODFLOWS_API_KEY` is `sk_test` and `goodflows cr ready -n 4` runs
- **THEN** it sends `POST /api/v1/projects/goodcases/change-requests/4/ready` with header `authorization: Bearer sk_test`

#### Scenario: A branch name is escaped
- **WHEN** the current branch is `feat/login` and a command looks up its change request
- **THEN** the query string carries `source_branch=feat%2Flogin`

### Requirement: Known 409 conflicts are rewritten into next steps
Refs: D11, D23, D31
A `409` whose body's `errors` the command recognizes SHALL replace the generic message with one saying what to do; any other `409` SHALL keep the generic message. Git facts with `errors.detail` `Different Git facts are stored for this head and target` and claims with `Different claims are stored for this head` SHALL be rewritten, naming the first 12 characters of HEAD. `cr open --change` or `cr reopen` answered with `errors.error` `change_not_approved` SHALL be rewritten to name the change and its state and say to approve the change first (for `cr reopen`, whose refusal names no change, after one read of the change request to learn the change it links), and `cr open --change` answered `change_done` SHALL be rewritten too. `cr open --change` answered `404` with `errors.error` `change_not_found` SHALL exit 1 with a message of its own.

#### Scenario: Moved merge base
- **WHEN** `cr claims --no-fetch` posts Git facts and gets `409` with `{"errors":{"detail":"Different Git facts are stored for this head and target"}}`
- **THEN** it exits 1 with `cr claims failed: Git facts for HEAD <12 chars> against main were already reported with a different merge base; make a new commit (or retarget) and report again`

#### Scenario: Different claims for the head
- **WHEN** the claims upload gets `409` with `errors.detail` `Different claims are stored for this head`
- **THEN** the message is `<command> failed: different claims are already stored for HEAD <12 chars>; claims are fixed per head, so commit the change, update the file's head to the new HEAD, and upload again`
