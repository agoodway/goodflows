# file-schemas Specification

## Requirements

### Requirement: schema list names every format
`goodflows schema list` SHALL print one entry per format this CLI checks: `qa-scenarios/2`, `verify-run-notes/1`, `change-claims/2`, `feature-file/1`, `review-policy/1` and `goodflows-change-summary/1`, each with its name, newest version, the versions still accepted, the file it applies to, and the command that validates it. It SHALL exit 0.

### Requirement: schema show prints what an agent needs to write the file
`goodflows schema show <format>` SHALL print the format's fill-in template, its field rules, its body rules, its handling rules, and the command that validates it, and exit 0. The field rules SHALL name every key the server accepts for the format. `--source intent` and `--source diff` SHALL pick the variant of `qa-scenarios/2`; the intent variant has `change`, `specs`, `covers` and `coverage`, the diff variant `branch`, `base`, `revision` and `regressions`. Each validate command is `goodflows cr validate <path>`, `goodflows features validate` for `feature-file/1`, or `goodflows policy set <file>` for `review-policy/1`, which the server checks. The `review-policy/1` template SHALL be TOML holding every setting at its version 0 value, and its field rules SHALL name every section and key the server accepts, including `[review]` with `carry = "identical_diff"` in the template and a field rule that `review.carry` is `identical_diff` or `unchanged_items`, defaults to `identical_diff`, and that any other value is refused on `policy.review.carry` with `must be identical_diff or unchanged_items`, and `coverage.ignore_paths` at version 0's list in the template with a field rule saying it leaves files out of the feature mapping only, and a field rule for the built-in `paths` rule: every project, new or existing, has glob `goodflows.toml` with outcome `needs_review` even with no or unrelated `[[paths]]`, matching only the root `goodflows.toml` and a rename whose old or new path is `goodflows.toml`, outside the document and the 100 entries; an entry whose glob is exactly `goodflows.toml` replaces it with that entry's outcome, `needs_review`, `blocked` or `ignore`, and the same rename matching, and any other matching glob adds its outcome. The template SHALL hold no `paths` entry. With `--json`, it SHALL print one JSON event with `syntax` (`markdown`, or `toml` for `review-policy/1`), `template` (the file's text as one string), `fields`, `body` and `handling` (lists of strings) and `validate` (a string), and no JSON Schema.

### Requirement: schema names and sources are checked
A format MAY be named with or without its version; without it, the newest version is meant. An unknown name, a version the CLI does not accept, `--source` on a format without variants, and `qa-scenarios/2` without `--source` SHALL each exit 2 with a usage error that names what is accepted, and print no schema.

#### Scenario: Missing source
- **WHEN** a user runs `goodflows schema show qa-scenarios/2`
- **THEN** goodflows exits 2 and the error names `--source intent` and `--source diff`

### Requirement: schema works without a server or config
`goodflows schema` SHALL read no `goodflows.toml`, need no API key, and send no request.

### Requirement: Each template passes its validator once filled
Each template `schema show` prints, with its placeholders filled in, SHALL pass the validator it names: `cr validate` for a scenario set or claims file, `cr validate` on a run folder whose `scenarios.md` is a filled scenario set for `verify-run-notes/1`, and `features validate` for a feature file. A filled claims template SHALL get no warning besides one about its `head`.

### Requirement: skills install writes a formats block into AGENTS.md
`goodflows skills install` SHALL write a block that starts with the line `<!-- goodflows:formats -->` and ends with the line `<!-- /goodflows:formats -->` into `AGENTS.md` in the directory it runs in, creating the file when missing. When the harness it installs for includes claude, it SHALL also write the block into `CLAUDE.md` there in the same way, unless `CLAUDE.md` has a line `@AGENTS.md`. The block SHALL tell agents to run `goodflows schema show <format>` before writing a scenario set, a run's `run.md`, a claims file or a feature file, name each format, including `review-policy/1` for a review policy, and say to run the validator the schema names. When a file already has such a block, a line equal to the start marker followed by a line equal to the end marker with no other start line between, the block SHALL be replaced in place; otherwise it is appended. A marker inside a line, or a start line with no end line, is the project's text. Every byte outside the block SHALL stay as it was. When a file is not UTF-8 text or cannot be written, the command SHALL exit 1 naming the file; the skills it already wrote stay. The `skills_installed` event's `files` SHALL list `AGENTS.md` and `CLAUDE.md` only when the run changed them.

#### Scenario: Rerun keeps the project's text
- **WHEN** `AGENTS.md` holds the project's text, an older goodflows block, and more text after it, and a user runs `goodflows skills install`
- **THEN** the file holds the same text before and after the block, and exactly one current block

#### Scenario: A stray marker is the project's text
- **WHEN** `AGENTS.md` mentions `<!-- goodflows:formats -->` inside a line, or holds that line with no end line, and a user runs `goodflows skills install` twice
- **THEN** the first run appends a block, and after the second the file is unchanged from the first and `files` does not list `AGENTS.md`

### Requirement: Agent guidance points at goodflows schema
The guide `goodflows agents` prints SHALL have a section that says goodflows owns these formats and that `goodflows schema list` and `goodflows schema show <format>` print them. The `gf-change-write` skill SHALL point at `goodflows schema show qa-scenarios/2 --source intent` for the intent set's keys, values and template, and `gf-change-request` at `goodflows schema show change-claims/2` for the claims file's, without keeping their own copy of the key list or the template.

### Requirement: skills install writes the Amp plugin for Amp
When `goodflows skills install` runs for the amp harness, from `--harness amp` or with amp among the harnesses detected from the environment, it SHALL write the Amp plugin bundled in the binary to `.amp/plugins/goodflows.ts` in the directory it runs in, creating `.amp/plugins/` when missing and replacing any existing file, and SHALL list `.amp/plugins/goodflows.ts` in the `skills_installed` event's `files`. The written file SHALL be byte for byte the `.amp/plugins/goodflows.ts` of the source the binary was built from. When no harness is detected, or the harnesses do not include amp, it SHALL NOT write the plugin. When the plugin cannot be written, the command SHALL exit 1 naming the file, and the skills it already wrote stay.

### Requirement: skills update rewrites an Amp plugin the repository has
When goodflows skills are installed in the directory `goodflows skills update` runs in and `.amp/plugins/goodflows.ts` exists there, the command SHALL replace that file with the bundled plugin and list `.amp/plugins/goodflows.ts` in the `skills_updated` event's `files`. When the file does not exist, it SHALL NOT create it. It SHALL NOT read or write any plugin outside that directory, such as in `~/.config/amp/plugins/`; when `.amp/plugins/goodflows.ts` is a symbolic link, install and update SHALL replace the link with a regular file and never write through it. When `.amp` or `.amp/plugins` is a symbolic link that leads out of that directory, install SHALL write no plugin and exit 1 naming `.amp/plugins/goodflows.ts`. Update SHALL do the same when `.amp/plugins/goodflows.ts` exists through that link. When no file exists there, update SHALL write nothing through the link and exit 0. When no goodflows skills are installed, it SHALL exit 2 with `no_skills_installed` and leave the plugin unchanged. When the plugin cannot be written, the command SHALL exit 1 naming the file.

### Requirement: The change summary format is documented and checked
`goodflows-change-summary/1` SHALL be a Markdown file with YAML front matter of exactly `format`, `id` (a change id), `title` (1 to 200 characters), `project`, `version` (a whole number of at least 1), `archived_at` (an RFC 3339 UTC time), `capabilities` (a list of capability names) and optionally `links` under the rules `change validate` applies to `change.md`'s `links`, and a body. `cr validate` SHALL also report an error for a summary under `goodflows/changes/archive/` whose file name is not `<the date of archived_at>-<id>.md`. `goodflows schema show goodflows-change-summary/1` SHALL print its template and rules, naming `goodflows cr validate <path>` as its validator, and its filled template SHALL pass that validator.
