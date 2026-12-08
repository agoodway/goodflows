# change-validation Specification

## Requirements

### Requirement: change validate checks artifact citations
`goodflows change validate` SHALL treat as a citation each token of a change's `qa-scenarios.md` after its front matter, code fences included, that starts with `artifacts/` and contains `#sha256=`, where a token is a maximal run of characters other than whitespace, parentheses, square and angle brackets, backticks and quotes. It SHALL report an error for a citation that is not `artifacts/<path>#sha256=<64 lowercase hex>` with a path push accepts, that names a file the change does not have, or whose SHA-256 is not that of the file's bytes on disk, the last printing the citation with the file's current SHA-256. It SHALL report an error for each path under `artifacts/` that push would refuse: a segment not matching `[A-Za-z0-9][A-Za-z0-9._-]*`, a path over 512 bytes, or two paths equal ignoring ASCII case, or whose leading folders are equal ignoring ASCII case but not equal. An artifact no scenario cites SHALL be neither an error nor a warning. Its check for leftover markers SHALL skip files under `artifacts/`.
