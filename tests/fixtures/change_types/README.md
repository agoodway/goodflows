# Shared change type cases (version 3)

What a `goodflows-change/2` change of each type (`feature`, `fix`, `chore`)
must contain, as files and whether they are valid. GoodFlows Web owns these
cases. The goodflows CLI (`agoodway/goodflows`) can keep a byte-for-byte copy
of this directory and compare the digests in `manifest.json`.

Each `cases/T*.json` (`goodflows-change-type-case/1`) holds:

- `files`: the files of the change `change_id`, path within the change to text.
- `type`: the type the change is checked as and the server stores.
- `valid`: whether validation reports no error.
- `error_paths` and `warning_paths`: the files with at least one error or
  warning, sorted, each file once. The wording is each validator's own.

Validate each case in a project that has a specs snapshot (or a
`goodflows/specs/` directory) with no capability in it, no other change and
no artifacts.

`manifest.json` lists the SHA-256 of every case file. Tests read these files
and never rewrite them. To change or add a case, raise `version`, update the
digests and copy the directory to both repositories.
