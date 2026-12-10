---
format: goodflows-change/2
id: archive-changes-to-summary
size: project
door: one_way
capabilities: [stored-changes, file-schemas, change-requests, goodflows-changes, change-validation]
depends_on: [add-change-state-commands]
goals:
  - {id: G1, text: "Archiving a change leaves only a summary file in the repository, and the server holds the full archived version"}
  - {id: G2, text: "An agent finds any archived change on the server from its summary"}
  - {id: G3, text: "A repository without a server can still archive, with --local"}
non_goals:
  - {id: N1, text: "Turning the existing archive directories into summary files"}
  - {id: N3, text: "Archiving a change again after its summary is committed; archive, pull and new keep refusing the id and name the summary (tbrewer, Q15)"}
  - {id: N2, text: "Updating gf-change-build, gf-change-land, gf-change-merge, gf-change-request and gf-change-write to read summaries; run-gf-skills-on-server-changes does it"}
anti_goals:
  - {id: A1, text: "A change deleted from the repository that the server does not hold as an archived version"}
  - {id: A2, text: "A half-written archive that a rerun cannot finish"}
decisions:
  - id: D1
    question: What does the summary file hold?
    answer: "Front matter with format goodflows-change-summary/1, id, title, project (the reporting project), version (the archived version on the server), archived_at (UTC), capabilities (those its deltas touched) and links when change.md had them; a body of one line naming goodflows change show <id> --version <N>. No Why text"
    by: user
    why: "Accepted recommendation (Q1), following R6: the repository carries no copy that can go stale"
    rejected: ["add the one-line Why"]
  - id: D2
    question: Where does the summary live?
    answer: "goodflows/changes/archive/<UTC date>-<id>.md, beside the dated directories"
    by: user
    why: "Accepted recommendation (Q2): every archived change lists in date order"
    rejected: []
  - id: D3
    question: Which base does the archive push name?
    answer: "The server's latest version, read just before sending, not the sync record. A version_conflict exits 1 and changes nothing"
    by: user
    why: "Accepted recommendation (Q3): once a change is in progress only the archive push writes to it, and a build's edits leave the copy ahead"
    rejected: ["the sync record's version"]
  - id: D4
    question: What does the archive push carry, and when does the checkout change?
    answer: "The whole directory as on disk, with verification.md and every artifact, and archive: true; artifacts upload and commit as change push does. The checkout changes only after the server stores the archived version. A refusal exits 1 naming the server's reason, listing the errors for change_invalid, and changes nothing locally"
    by: user
    why: "Accepted recommendation (Q4): a failed push must leave the change where it was"
    rejected: []
  - id: D5
    question: What does a rerun do after a half-finished archive?
    answer: "When the server has an archived version and goodflows/changes/<id>/ still exists, archive compares the latest archived version's files and artifacts with the directory. When they match it skips the push and finishes the local step, unless the change is abandoned, which exits 1. When they differ and the change is in_progress or in_review it sends the archive push, storing a new archived version; in any other state it exits 1 naming the files and changes nothing"
    by: agent
    why: "tbrewer's Q5 answer refused every difference, but the server accepts a later archive push while a re-approved change is in progress again, so that refusal would block it for good; archive stays safe to run again after a crash"
    rejected: ["refuse whenever the files differ"]
  - id: D6
    question: What does change_archive carry?
    answer: "id, version (null with --local), path (the summary file, or the directory with --local) and the merged specs as today"
    by: user
    why: "Accepted recommendation (Q6)"
    rejected: []
  - id: D7
    question: Can the local step be half done?
    answer: "No: writing the specs, deleting the directory and writing the summary land together or leave the checkout as it was"
    by: user
    why: "Accepted recommendation (Q7)"
    rejected: []
  - id: D8
    question: How are summary files checked?
    answer: "goodflows schema list and show cover goodflows-change-summary/1; cr validate checks a summary file, and without paths checks every summary under goodflows/changes/archive/; change validate with no id still skips archive/"
    by: user
    why: "Accepted recommendation (Q8)"
    rejected: []
  - id: D9
    question: Which readers accept both archive shapes?
    answer: "Change request dependencies from depends_on, the specs snapshot's archived ids, change pull's refusal and change new's refusal treat <date>-<id>.md as <date>-<id>/, each id counted once"
    by: user
    why: "Accepted recommendation (Q9)"
    rejected: []
  - id: D10
    question: What does --local archive leave?
    answer: "The full directory at goodflows/changes/archive/<date>-<id>/ as today, with no summary and no request"
    by: user
    why: "Accepted recommendation (Q10), approach A: a repository without a server keeps its only copy"
    rejected: []
  - id: D11
    question: What if two commands archive or sync the same change at once?
    answer: "change archive takes the per-change lock push, pull, new and delete take; a second command exits 1 and changes nothing"
    by: user
    why: "Accepted recommendation (Q11)"
    rejected: []
  - id: D12
    question: What if the checkout already archived the id?
    answer: "With a summary or archive directory for the id and no goodflows/changes/<id>/, archive exits 1 saying it is already archived, naming the file, and sends nothing"
    by: user
    why: "Accepted recommendation (Q12)"
    rejected: []
  - id: D13
    question: Does archive get new limits?
    answer: "No: the archive push uses change push's timeouts, upload retries and size handling"
    by: user
    why: "Accepted recommendation (Q13)"
    rejected: []
  - id: D14
    question: What does the agents guide say?
    answer: "It describes the two archive shapes, the summary's fields, and that change show <id> --version <N> reads a summarized change"
    by: user
    why: "Accepted recommendation (Q14): skills read the guide"
    rejected: []
  - id: D15
    question: Which version does the summary's body line name?
    answer: "The archived version the server stored, the same as its version field"
    by: agent
    why: "A skill reading the summary then needs nothing else from the repository"
    rejected: []
  - id: D16
    question: What kind does cr validate give a summary file?
    answer: "change_summary; the unknown-format error lists goodflows-change-summary/1 beside the other formats"
    by: agent
    why: "kind is parsed by programs, so the new value must be named"
    rejected: []
  - id: D17
    question: What happens to the sync record, and what does change status say about an archived id?
    answer: "The local step deletes .goodflows/changes/<id>.json. change status <id> with no directory and an archive entry for the id reports sync archived, local_version null"
    by: agent
    why: "A leftover record would read as ahead or unknown for a change that has no directory"
    rejected: []
  - id: D18
    question: Which validation gates an archive in server mode?
    answer: "The archive push's own change_invalid gate; archive sends no separate validation request. --local keeps the offline checks"
    by: agent
    why: "The push gate also accepts the snapshot the approval was checked against, which the validate route does not, so a separate call would refuse archives the server allows"
    rejected: ["validate through the route first"]
  - id: D19
    question: Where do the summary's date, archived_at and title come from?
    answer: "The date and archived_at come from the archived version's pushed_at in UTC, so a rerun writes the same name; title comes from the server's change. cr validate reports an error for a summary under archive/ whose name is not <archived_at date>-<id>.md"
    by: agent
    why: "Readers trust the file name, so a mismatched name would silently drop the wrong dependency"
    rejected: ["the local clock"]
  - id: D20
    question: In what order does the local step write, and what if it is killed?
    answer: "It writes the specs and the summary, then deletes the directory and the sync record. When the directory still matches the server's archived version and a summary naming that version exists, a rerun sends nothing and finishes the deletes"
    by: agent
    why: "A SIGKILL cannot be made atomic across files, so the order leaves only states a rerun can finish"
    rejected: []
  - id: D21
    question: Does path replace archived_to in change_archive?
    answer: "Yes; archived_to goes and path has no trailing slash"
    by: agent
    why: "No skill parses archived_to, and two fields for one path would drift"
    rejected: []
  - id: D22
    question: What if goodflows/changes/<id>/ exists beside an archive entry for the id?
    answer: "Archive exits 1 naming the entry and changes nothing, in both modes, unless the rerun rule of D20 applies"
    by: agent
    why: "It would otherwise write a second summary or a directory beside one, or delete a directory someone recreated by hand"
    rejected: []
  - id: D23
    question: Can a summarized change be deleted from the server?
    answer: "change delete <id> exits 1 and sends nothing when the checkout's archive/ holds a summary for the id"
    by: agent
    why: "The summary would then point at nothing, against G2"
    rejected: []
  - id: D24
    question: Does the offline depends_on check accept summaries?
    answer: "Yes: change validate --local and change archive count a YYYY-MM-DD-<id>.md summary as archived, as they count a dated directory"
    by: agent
    why: "Otherwise a change depending on a summarized change fails validate --local and archive"
    rejected: []
  - id: D25
    question: How does a rerun finish after a kill during the local step?
    answer: "For a version the server already stored, a delta already merged as the merge would leave it counts as merged and anything else already present exits 1 naming the spec file; verification ignores goodflows/specs/; with a summary naming that version, a rerun deletes what is left of the directory when each remaining file matches, skipping the merge, validation and verification checks"
    by: agent
    why: "Otherwise a kill after the specs are written leaves a merge that refuses forever or merges twice"
    rejected: []
  - id: D26
    question: Can two changes be archived at once in one checkout?
    answer: "No: while an archive runs, a second change archive of any change exits 1 and changes nothing"
    by: agent
    why: "Two archives merging into the same spec file from one base would drop one change's requirements"
    rejected: ["re-merge after the push"]
  - id: D27
    question: What if the directory changes while the archive push runs?
    answer: "Before its first write the local step checks the directory still holds exactly what was pushed; otherwise it exits 1 changing nothing, and a rerun archives again under D5"
    by: agent
    why: "A file edited after the push was read would be deleted without the server holding it"
    rejected: []
  - id: D28
    question: Is an archive push answered 503 retried?
    answer: "Yes, up to 3 times retry-after seconds apart, at most 10, as moves and validation are"
    by: agent
    why: "Its validation gate answers 503 when validation cannot finish, the same cause moves retry"
    rejected: []
  - id: D29
    question: How precise is the summary's archived_at?
    answer: "Whole UTC seconds, YYYY-MM-DDTHH:MM:SSZ; the fractional seconds of pushed_at are dropped"
    by: agent
    why: "Found while building: the requirement said only that archived_at comes from pushed_at in UTC, and archived_at is a stored field of a one_way change. tbrewer accepted whole seconds in his answer to the held question"
    rejected: ["keep the server's fractional seconds"]
  - id: D30
    question: What if the server's title is longer than a summary allows?
    answer: "The summary's title is the server's title cut to its first 200 characters, counting characters, not bytes"
    by: agent
    why: "Found while building: a title over 200 characters made an invalid summary, so archive exited 1 after the server stored the archived version and every rerun refused the same way. tbrewer accepted cutting it to 200 characters in his answer to the held question"
    rejected: ["exit 1 and keep the title as the server has it"]
links:
  threads: ["https://ampcode.com/threads/T-01a247d3-57a7-72de-aed3-6517c67221e3"]
left_to_builder:
  - "How the summary's text values are quoted in YAML, as long as cr validate accepts every summary archive writes"
  - "Text output of archive, as long as it names the summary file or directory it wrote"
  - "Updating the verify-goodflows-cli feature files"
  - "Wording of every error a person reads, with the bar that each names the input or state at fault and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
---

## Why

tbrewer wants the server to be the source of truth for changes and the repository to keep only what an agent needs to find a finished change there. Today an archived change keeps its whole directory under `goodflows/changes/archive/`, a second copy that can drift from the server's.

## Context

After add-change-state-commands, `change archive` checks the server's state and validates through the server, then merges the deltas into `goodflows/specs/` and moves the directory to `goodflows/changes/archive/<date>-<id>/`; `--local` does the same offline. goodflows_web's add-change-states and drive-change-state-from-change-requests accept an archive push (`archive: true`) through the lock while the change is `in_progress` or `in_review`, or `done` with no archived version, requiring `verification.md` and a `qa-scenarios.md` byte-equal to the approved version's, and gate it on validation. `cr open` and `cr push` read `goodflows/changes/archive/` names to leave archived dependencies out, and today read `<date>-<id>.md` as the id `<id>.md`; the offline `depends_on` check of `change validate` lists only directories there. `change_archive` carries `archived_to` today. add-change-state-commands already takes `<date>-<id>.md` entries for the snapshot's archived ids. gf-change-merge `--local` reads the archived `change.md` and `qa-scenarios.md` from the archive directory, which `--local` archive keeps.

It is built after the server changes it relies on are merged and ships in the one CLI release after all four CLI changes land.

## Approaches

- **A, picked:** a summary in server mode and the full directory with `--local`. Readers accept both shapes, which they need for the existing directories anyway.
- **B:** archive always needs the server, dropping `--local` and repositories without one.
- **C:** a summary always, with the full files left in an earlier commit the summary names; archive would make commits itself, and a squash merge drops the commit.
