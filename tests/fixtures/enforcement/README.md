# Shared enforcement acceptance cases (contract v1)

These are the canonical E01–E36 fixtures of the
[GoodFlows enforcement contract, v1](https://ampcode.com/artifacts/goodflows-enforcement-contract-aec05d55-fa9a-4353-81c4-7eb0a31067aa?version=1).
GoodFlows Web owns them. The goodflows CLI keeps a byte-for-byte copy in
`tests/fixtures/enforcement/`; compare `manifest.json` digests before
integrating.

- `cases/E01.json` … `cases/E36.json`: one case each (`goodflows-enforcement-case/1`).
  `cli` holds a config, arguments and the expected exit, record and delivery.
  `web` holds complete schema-1 upload bodies, review policies and the steps
  to replay, with the expected HTTP status, error path and verdict evidence.
- `manifest.json`: the SHA-256 of every case file, the shared conventions
  (producer kinds, evidence states, unqualified details, rule names on the
  head and on a merge resolution).

Tests read these files and never rewrite them. To change a case, change
the contract version, regenerate every file, and send both repositories
the new manifest digest.
