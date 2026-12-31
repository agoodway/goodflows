## ADDED Requirements

### Requirement: Select changed paths locally
Refs: D8, G2
`goodflows features affected --base <ref>` SHALL work without config, credentials or a server. It SHALL use the feature directory and validation rules of `features validate`, including repeatable `--dir`. It SHALL consider the net tracked changes from the merge base of the ref and HEAD through the working tree, including staged and unstaged edits, additions, deletions and both sides of renames, plus non-ignored untracked files, relative to the repository root.

### Requirement: Report every affected feature and unmatched path
Refs: D8, D11, G2
The command SHALL match entire paths against indexed feature globs before policy exclusions. `*` and `?` match within a segment and standalone `**` spans zero or more segments. Text and `--json` SHALL identify each matched feature once, its map file and all matching changed paths, plus every unmatched changed path. JSON SHALL emit a `features_affected` event with `affected` entries containing `id`, `file` and `paths`, and `unmapped` as a list of paths. Both lists SHALL be present even when empty.

### Requirement: Distinguish empty results from failed analysis
Refs: D8, G2
The command SHALL exit 0 on successful analysis even with no matches, 2 for invalid usage including an omitted base, and 1 when it cannot complete analysis, including unavailable bases, invalid maps or unsupported globs. Failures SHALL identify the problem and remedy without emitting a successful result.
