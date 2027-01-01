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

Build with `bash scripts/build.sh` from the repository root. These Python controls run `cli/goodflows skills run` in disposable repositories with synthetic replies, Git but no Python on the operation's PATH, and a loopback recorder instead of Web. No server launch or project key is needed.

- **Upgrade.** Run `python3 tests/gf_build_review.py -v BuildReview.test_install`. Check the two originals disappear, the edited and linked files are reported and remain alongside the driver, and version 2 fails before any ledger or HTTP change.
- **Adoption.** Run `python3 tests/verification_sessions.py cli/goodflows -v Sessions.test_concurrent_additive_migration Sessions.test_custom_project_migration Sessions.test_migration_stays_inside_project_driver`. Concurrent duplicate requests must preserve the original instructions and append each of eight additions exactly once. Under `tools/.custom/skills` with gf-verify installed, preview must leave the driver absent and consent must create it. Reject missing or mismatched installations, absolute paths, traversal, symlinks and hard links without changing the outside file.
- **Review.** Run `python3 tests/gf_review.py -v Review.test_base_preferences_without_jobs_or_workdir Review.test_only_valid_unlinked_records_ignored Dispatch.test_bad_replies_retry_one_assignment`. Check model A without running the job, rejection of invalid preferences, exclusion of only the valid record, and retry of correctness alone. Exhausted challenges must leave no report.
- **Recovery.** Run `python3 tests/gf_build_review.py -v BuildReview.test_restricted_legacy`. The hold prevents calls. A 404 and restricted list leave the original ID uncertain without a POST. An empty list permits one byte-identical POST and the next invocation keeps confirmation.
- **Resume.** Run `python3 tests/verification_sessions.py cli/goodflows -v Sessions.test_staged_identity Sessions.test_resume_requires_new_finish Sessions.test_invalid_refinish_preserves_proof`. Identical inputs reuse blue only after checking prerequisites. A second owner fails. Changing only staged bytes forces fresh red evidence without disturbing blue. A resumed report needs a new finish; invalid replacement metadata must leave valid notes reusable.
- **Replay.** Run `python3 tests/gf_build_review.py -v BuildReview.test_replay`. Check one file, zero lines, both names and the old-path rule. Ignoring both sides changes coverage without a server request.

## Gotchas

Keep the verbose result for each control. These fixtures do not prove agent judgment or real Web delivery. Use [Production review](production-review.md) for those turns.
