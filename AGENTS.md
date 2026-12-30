<!-- goodflows:formats -->
## File formats

This project lands work through goodflows. Before writing a scenario set, a verify run's run.md, a change
request's claims file, a feature file, or a review policy, run `goodflows schema show <format>` and follow it instead of a
skill's default format:

- Scenario sets: `qa-scenarios/2` (`--source intent` or `--source diff`)
- Verify run notes: `verify-run-notes/1`
- Change request claims: `change-claims/2`
- Feature files: `feature-file/1`
- Review policy (TOML): `review-policy/1`

After writing, run the validator the schema names and fix every error it lists.
<!-- /goodflows:formats -->

## CLI development

- Implement CLI changes in Blood under `cli/src/`. Build from the repository root with `bash scripts/build.sh` and use `./cli/goodflows` for this checkout. See [development setup](docs/development.md) for the compiler and checks.
- Edit bundled skills in `skills/`, not their installed copies. Run `python3 cli/refresh_bundle.py` before rebuilding when embedded resources change.
- Run `./cli/goodflows` for the default checks. Rust is only for the contract tests (`tests/contracts/Cargo.toml`) and the nextest reporter, not the CLI.

## Verification drivers

Drive verification runs on the first of these models the harness reaches:

1. DeepSeek V4.1 Flash, max effort.
2. GPT-6 Luna, high effort.
3. Gemini 4 Neon, low effort.
