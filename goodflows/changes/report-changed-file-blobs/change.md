---
format: goodflows-change/1
id: report-changed-file-blobs
status: approved
size: small
door: one_way
capabilities: [change-requests]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-01a24061-8123-742e-8051-4746150d0c7c"]
goals:
  - {id: G1, text: "Every file entry in a git facts report names the content it has at its head, so goodflows_web can keep a review answer when a file is renamed with the same content, and can tell that a path is unchanged after a merge from main"}
  - {id: G2, text: "The fingerprint warning on old git says only what a missing diff.patch_id costs now: answers do not carry on an identical diff, but still carry across commits that change only docs"}
non_goals:
  - {id: N1, text: "Deciding item ids or which answers carry; goodflows_web owns that"}
  - {id: N2, text: "Changing how diff.patch_id is computed"}
anti_goals:
  - {id: A1, text: "A command failing because the server does not know the blob field yet"}
  - {id: A2, text: "A blob on a deleted file entry, which goodflows_web refuses"}
decisions:
  - id: D1
    question: Where does the file's content identity go, and in what shape?
    answer: "An optional blob on each entry of diff.files and of commits[].changed_files: the git object id of the file at the head, or at that commit for changed_files, as 40 or 64 lowercase hex. git-facts/1 keeps its format name."
    by: user
    why: "Accepted recommendation: the object id comes out of the diff git already runs, so it costs no extra process; goodflows_web's contract matches it."
    rejected: [a separate path to blob map, a sha256 of each file read from disk, only on diff.files]
  - id: D2
    question: Which entries leave blob out?
    answer: "Deleted files and submodules (gitlinks) have no blob. Every other entry, symlinks included, has one."
    by: user
    why: "Accepted recommendation: a deleted file has no content, and goodflows_web refuses a blob on a deleted entry; a submodule's id is a commit, not file content."
    rejected: [an all-zero id for deleted files, a submodule's commit id]
  - id: D3
    question: How does the CLI report to a server that does not accept blob yet?
    answer: "When the server answers 422 with has an unknown field on any diff.files[i] or commits[i].changed_files[j] entry, the CLI removes every blob from the document and sends it once more, without telling the user. The existing patch_id fallback still applies, so one report sends at most three times. Any other failure is not retried."
    by: user
    why: "Accepted recommendation: the same shape as the patch_id fallback, and an old server's unknown-field error names the entry, not diff."
    rejected: [read /api/v1/openapi first, warn on every fallback]
  - id: D4
    question: What does the warning say when git cannot compute diff.patch_id?
    answer: "It keeps its first part and says the head's answers do not carry on an identical diff, instead of saying no answers carry to or from the head."
    by: agent
    why: "goodflows_web's carry-answers-across-doc-only-commits carries answers across commits that change only docs whether or not either head has patch_id, using only commits, merge_base and changed_files, so the old warning would be wrong once it deploys. The server thread asked for this narrowing."
    rejected: [keep the old wording, drop the warning]
  - id: D5
    question: Which 422 answers trigger the blob retry, and what does the retry send?
    answer: "Only an answer whose every error is has an unknown field on a file entry key, or on diff while patch_id is sent, with at least one on a file entry key. The retry drops blob, and patch_id when diff was named, and changes nothing else in the posted body."
    by: agent
    why: "Found in review: a rule keyed on any file entry error would retry an answer that also refuses something else. Dropping both fields in one retry keeps a fully old server at two requests, and changing nothing else keeps any fields other changes add to the body, such as add-change-request-head-attribution's links and agent."
    rejected: [retry when any error names a file entry, strip blob and patch_id in separate retries always]
  - id: D6
    question: What happens when blob pushes a large report over the server's body limit?
    answer: "Nothing new: a 413 is not retried and fails as it does today."
    by: agent
    why: "Found in review: blob adds about 50 bytes per entry, so only reports with roughly 100,000 entries come near the 16 MiB limit, and the server owns that limit."
    rejected: [retry a 413 without blob]
  - id: D7
    question: When may this change ship, given that D4's wording is only true once the server carries across doc-only commits?
    answer: "Only after the parent thread confirms the blob contract and goodflows_web's carry-answers-across-doc-only-commits has merged."
    by: agent
    why: "Found in review: a CLI released first would tell users on old git that only identical-diff carry is lost while no answers carry at all."
    rejected: [hedge the warning for both server versions]
  - id: D8
    question: What happens when git prints an object id the CLI cannot use, or a diff line it cannot read?
    answer: "The report fails before anything is sent, with an error that names the git output it could not read and says to report a goodflows bug with the output of git --version. An abbreviated or uppercase id is never sent."
    by: agent
    why: "Found while building: reading blob from git diff --raw adds a way for the report to fail that no requirement stated, and the old error said neither which output was unreadable nor what to do next. With --no-abbrev git always prints full ids, so this only fires on a git bug or an unexpected git."
    rejected: [send the id as git printed it, leave blob out of that entry and report anyway]
  - id: D9
    question: Does the rule that other 422 answers get no blob retry stop the diff.patch_id fallback?
    answer: "No. A 422 that does not qualify gets no blob retry, but the diff.patch_id fallback still applies to it as before."
    by: agent
    why: "Found while building: the text said such a 422 SHALL NOT be retried at all, yet the unchanged patch_id fallback, which D3 keeps, still resends a 422 that names an unknown field on diff alongside other errors."
    rejected: [narrow the patch_id fallback to match]
left_to_builder:
  - "The new ending of the patch_id warning, with the bar that it says only identical-diff carry is lost and does not say that no answers carry."
  - "How the object ids are read from git, with the bar that they are full ids whatever core.abbrev or other git config the user has, and that a report costs no more git processes per commit than today."
  - "Wording of errors a person reads, with the bar that each names the input or state at fault and what to do next."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test."
---

## Why

Review answers reset whenever a change request gets a new head. Two of the causes are a migration rename that changes a `path_match` item id, and merging main to resolve a conflict. goodflows_web will key `path_match` item ids on the glob plus the file's content, and will use per-file content to show that a path did not change after a merge from main. It needs each file's content identity from the client, because the server has no checkout.

## Context

`goodflows cr open`, `cr claims` and `cr push` report `git-facts/1` from `src/change_requests/git.rs` (`facts`). File entries come from `git diff -M --name-status` joined with `--numstat`, for the whole diff and for each commit against its first parent. `diff.patch_id` is sent when git 2.41 or later computes it; a server that refuses it answers 422 with `has an unknown field` on `diff`, and the CLI resends without it.

goodflows_web's thread (T-01a24061-417f-7453-99cb-b39c10e1449f) owns the contract. It agreed to `blob` as written here, and a re-report that differs only by `blob` counts as the same report. An old server's refusal of an unknown key inside a file entry lands under the entry's key, such as `diff.files[0]` or `commits[2].changed_files[0]`, with `has an unknown field`.

This change is built but not shipped until the parent thread confirms the server contract and goodflows_web's carry-answers-across-doc-only-commits has merged, since the narrowed warning is only true once it has.

The proposed change `add-change-request-head-attribution` also modifies "Git facts describe HEAD against the target", from a version of it that predates `diff.patch_id`. This change does not wait for it; whichever lands second rebases its delta on the durable text.

## Approaches

1. Add `blob` to each file entry. Picked: no extra git process and no duplicated paths.
2. A separate map from path to object id beside `diff.files`. Repeats every path and needs its own limits.
3. A sha256 of each file's bytes. Needs a read of every changed file at every commit, and git already names the content.
