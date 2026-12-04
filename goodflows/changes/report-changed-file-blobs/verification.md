---
format: goodflows-verification/1
change: report-changed-file-blobs
base: cd6f5a7a46ef87969a96c50bdb859eaf58daa8b9
deltas:
  "change-requests": 6d5cac86b213080d0a000ff7bbd578e6871011d5e423f997bf08905947fe2532
files:
  "src/change_requests/git.rs": 6abe1ac7da4f05a4d8c1510c2c634d3ab9960b31a357f90b9612d53622a8e397
  "src/change_requests/mod.rs": 0c96f3f3c3c095bb63bcab5e8dc2d8bf5327fb9e2de2c7fa04fb9fcceb9b0f95
  "tests/change_requests.rs": 032d023461106afe79e2b3793f595efea13b8953396aa5a15e46c8248256c070
open:
  - "test tests/change_requests.rs::facts_keep_the_blob_across_a_rename_without_edits | question | .goodflows/build/report-changed-file-blobs/verify-review-1.md | gs-review would delete it as a duplicate: the open_creates_a_draft test already asserts an unedited rename's blob, and the edited-rename test guards new-id vs old-id. Delete it? | Recommend: delete it"
---

# Verification: report-changed-file-blobs

## What each verifier checked

- **Spec and drift** (verify-specdrift-1.md) traced every requirement in the delta to the code and every behavior in the diff back to a requirement. It found two text issues, spec-1 and drift-1. Fix round 1 resolved both with by: agent decisions D8 and D9, and verify-repair-2.md confirmed the delta now matches the code.
- **Bars** (verify-bars-1.md) checked that the code follows each by: user decision (D1 to D3), the by: agent decisions, the goals and anti-goals, and the left_to_builder bars. For each Must scenario it asked whether the tests fail on a plausible wrong implementation. Fix round 1 resolved its two rows. One row pinned the old-git warning with `assert_eq!`. The other made the `could not read git diff output` errors name the git output at fault and say to report a goodflows bug. verify-repair-2.md then asked for uppercase and non-hex id cases, and fix round 2 added them. A mutation that accepts those ids makes the unit test fail.
- **QA** (verify-qa-1.md, run folder `.verify/goodflows-cli/20261204T124109Z-4452142/`) ran all 8 scenarios through verify-goodflows-cli against goodflows_web 159c8a1, which was main on 2026-12-04. All 8 passed: 6 Must, 1 Should and 1 Could. The CLI talked to a recording proxy that logged each git-facts body. No goodflows_web version accepts `blob` yet, so for scenarios 1, 2, 3, 6, 7 and 8 the proxy played a server that accepts it: it removed `blob` before forwarding and returned the real server's answer. Scenario 4 ran against today's real goodflows_web main, which refuses `blob` with a 422, and the CLI resent without it and succeeded.
- **Review** (verify-review-1.md with gs-review-1.md) found no blocker or should-fix issues. gs-review's second opinion came from a generic subagent. The review proposed deleting the duplicate test `facts_keep_the_blob_across_a_rename_without_edits`. That question is held for a person and is the open item above.
- **Check gate**: `./target/release/goodflows` passed fmt, clippy, test and doc at close.

## Not verified

- Whether goodflows_web accepts `blob`. No server version that accepts it exists yet, so QA checked only what the CLI sends.
- Whether old servers write unknown-field errors as flat `diff.files[<i>]` and `commits[<i>].changed_files[<j>]` keys. gs-review could not check this from this repository. Scenario 4 confirmed the shape for today's goodflows_web main only.
- D7, the release gate. Release waits for the parent thread to confirm the `blob` contract and for goodflows_web's carry-answers change to merge. No code enforces that order.
- No automated test counts git processes per commit. The bars verifier judged "no more git processes per commit" from the code: `--raw` replaced `--name-status`.
