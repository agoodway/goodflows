## ADDED Requirements

### Requirement: The change summary format is documented and checked
Refs: D1, D8, D19
`goodflows-change-summary/1` SHALL be a Markdown file with YAML front matter of exactly `format`, `id` (a change id), `title` (1 to 200 characters), `project`, `version` (a whole number of at least 1), `archived_at` (an RFC 3339 UTC time), `capabilities` (a list of capability names) and optionally `links` under the rules `change validate` applies to `change.md`'s `links`, and a body. `cr validate` SHALL also report an error for a summary under `goodflows/changes/archive/` whose file name is not `<the date of archived_at>-<id>.md`. `goodflows schema show goodflows-change-summary/1` SHALL print its template and rules, naming `goodflows cr validate <path>` as its validator, and its filled template SHALL pass that validator.

## MODIFIED Requirements

### Requirement: schema list names every format
Refs: D8
`goodflows schema list` SHALL print one entry per format this CLI checks: `qa-scenarios/2`, `verify-run-notes/1`, `change-claims/2`, `feature-file/1`, `review-policy/1` and `goodflows-change-summary/1`, each with its name, newest version, the versions still accepted, the file it applies to, and the command that validates it. It SHALL exit 0.
