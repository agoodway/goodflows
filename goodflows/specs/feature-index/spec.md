# feature-index Specification

## Purpose

Defines how `goodflows features sync` and `features validate` find the verify skill's feature files, read their front matter, and upload the files with `paths` globs as the project's feature index.

## Requirements

### Requirement: Feature commands find one features directory
`features sync` and `features validate` SHALL read every `--dir` when given, in the order given, reading a directory given more than once (by canonical path) once, at its first position. Otherwise they SHALL use the one `verify-*/features` directory under `.agents/skills`, `.claude/skills` or `.cursor/skills` of the checkout's top level. With none, they SHALL fail with `found no verify-*/features directory in .agents/skills, .claude/skills or .cursor/skills; pass --dir`, and with several, `found several feature directories (<dirs>); pass --dir`.

#### Scenario: Two skills
- **WHEN** both `.agents/skills/verify-web/features` and `.claude/skills/verify-api/features` exist and a user runs `goodflows features sync` without `--dir`
- **THEN** goodflows exits 1 with a message starting `found several feature directories` and sends no request

#### Scenario: Two directories
- **WHEN** a user runs `goodflows features sync --dir app/apps/shop/verify --dir .claude/skills/verify-goodbase/features`
- **THEN** the files of both directories are read as one set

#### Scenario: Same directory twice
- **WHEN** a user passes `--dir app/apps/shop/verify` twice
- **THEN** its files are read once and no id is reported as shared

### Requirement: Feature files are read from their front matter
Every `.md` file in the directory except `README.md` (any case) SHALL be a feature file. Its YAML front matter MAY set `id` (default: the file name without `.md`), `title` (default: the body's first `# ` heading, else the id) and `paths`, a list of glob strings. `id` MUST be a nonempty string, `title` a string, and `paths` a list of strings.

#### Scenario: Defaults
- **WHEN** `sign-in.md` has front matter `paths: ["lib/login/**", "lib/session.ex"]` and the heading `# Sign in`
- **THEN** it reads as id `sign-in`, title `Sign in`, paths `["lib/login/**", "lib/session.ex"]`

#### Scenario: Wrong types
- **WHEN** `c.md` has front matter `id: [x]` and `paths: lib/**`
- **THEN** its problems are `<file>: id must be a nonempty string` and `<file>: paths must be a list of globs`

### Requirement: The directory needs distinct ids and some paths
Among files with `paths`, in one directory or across every directory read, no two SHALL share an id: each shared id is the problem `feature id <id> is used by <file> and <file>; give each file its own id`, naming the files in the order read. No directory overrides another. When no file has `paths` and every directory could be read, the problem SHALL be `no feature file in <dirs> has paths globs in its front matter; nothing to sync`, with the directories joined by ` or `.

#### Scenario: Shared id
- **WHEN** `a.md` and `b.md` both set `id: login` and have `paths`
- **THEN** the directory has the problem `feature id login is used by <a.md> and <b.md>; give each file its own id`

#### Scenario: Shared id across directories
- **WHEN** `.claude/skills/verify-goodbase/features/members.md` and `app/apps/shop/verify/members.md` both have `paths`, and both directories are passed in that order
- **THEN** the problem is `feature id members is used by <upstream members.md> and <product members.md>; give each file its own id`, and `features sync` exits 1 with no request sent

### Requirement: features sync uploads the files with paths
`goodflows features sync` SHALL send `POST feature-index` with `{"features": [{"id", "title", "paths"}, ...]}` for the files with `paths`, in `--dir` order and file name order within each directory, and skip files without `paths`. A directory, or an entry of it, that can't be read SHALL be the directory problem `could not read <dir>: <error>; check that the directory exists and can be read`, and goodflows still reads the other directories. A `.md` file other than README that is not a readable regular file, such as a dangling symlink, SHALL be the file problem `could not read <file>: <error>; fix or remove the file`. Any problem in a file or the directories SHALL fail with every problem listed and exit 1, with no request sent.

#### Scenario: One file skipped
- **WHEN** the directory has `README.md`, `sign-in.md` with paths and `api-keys.md` without
- **THEN** the body is `{"features": [{"id": "sign-in", "title": "Sign in", "paths": ["lib/login/**", "lib/session.ex"]}]}` and `api-keys` is skipped

#### Scenario: Problems stop the upload
- **WHEN** two files with paths share the id `login`
- **THEN** `features sync` exits 1, its error output contains `feature id login is used by`, and no request is sent

#### Scenario: Directory order
- **WHEN** `--dir app/apps/shop/verify` holding `orders.md` comes before `--dir .claude/skills/verify-goodbase/features` holding `members.md`
- **THEN** the body lists `orders` before `members`

### Requirement: features sync prints the new index version
`features sync` SHALL print `Feature index version <v>: <n> features (<ids>)`, then `Skipped, no paths in front matter: <ids>` when files were skipped. With `--json` it SHALL print `{"type": "feature_index", "dirs", "version", "features": [<ids>], "skipped": [<ids>]}`, where `dirs` lists the directories read, plus `dir`, a string, when exactly one was read.

#### Scenario: JSON output
- **WHEN** the server answers `201` with version 4 and `api-keys` was skipped
- **THEN** the event has `version` `4` and `skipped` `["api-keys"]`

#### Scenario: JSON output for two directories
- **WHEN** a sync reads two directories
- **THEN** the event's `dirs` lists both in `--dir` order and the event has no `dir`

### Requirement: features validate checks without a server
`goodflows features validate` SHALL check the same files and directory rules as `features sync` without an API key, `goodflows.toml` or a request. It SHALL report each file as ok or failed with its errors, warn `<file>: no paths globs in the front matter, so features sync skips it` for a file without `paths`, and exit 1 when any file or the directory has errors, else 0.

#### Scenario: Warning only
- **WHEN** `d.md` has no `paths`, and every other file is valid with `paths` and a distinct id
- **THEN** `features validate` exits 0, `d.md` is ok with that warning, and `skipped` is `["d"]`

#### Scenario: Errors exit 1
- **WHEN** `c.md` has `id: [x]`
- **THEN** `features validate` exits 1 and `c.md` is reported failed

### Requirement: features validate prints a summary
The text output SHALL print `ok    <file>` or `failed <file>` per file, each error as `  error: ...` and warning as `  warning: ...`, directory errors as `error: ...`, and `<n> checked: <ok> ok, <failed> failed`, adding `; the files together have errors` when the directories have errors. With `--json` it SHALL print `{"type": "feature_validation", "dirs", "ok", "features", "skipped", "files", "errors"}`, plus `dir`, a string, when exactly one directory was read.

#### Scenario: Shared id summary
- **WHEN** four files are checked, one failed, and two files share an id
- **THEN** the last line is `4 checked: 3 ok, 1 failed; the files together have errors`

### Requirement: Select changed paths locally
`goodflows features affected --base <ref>` SHALL work without config, credentials or a server. It SHALL use the feature directory and validation rules of `features validate`, including repeatable `--dir`. It SHALL consider the net tracked changes from the merge base of the ref and HEAD through the working tree, including staged and unstaged edits, additions, deletions and both sides of renames, plus non-ignored untracked files, relative to the repository root.

### Requirement: Report every affected feature and unmatched path
The command SHALL match entire paths against indexed feature globs before policy exclusions. `*` and `?` match within a segment and standalone `**` spans zero or more segments. Text and `--json` SHALL identify each matched feature once, its map file and all matching changed paths, plus every unmatched changed path. JSON SHALL emit a `features_affected` event with `affected` entries containing `id`, `file` and `paths`, and `unmapped` as a list of paths. Both lists SHALL be present even when empty.

### Requirement: Distinguish empty results from failed analysis
The command SHALL exit 0 on successful analysis even with no matches, 2 for invalid usage including an omitted base, and 1 when it cannot complete analysis, including unavailable bases, invalid maps or unsupported globs. Failures SHALL identify the problem and remedy without emitting a successful result.
