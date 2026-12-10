## ADDED Requirements

### Requirement: Change request dependencies leave out changes archived as summaries
Refs: D9
When `cr open` and `cr push` set a change request's dependencies from its change's `depends_on`, they SHALL leave out every change archived at the head, reading each entry of `goodflows/changes/archive/` named `YYYY-MM-DD-<change id>` as a directory or with `.md` as that change id, and counting an id once.

## MODIFIED Requirements

### Requirement: cr validate checks files without a server or config
Refs: D16
`cr validate [<path>...]` SHALL send no request and need neither an API key nor `goodflows.toml`. It SHALL print `cr_validation` with `ok` and one entry per path: `file`, `kind` (`claims`, `scenario_set`, `verify_run`, `change_summary` or `unknown`), `ok`, `errors` and `warnings`, and exit 1 when any file has errors, else 0.

#### Scenario: Text summary
- **WHEN** `cr validate n.txt` checks a file without front matter
- **THEN** it prints `failed n.txt (unknown)`, `  error: n.txt: the front matter's format must be change-claims/2, qa-scenarios/2, verify-run-notes/1 or goodflows-change-summary/1`, `1 checked: 0 ok, 1 failed` and exits 1

### Requirement: cr validate finds the checkout's files
Refs: D8
Without paths, `cr validate` SHALL check the branch's claims file and diff set when they exist, each `goodflows/changes/<change>/qa-scenarios.md` except under `archive`, each `.verify/<app>/<run-id>/` folder holding `run.md`, and each `goodflows/changes/archive/<date>-<id>.md` summary file, in that order with sorted directories, shown relative to the working directory. With none found it MUST exit 1 with `found no change request files (...); pass the files to check`.

#### Scenario: Default discovery
- **WHEN** the branch `feat/login` has a claims file and `goodflows/changes/add-login/qa-scenarios.md` exists
- **THEN** `files[0].file` is `.goodflows/change-requests/feat/login/cr.md` and `files[1].file` is `goodflows/changes/add-login/qa-scenarios.md`
