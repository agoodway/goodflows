# config-layers Specification

## Purpose

Defines how one shared config file and two optional layers beside it merge into the config goodflows validates and runs, and how `[reporting]` takes its project from the environment, so a product can ship a config that downstream repositories upgrade without editing it and without reporting to the product's project.

## Requirements

### Requirement: Layers beside the config merge before validation
goodflows SHALL read the config file (`--config PATH`, else `goodflows.toml`, else `.goodflows.toml`) and, when they exist in the same directory, `X.repo.toml` and then `X.local.toml`, where `X.toml` is the config file's name. Each layer MUST parse on its own as a config document, and a layer with an unknown key or a wrong type MUST be a `config_parse` error naming that layer's file. goodflows SHALL validate only the merged result. Relative paths in any layer SHALL resolve from the config file's directory.

#### Scenario: Repo layer adds a job
- **WHEN** `goodflows.repo.toml` defines a job `e2e` that depends on the base job `test`
- **THEN** `goodflows list` lists `e2e` after the base jobs and `goodflows --jobs e2e` runs `test` then `e2e`

#### Scenario: Unknown key in a layer
- **WHEN** `goodflows.local.toml` sets `[settings] paralelism = 2`
- **THEN** `goodflows validate` exits 2 with `config_parse`, and the message names `goodflows.local.toml`

#### Scenario: Layers with --config
- **WHEN** the run passes `--config sub/ci.toml` and `sub/ci.repo.toml` exists
- **THEN** goodflows applies `sub/ci.repo.toml`

### Requirement: Layers merge by key and jobs by name
Tables SHALL merge key by key, recursively. Jobs at the top level and in each workflow SHALL merge by `name`: an existing job keeps its position, and a new name SHALL append after the existing jobs. Every other value SHALL replace the earlier one, including arrays. Setting one of a job's `command`, `steps` or `workflow` SHALL remove the others from earlier layers, and setting one of `[reporting]` `project` or `project_env` SHALL remove the other.

#### Scenario: Overlay replaces one field of a job
- **WHEN** the base job `test` sets `command` and `timeout_secs = 600`, and `goodflows.repo.toml` sets only `command` for `test`
- **THEN** the merged job runs the repo command with a 600-second timeout

#### Scenario: Overlay switches a job to steps
- **WHEN** the base job `build` sets `command` and a later layer sets `steps` for `build`
- **THEN** the merged job has only `steps` and validates

### Requirement: The local layer is skipped in CI and on Sprites
goodflows MUST NOT apply `X.local.toml` when `CI` is set to a value other than empty, `0` or `false` (ignoring case), when `GITHUB_ACTIONS` is `true`, for `run --sprite`, or for `sprite` commands.

#### Scenario: CI run
- **WHEN** `goodflows.local.toml` adds a job and the run sets `CI=true`
- **THEN** the job is not part of the config

### Requirement: Config show reports provenance without secrets
`goodflows config show` SHALL print the merged config. With `--sources` it SHALL also print each layer's state, the layer that set each key, and the reporting project's source. It MUST print the reporting `url_env` and `token_env` only as variable names with whether each is set, and MUST NOT print any environment value other than the project slug.

#### Scenario: Key value set
- **WHEN** `GOODFLOWS_API_KEY` holds `sk_secret_value` and the user runs `goodflows config show --sources --json`
- **THEN** the output does not contain `sk_secret_value`

### Requirement: The reporting project can come from the environment
`[reporting]` SHALL accept `project_env`, an environment variable name, as an alternative to `project`. The merged config MUST set exactly one of them. goodflows SHALL read the variable once at start and treat an empty value as unset. A value that is not a project slug MUST be a `config_invalid` error naming the variable and not its value. No `env` table, `secrets` name or `[sprite] pass_env` entry may name the variable.

#### Scenario: Both set
- **WHEN** the merged `[reporting]` sets `project` and `project_env`
- **THEN** `goodflows validate` exits 2 with `config_invalid`

#### Scenario: Unset project skips uploads but keeps scrubbing
- **WHEN** `[reporting] project_env = "GOODFLOWS_PROJECT"`, the variable is unset, the URL and key are set, and a job lists `reports`
- **THEN** the run makes no request, writes no spool, emits `reporting_skipped` with reason `project_unset`, and the job does not see the API key

#### Scenario: Remote command without a project
- **WHEN** the variable is unset and the user runs `goodflows history list`
- **THEN** goodflows exits 1 with a message naming `GOODFLOWS_PROJECT` and sends no request

### Requirement: Projects declare reviewer preferences offline
The CLI SHALL accept an optional root `[code_review]` table. `providers` is an ordered list drawn from `thread`, `subagent`, `claude`, `grok`, `codex`, `host`. `models` lists exact model identifiers in preference order. Both lists require distinct nonblank strings and at least one entry when present. `effort` accepts `default`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`. `prefer_cross_vendor` is boolean (default true). `fallback` accepts `auto` (default, allow alternatives), `configured` (stay within supplied lists, require at least one global list after merging), or `independent` (require another model in a fresh context for Fresh Eyes and refutation). `timeout_secs` and `max_parallel` are positive integers with defaults 600 and 6. Omitted lists mean automatic selection and omitted effort means model default. The CLI SHALL reject invalid settings with exit 2, including unknown keys, roles, provider names and attempts to configure commands, credentials or spending permission. It SHALL neither resolve models nor contact providers.

### Requirement: Roles override only the preferences they specify
`[code_review.roles.<role>]` SHALL accept only `providers`, `models` and `effort` with the same rules. Roles are `correctness`, `security`, `database`, `architecture`, `frontend`, `accessibility`, `tests`, `documentation`, `fresh_eyes` and `refutation`. Each role inherits omitted preferences from the merged project table. Normal layer ordering, array replacement and local-layer exclusions SHALL apply. `config show --sources` in text and JSON SHALL expose merged declarations and their sources without inventing overrides for absent keys. The CLI SHALL leave configurations without the table unchanged.
