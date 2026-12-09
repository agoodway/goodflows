---
format: goodflows-change/2
id: sync-changes-with-server
size: project
door: one_way
capabilities: [stored-changes, change-validation, goodflows-changes, change-requests]
depends_on: []
goals:
  - {id: G1, text: "An agent edits a change as plain files in its checkout and syncs them with the server, which holds the authoritative copy"}
  - {id: G2, text: "No push overwrites a version its writer never saw, and a concurrent edit is merged instead of redone by hand"}
  - {id: G3, text: "An agent sees at a glance whether each local change is in step with the server, and the server's state for it"}
non_goals:
  - {id: N1, text: "Moving a change, editing its fields or tags, server validation, the specs snapshot upload and approval: change from cr open and cr scenarios upload; add-change-state-commands adds them"}
  - {id: N2, text: "The summary-file archive; archive-changes-to-summary replaces change archive"}
  - {id: N3, text: "Updating the gf-* skills and the change-skills and goodflows-changes requirements that still set or read status, such as gf-change-write setting status: approved and gf-change-build sending a change back to status: proposed; run-gf-skills-on-server-changes does it"}
  - {id: N4, text: "Keeping goodflows-change/1 changes or archived change directories working with push"}
anti_goals:
  - {id: A1, text: "A push that replaces a server version its writer never saw"}
  - {id: A2, text: "Local edits lost to a pull or a merge"}
  - {id: A3, text: "A file with conflict markers stored on the server"}
decisions:
  - id: D1
    question: How does the CLI know which server version a local copy came from?
    answer: "pull, push and new write .goodflows/changes/<id>.json with that version and each file's SHA-256 at that point. Without a record, the base is the server version whose files and artifacts match the local copy exactly; when none matches, push exits 1 and says to pull"
    by: user
    why: "Accepted recommendation (Q1, answered by number)"
    rejected: []
  - id: D2
    question: What does push do when the server answers version_conflict?
    answer: "It fetches the base version and merges each text file three ways (base, local, the server's latest), writes the result, moves the sync record to the latest version and exits 1 with --json status merged, or conflicted when it left conflict markers. It never pushes the merged files itself. No new exit code"
    by: user
    why: "Accepted recommendation (Q2, answered by number): the person or agent reviews a merge before it is stored"
    rejected: ["push a clean merge automatically", "refuse on conflict and say to pull"]
  - id: D3
    question: When does push refuse a file as still conflicted?
    answer: "When any text file has a line starting <<<<<<< or >>>>>>> followed by a space, or a line that is exactly =======; it exits 1 naming the files and sends nothing"
    by: user
    why: "Accepted recommendation (Q3)"
    rejected: []
  - id: D4
    question: How are artifacts merged?
    answer: "An artifact changed on one side only takes that side. One changed differently on both sides keeps the local file and is named as a conflict. One deleted on one side and changed on the other keeps the changed file and is named as a conflict"
    by: user
    why: "Accepted recommendation (Q4): binary files cannot be merged"
    rejected: []
  - id: D5
    question: What does pull do with local edits?
    answer: "It overwrites only files unchanged since the sync record. With local edits and a newer server version, it merges as push does. --force takes the server's version as it is. A pull with no local edits updates the copy"
    by: user
    why: "Accepted recommendation (Q5, answered by number)"
    rejected: ["refuse while there are local edits, as today"]
  - id: D6
    question: What does change status show?
    answer: "For one id, or every change under goodflows/changes/ except archive/, the sync state synced, ahead, behind, diverged or untracked, and the server's state, title, assignee, validity and approved_version. --json prints change_status. It exits 0 whatever the states are"
    by: user
    why: "Accepted recommendation (Q6, answered by number)"
    rejected: []
  - id: D7
    question: What does change new do?
    answer: "change new <id> --title creates the change on the server in Backlog, then writes a template change.md in goodflows-change/2 with that id and a template qa-scenarios.md into goodflows/changes/<id>/, with a sync record at version 0, pushing nothing. A change_exists answer exits 1 and writes nothing"
    by: user
    why: "Accepted recommendation (Q7)"
    rejected: []
  - id: D8
    question: Which change format does the CLI accept?
    answer: "Only goodflows-change/2, which is goodflows-change/1 without status; a status key is an error in validate and push. goodflows agents describes /2. push no longer reads goodflows/changes/archive/ directories, which stay as they are"
    by: user
    why: "Accepted recommendation (Q8): the server accepts only /2"
    rejected: ["accept both formats"]
  - id: D9
    question: What do list, show and versions show now?
    answer: "list drops --status and takes --state with one or more states, passing the server's 422 on an unknown one. Rows show state and title. show and versions show state, title, the standing approval and each version's approved, archived and validity. The --json events keep their names and move to schema_version 2"
    by: user
    why: "Accepted recommendation (Q9, answered by number)"
    rejected: []
  - id: D10
    question: What does change archive check until archive-changes-to-summary replaces it?
    answer: "It refuses unless the server says the change is in_progress or in_review, or done with no archived version. It does not check the sync state. It needs the config and key. It writes no status line and otherwise merges the deltas and moves the directory as today"
    by: user
    why: "Accepted recommendation (Q18): tbrewer's Q10 answer also required a synced copy, but the server refuses ordinary pushes while a change is in_progress or in_review, so every build edit made after cr open would block archive forever; the archive push that archive-changes-to-summary adds is allowed through the lock and syncs it. done with no archived version covers a change request merged before archiving"
    rejected: ["also require the local copy to be synced"]
  - id: D11
    question: What does change delete do with the sync record?
    answer: "It removes it after the server deletes the change; otherwise delete is unchanged"
    by: user
    why: "Accepted recommendation (Q11)"
    rejected: []
  - id: D13
    question: How are text files added or deleted on one side merged?
    answer: "A text file added on both sides merges against an empty base. One deleted on one side and edited on the other keeps the edited file and is named as a conflict. One deleted on both sides stays deleted. A first push of a new change that meets a version 1 someone else pushed merges against an empty base"
    by: user
    why: "Accepted recommendation (Q13)"
    rejected: []
  - id: D14
    question: What does a merge leave when it fails partway?
    answer: "A merge from push or pull writes its whole result or nothing; interrupted or stopped by an error, the directory and the sync record stay exactly as they were"
    by: user
    why: "Accepted recommendation (Q14), as pull already writes all or nothing"
    rejected: []
  - id: D15
    question: What if the server no longer has the sync record's base?
    answer: "When the record's version is missing on the server or newer than its latest, push and pull do not merge: they exit 1 and say to run pull --force"
    by: user
    why: "Accepted recommendation (Q15): no base means no safe merge"
    rejected: []
  - id: D16
    question: Is the sync record per branch?
    answer: "No, one per checkout and change id; the server's base_version check still guards a push after a branch switch"
    by: user
    why: "Accepted recommendation (Q16)"
    rejected: ["one record per branch"]
  - id: D17
    question: How fast must change status be?
    answer: "Without an id it reads each change's latest version from the list, one request per 200 changes, and makes no request per change. For 50 changes it finishes in under 2 seconds against the verify skill's server"
    by: user
    why: "Accepted recommendation (Q17)"
    rejected: []
  - id: D18
    question: How does a change directory that exists before its server change get onto the server?
    answer: "change new <id> --title on an existing directory creates the server change, leaves the files as they are and writes a record at version 0 with no files, replacing any record left from a server change deleted since. A push whose first request is answered 404 reads the change; when that is 404 too and the list route answers, push exits 1 naming the id and saying to run change new"
    by: agent
    why: "Every change written before this one has files but no server item, and the 0.16 older-server probe would wrongly blame the server"
    rejected: ["push creates the change itself"]
  - id: D19
    question: What base do push and pull use in a checkout with no sync record?
    answer: "D1's matching version is the newest of the 20 newest versions that matches, or 0 when the change has no version; an older match is not looked for. With no match, pull refuses without --force and lists the files that differ"
    by: agent
    why: "The record lives in gitignored .goodflows/, so every other checkout, orb and CI clone starts without one"
    rejected: []
  - id: D20
    question: Which sync states can change status report from the list alone?
    answer: "synced, ahead, behind and diverged as D6 defines them; untracked when the server has the change and there is no record; unknown when the record names a version newer than the server's latest; not_on_server when the list lacks the id and one read of that change answers 404"
    by: agent
    why: "D17 forbids per-change requests, and list rows carry no file hashes, so no-record matching is left to push and pull. The list is sorted by last update, so a change pushed while status pages can fall onto a page already read; one read per missing id stops it being reported as gone"
    rejected: []
  - id: D21
    question: What does push do when an artifact commit or a resend for fresh links meets a conflict or the lock?
    answer: "version_conflict merges exactly as D2 does; change_locked exits 1 as a refused push does. Push keeps the sync record as its only local state"
    by: agent
    why: "The server ends a pending push at commit with either answer since add-change-artifacts"
    rejected: []
  - id: D22
    question: What do skills parse from the new and changed --json events?
    answer: "A merged or conflicted push and a conflicted pull print their result event, not an error event, and exit 1, as change validate does; a pull that merged cleanly exits 0. error events stay at schema_version 1. change_pull carries status written, merged or conflicted. A merged or conflicted change_push has version null and latest_version naming the version merged in. assignee is the server's value as sent. change_status has changes[] with id, sync, state, title, assignee, valid, approved_version, local_version and latest_version. change_new has id, title, state and dir. change_push and change_pull carry conflicted, the list of conflicted paths. A merged or conflicted change_push also has change null and replaced_version null. A created or unchanged change_push has latest_version equal to its own version and conflicted []. A not_on_server change_status entry has state, title, assignee, valid, approved_version and latest_version null, and an entry for a change with no version has latest_version 0. pull --force on a change with no version prints change_pull with version null, status written and written false"
    by: user
    why: "Accepted recommendation (Q22): run-gf-skills-on-server-changes builds the skills on these fields. tbrewer answered held question 6: the values the delta left unsaid stay as built and are written here"
    rejected: ["an error event with the merge result inside it"]
  - id: D23
    question: Can pull bring back a change that is done or archived?
    answer: "No: pull exits 1 and writes nothing when the change is done or has an archived version, unless --version is given and goodflows/changes/<id>/ does not exist"
    by: agent
    why: "Keeps 0.16's refusal of archived changes, so pull cannot revive a finished change as an active directory by accident"
    rejected: []
  - id: D25
    question: What if the server lost every version the record knew, such as after a delete and re-create elsewhere?
    answer: "When the server's latest is 0 and the record names a version, push merges against an empty base as D13's first push does. pull --force on a change with no version deletes the record, writes nothing and exits 0"
    by: agent
    why: "D15's pull --force advice would otherwise dead-end on a change with no version"
    rejected: []
  - id: D26
    question: What do reads show when the server leaves out a field?
    answer: "A missing assignee, valid, validation or change_requests prints as not reported and never fails"
    by: agent
    why: "assignee and validity arrive in separate server changes, and 0.16 already tolerates rows without change_requests"
    rejected: []
  - id: D27
    question: What does pull --version N do with local edits when N is not newer than the record?
    answer: "It refuses without --force, listing the edited files"
    by: agent
    why: "A merge against an older version would treat it as the latest and undo newer work"
    rejected: []
  - id: D28
    question: What stops a branch switch from pushing an older copy over newer work?
    answer: "The sync record keeps the branch, HEAD's commit and the time it was written at. Push, pull and status use it on the branch that wrote it. On another branch they use it only when HEAD is a named branch whose reflog shows it was created after that time, from the record's commit or a descendant of it. A detached HEAD never counts as the record's branch, even when the record was written detached. Otherwise push and pull find their base by matching as D1 does without a record, so an older copy merges against the version it came from, and status counts the change as untracked (D36)"
    by: user
    why: "Accepted recommendation (Q19): With D16's one record per checkout, a branch holding an older copy looks ahead of the latest version and base_version would let it replace the newer work. tbrewer answered held question 4: a branch made after a pull, as the gf-* skills do, must keep its record. tbrewer chose option (a): the ancestor rule let a branch made before an uncommitted pull push an older copy over newer work (A1)"
    rejected: ["one record per branch, which Q16 rejected", "use another branch's record whenever its commit is an ancestor of HEAD"]
  - id: D29
    question: What does a version-0 record hold?
    answer: "After change new writes templates, the record holds the templates' SHA-256, so a later pull overwrites a template still unchanged instead of merging it. A directory that existed before change new is recorded with no files. status counts any version-0 copy that has files as locally edited (D33)"
    by: agent
    why: "A change written first in the dashboard editor would otherwise put conflict markers in every untouched template"
    rejected: []
  - id: D30
    question: How does change archive work without a server, as gf-change-build --local and gf-change-merge --local need?
    answer: "change archive --local skips the server check and needs no config or key; without --local it asks the server as D10 says"
    by: user
    why: "Accepted recommendation (Q20): Local mode never contacts the server, and archive-changes-to-summary replaces this archive later"
    rejected: ["skip the check when the config has no reporting block"]
  - id: D31
    question: What happens to the goodflows-change/1 changes in flight?
    answer: "This change rewrites every change.md under goodflows/changes/ outside archive/ to goodflows-change/2, its own included. validate's error on a /1 file says to drop status and set format: goodflows-change/2"
    by: user
    why: "Accepted recommendation (Q21): tbrewer said greenfield, no migration path, but the repo's own changes must still validate and archive"
    rejected: []
  - id: D32
    question: What if two goodflows commands sync the same change at once?
    answer: "push, pull, new and delete hold a lock on the change's sync record while they run; a second one exits 1 saying another goodflows command is syncing that change"
    by: agent
    why: "Two writers to the record could leave it naming a version the directory does not match, and the next push would send the wrong base"
    rejected: []
  - id: D33
    question: Which sync state does status report for a version-0 copy that has files?
    answer: "It counts as having local edits, so it is ahead while the server has no version and diverged once the server has one"
    by: agent
    why: "Found while building: D29 said ahead whatever the server held, but once someone else stores version 1 the copy is both edited and behind, and push merges it as D13 says"
    rejected: ["ahead even when the server has a version"]
  - id: D34
    question: What does status do when the changes list answers 404?
    answer: "It probes the change requests list as change list does, and says the server does not store changes yet when that answers"
    by: agent
    why: "Found while building: status reads the same list route as change list, and a 404 there means the same thing"
    rejected: []
  - id: D35
    question: What do the commands do with a sync record that is not valid JSON or names another change?
    answer: "push, status and a pull without --force into a directory with files exit 1 naming the record and saying to delete it, changing nothing. change new replaces it and change delete removes it"
    by: agent
    why: "Found while building: guessing the base from a broken record could push over newer work, and the commands that write a record never need to read one"
    rejected: ["treat it as no record"]
  - id: D36
    question: Which sync record does change status read?
    answer: "The one push and pull would use. A record they would ignore under D28 counts as no record, so status reports the change as untracked"
    by: user
    why: "tbrewer answered held question 5: status must not say synced or ahead for a copy that push refuses"
    rejected: ["read the record whatever branch wrote it"]
  - id: D37
    question: What filter field does the change_list event carry?
    answer: "state, the --state value as given, or null without it. It carries no status"
    by: user
    why: "tbrewer answered held question 7: accepted as built"
    rejected: []
  - id: D38
    question: Does change show --json say whether the shown version is the latest?
    answer: "Yes. change_show carries latest, true when the shown version is the change's latest"
    by: user
    why: "tbrewer answered held question 8: accepted as built"
    rejected: []
  - id: D39
    question: On another branch, which commit does a sync record without one, or with one the repository lacks, count as?
    answer: "One the branch was not created from, so push and pull find their base by matching and status says untracked. On the branch that wrote it the record is used as before, so a record written before the first commit, which holds no commit, keeps working there"
    by: agent
    why: "Found while building: records written before D28 kept a commit have none, and a commit from a deleted branch or another clone cannot be checked, so trusting either could push an older copy over newer work"
    rejected: ["use such a record on any branch"]
  - id: D40
    question: What does a record from another branch count as when D28's reflog check cannot be made?
    answer: "No record. That covers a record with no time, a branch with no reflog, a branch whose oldest reflog entry is not its creation because older entries expired, and a creation entry in the same second as the record or earlier. Push and pull then match as D1 does and status says untracked"
    by: agent
    why: "Found while building: records written before D28 kept a time have none, an expired or missing reflog cannot show when the branch was made, and the reflog keeps whole seconds, so a branch created in the record's second may have been made before it. Matching finds the base of an unedited copy and refuses an edited one, so falling back never pushes over newer work"
    rejected: ["count a creation in the same second as the record as after it"]
  - id: D41
    question: On another branch, what does a record count as when HEAD no longer contains the commit the branch was created from, or the local copy is that commit's rather than the synced one?
    answer: "No record, so push and pull match as D1 does and status says untracked. The record also keeps the text of each file outside artifacts/ at its version, and on another branch a record without that text counts as none. The copy is that commit's when a file that differs from the record is missing both locally and at the commit, when a file, artifacts included, equals the commit's file at the same path after git's filters for that path (such as autocrlf, eol or LFS) run, or when a text file the commit has lacks some change the sync made. A text file holds every change the sync made when a clean three-way merge of the commit's text, the local text and the record's text gives the local text back, or when each change from the commit's text to the record's is in the local text: its new lines with the three lines of the record's text before them or after them form one block that the local text has and the commit's text lacks (for a deleted block, the lines around it joined), the new lines appear in the local text more times than in the commit's text or at least as many times as in the record's text, and the changed lines with one line around them appear in the local text fewer times than in the commit's text. Anything else counts as lacking a change. The texts are compared with LF line endings, and nothing on disk or in the record changes. Git runs at the checkout's top level, so the answer is the same from a subdirectory. The check reads no server, so push, pull and status apply it alike. A branch made with the synced copy carried uncommitted keeps the record, whether or not it commits its edits, including an edit next to a line the sync changed: its unedited files equal the record and its edited files still hold each change the sync made. A branch made after the sync falls back as a stale one would when the clean merge does not give its text back and some change fails one of those tests, as when it rewrites a line the sync changed or edits lines on both sides of a change within three lines of it"
    by: agent
    why: "Found while building: the record's commit holds the copy from before the sync, so a branch made later from that commit, or from a descendant without the synced copy, passed D28's reflog check, and so did one reset below its creation commit. Each would push the older copy with the latest base_version (A1). Comparing whole files missed the common case of a sync that changed only change.md on a branch that edits change.md too, raw bytes never match the commit under autocrlf, and git run from a subdirectory listed none of the commit's files. A file that changes only the lines the sync changed is the same text on a stale branch and on one made after the sync, so it cannot keep the record. The clean merge alone dropped the record for a branch made after a pull that added a line right after one the sync changed, which D28's answer says keeps it, and CRLF text on disk never merged with the LF text git stores. Requiring each change's new lines with their context, and the old lines gone, keeps those branches while a stale branch, which lacks the new lines, still falls back. A stale branch could still pass when the sync's new lines repeat lines the file already has, such as a task-list item it already lists elsewhere. Deleting lines next to where the sync added that item puts an old copy beside the context and removes the old lines. Requiring more copies of the new lines than the commit's text has refuses that. A sync that moves a line adds no copy of it, so that rule alone also dropped the record for a branch made after the sync that edits next to the moved line. Accepting as many copies as the record's text has keeps that branch. tbrewer accepted the narrow case that remains, a file made almost entirely of one or two repeated lines. A search of every single-line sync and single-line branch edit on files of up to five lines finds 600 such false keeps, all in five-line files with one or two distinct lines, and none for syncs that move a line. These cases only add to the ones where a record counts as none"
    rejected: ["compare with HEAD's files too, which drops the record once the branch commits its edits", "compare whole files only, which keeps the record for a stale branch that edits the file the sync changed", "read the record's version from the server, which status may not do per change (D17)", "keep the record when the local text is closer to the record's text than to the commit's, which a stale branch with a large edit can pass"]
links:
  threads: ["https://ampcode.com/threads/T-01a247d3-57a7-72de-aed3-6517c67221e3"]
left_to_builder:
  - "The merge algorithm and the exact marker lines, as long as they are the markers D3 refuses and a clean merge of edits to different lines needs no person"
  - "The layout of the sync record, as long as it holds the version and each file's SHA-256 and lives under .goodflows/"
  - "Text output of every command, as long as status names each change's sync state and server state and a merge names every conflicted file"
  - "Updating the verify-goodflows-cli feature files for the new commands and fields, and letting the skill make api writes that stand in for the dashboard editor or another checkout, recorded as setup and never as proof"
  - "Wording of every error a person reads, with the bar that each names the input or state at fault and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
---

## Why

tbrewer wants goodflows changes to work as project-management items with the server as the source of truth. goodflows_web now owns each change's state and refuses a push written against a version its writer never saw. This change makes the CLI sync a local working copy with that server instead of mirroring the repo to it.

## Context

goodflows 0.16.0 stores changes with `change push|pull|list|show|versions|delete`. Push sends the directory's files with no base, so the last push wins, and reads `goodflows/changes/archive/` directories too. Pull refuses to overwrite local edits without `--force`. List, show and pull read the server's `status`, and `change archive` refuses unless `change.md` says `status: approved`. `change validate` checks `goodflows-change/1`, which requires `status`.

goodflows_web's approved, unbuilt add-change-states drops `status` from every response and refuses it in `change.md` (`goodflows-change/2`), adds `POST /changes` to create a change, moves pushes to `/changes/:id/versions` with a required `base_version`, and answers a stale base with `409 version_conflict` carrying the latest version's number, files and artifacts. add-server-change-validation and add-change-work-fields add validity, assignee and the other fields the reads carry. Against that server every 0.16.0 stored-change command except delete fails. The gf-* skills set and read `status` and stay broken until run-gf-skills-on-server-changes. `.goodflows/` is already gitignored.

tbrewer decided (Q12) that this change is built only after goodflows_web's add-change-states is merged, so the verify skill drives a real server while automated tests use the existing mock server. The scenarios also start changes, approve them and read validity and assignee, so add-change-work-fields, add-server-change-validation and drive-change-state-from-change-requests must be merged too. He also decided that the CLI release waits until add-change-state-commands, archive-changes-to-summary and run-gf-skills-on-server-changes also land, because each CLI change alone leaves the gf-* skills broken against the new server.

## Approaches

- **A, picked:** a local working copy with a sync record; a conflicting push fetches the base and the latest version from the server and merges each file three ways. Agents keep editing plain files, and the server keeps every version, so nothing extra is stored locally.
- **B:** the same copy, but a conflict only refuses and says to pull. Every concurrent dashboard edit would make the writer redo theirs by hand.
- **C:** no local copy; agents write through edit commands. Every skill edits files with ordinary tools today and would be rewritten.
