---
format: goodflows-verification/1
change: add-intent-approval-from-change
base: 2efaf65ca41bd7dcc7a4534d22a24d6bb36e7016
deltas:
  "goodflows-changes": c856e8a4e5c929424f15794aa98e09d8f1e16f40ca1bd4256fa96312ecaa2117
  "qa-scenario-sets": 9bd785a588082bb05b7286768923f0e31b81abb823bd9a689307716d4c35407a
files:
  "skills/gf-change-build/SKILL.md": 7c763c0d7ebedb222953134c7ac36d802c6bb22ba3bf2e510c890aec829efe87
  "skills/gf-change-build/build-prompt.md": f1d7c82a752541772ab42ce1bccfaf41f1f4d2c2fa36b4bb40611e160d607742
  "skills/gf-change-build/fix-prompt.md": 9486773260f5fcb8420a873a79b3bf7516512db3159f77af584e2d169fb9f716
  "skills/gf-change-build/ship-prompt.md": 342edc76e5e1dc407f2bee1d8b45feef25bdb47120e85aa78a6dd2dbb54930f8
  "skills/gf-change-land/SKILL.md": 8d66f1561d34ba9306c8c21069dbc2d058488c689843ada7505517ebc1ec9a7d
  "skills/gf-change-write/SKILL.md": 2a64e3b91a5df283bcb1768ed95785b89ead4aa745de2e75d8bad8a5e16ccdcb
  "src/agents_guide.md": 482cdaa21f09fe66e88a6c4dde5d0010e3e74e9908bba4925b02f1b8a268a938
  "src/change_requests/markdown.rs": 0b17f898626928d4033846ff261c8a414d9fe7cff891e1bd2a7dde3c2d75cbc5
  "src/change_requests/mod.rs": ebfb42dbb9701251bf8aa54ecbe6d285f58dc1b1aa58edf3094c6db17eb71fde
  "src/change_requests/stored.rs": 6c204276c1d4082cc97ccc8c3cd97a2941b39bc7ab9ca07b69576d0e2998857f
  "src/output/change_requests.rs": 7012eb20fd123541490d5f90aaa2c9ba387ea3f77cf7a334f53b970ebd422791
  "tests/change_requests.rs": 0a24aa4b249456f6a2a479e8c7c00d94409ab258e14ccef96e06947e619d3c35
open: []
---

# Verification: add-intent-approval-from-change

Base 2efaf65. The full check gate (fmt, clippy, test, doc) passed locally with `goodflows run --no-history`.

## What was checked

- **Upload approval (scenarios 1 to 5).** `intent_set_upload_asks_for_approval_from_an_approved_change` in `tests/change_requests.rs` drives the built CLI against a mock server: an archived change whose `qa-scenarios.md` matches is pushed (`POST /changes`) before the set, the set carries `approval: "change"`, and the event reports `recorded` with the pushed version; `digest_rejected` and an unknown reason are shown as sent and the command exits 0; a server that answers 422 gets exactly one more upload without the field, and one that ignores the field reports `server_unsupported`; edited bytes (`content_differs`), a proposed change (`change_not_approved`) and a missing change (`change_not_found`) send neither the push nor the field. The other 43 change request tests pass unchanged, including the byte-for-byte upload test.
- **Skills and guide (scenarios 6 and 7).** Read back gf-change-build (Who owns the spec, build, fix and ship prompts, final report), gf-change-land (channel `change`, set approval only on `scenario_set_approval`) and gf-change-write (later edits, next steps), and the build-edit paragraph of `goodflows agents`; `tests/agents.rs` and `tests/schema.rs` pass.

## Not verified

- No run against a goodflows_web with the `approval` field: the server change is not pushed yet, and this orb has no goodflows_web checkout. The older-server fallback is checked against the production server when this change request uploads its own intent set.
