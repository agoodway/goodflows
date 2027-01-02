---
paths:
  - "skills/gf-setup/**"
  - "skills/gf-verify/**"
  - "skills/gf-create-verification/**"
  - "skills/gf-maintain-verification/**"
  - "skills/gf-review/**"
  - "skills/gf-change-build/**"
  - "cli/src/skills.blood"
  - "cli/src/skill_*.blood"
  - "cli/src/verify_*.blood"
  - "cli/src/cr_evidence.blood"
  - "cli/src/review_*.blood"
  - "cli/src/build_publish.blood"
  - "cli/refresh_bundle.py"
---

# Native skill operations

The installed skills use the matching binary to review, recover interrupted work, grade observations and replay policy without a Python runtime.

## Sub-features

- skill-upgrade: preserve custom files when retiring old helpers.
- skill-adoption: preview and append driver instructions with consent, including under a custom project skills root.
- skill-review: use trusted preferences, keep incomplete records visible and retry malformed replies.
- skill-recovery: reconcile an uncertain review before posting again.
- skill-resume: bind proof to the index and current owner.
- skill-replay: explain coverage across a rename.

## How to get to it (user POV)

Run `goodflows skills install --harness amp` or `goodflows skills update`, then follow the installed gf-create-verification, gf-review, gf-change-build, gf-verify or gf-setup examples.

## Driving it with the local CLI fixtures

Build with `bash scripts/build.sh` from the repository root. These Rust tests run `cli/goodflows skills run` in disposable repositories with synthetic replies, only Git on the operation's PATH, and a loopback recorder instead of Web. They need `jq`, Cargo and Rust 1.88 or newer, but no server launch or project key. The runner compiles one suite, then runs the tests whose names match a filter.

- **Upgrade.** Run `cli/sprite-test/run.sh gf_review skills_update_removes_only_untouched_python_helpers`. Check the two originals disappear, the edited and linked files are reported and remain alongside the driver, and version 2 fails before any ledger or HTTP change.
- **Adoption.** Run `cli/sprite-test/run.sh verification_sessions adoption`. Concurrent duplicate requests must preserve the original instructions and append each of eight additions exactly once. Under `tools/.custom/skills` with gf-verify installed, preview must leave the driver absent and consent must create it. Reject missing or mismatched installations, absolute paths, traversal, symlinks and hard links without changing the outside file.
- **Review.** Run `cli/sprite-test/run.sh gf_review review_reads_base_preferences review_scope_hides a_bad_reply_retries`. Check model A without running the job, rejection of invalid preferences, exclusion of only the valid record, and retry of correctness alone. Exhausted challenges must leave no report.
- **Recovery.** Run `cli/sprite-test/run.sh gf_review a_restricted_list_does_not_prove_an_upload_absent`. The hold prevents calls. A 404 and restricted list leave the original ID uncertain without a POST. An empty list permits one byte-identical POST and the next invocation keeps confirmation.
- **Resume.** Run `cli/sprite-test/run.sh verification_sessions proof_is_bound a_resumed_run a_refused_finish`. Identical inputs reuse blue only after checking prerequisites. A second owner fails. Changing only staged bytes forces fresh red evidence without disturbing blue. A resumed report needs a new finish; invalid replacement metadata must leave valid notes reusable.
- **Replay.** Run `cli/sprite-test/run.sh gf_review replay`. Check one file, zero lines, both names and the old-path rule. Ignoring both sides changes coverage without a server request.

## Gotchas

Check that the filter ran the tests you meant: one that matches nothing still passes. Keep the result for each control. These fixtures do not prove agent judgment or real Web delivery. Use [Production review](production-review.md) for those turns.
