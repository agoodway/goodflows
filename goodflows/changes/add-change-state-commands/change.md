---
format: goodflows-change/2
id: add-change-state-commands
size: project
door: one_way
capabilities: [stored-changes, change-validation, change-requests, qa-scenario-sets, goodflows-changes]
depends_on: [sync-changes-with-server]
goals:
  - {id: G1, text: "A person or agent manages a change as a work item from the terminal: moves it, approves it, edits its fields and tags, and reads its moves"}
  - {id: G2, text: "change validate gives the answer the server's gates give"}
  - {id: G3, text: "An approved change's intent set is approved by that approval, with no second step"}
non_goals:
  - {id: N1, text: "The archive push and the summary file; archive-changes-to-summary adds them"}
  - {id: N2, text: "Updating the gf-* skills to use these commands; run-gf-skills-on-server-changes does it"}
  - {id: N3, text: "Moves into in_review or done, which the change request drives on the server"}
anti_goals:
  - {id: A1, text: "An approval of a version its approver never read"}
  - {id: A2, text: "A change validated or approved against specs other than the default branch's"}
  - {id: A3, text: "A validation that passes offline while the server's gate refuses the same files, without the person choosing --local"}
decisions:
  - id: D1
    question: How are moves typed?
    answer: "One command, goodflows change move <id> <state> [--note <text>], for backlog, ready_for_human, ready_for_agent, in_progress and abandoned. Moving to ready_for_agent is the approval. --json prints change_move with the change's state, title and approved_version"
    by: user
    why: "Accepted recommendation (Q1): one command for one route instead of five verbs"
    rejected: ["one verb per move: ready, approve, start, abandon"]
  - id: D2
    question: Which version does an approving move name?
    answer: "The version the local copy is synced to. It exits 1 and sends nothing when the copy is ahead, behind or diverged. --version <N> names one explicitly. A version_conflict answer exits 1 saying a newer version exists"
    by: user
    why: "Accepted recommendation (Q2): an agent never approves a version it has not read"
    rejected: []
  - id: D3
    question: How are work fields edited?
    answer: "goodflows change set <id> with one or more of --title, --assignee <email>|none, --priority none|low|medium|high|urgent, --tags a,b (the full list) and --before <id> or --after <id>, sent as one PATCH. --json prints change_set with the change as the server answers it. No add-tag or remove-tag flags"
    by: user
    why: "Accepted recommendation (Q3): a read-then-write tag list would drop a tag added in between"
    rejected: ["--add-tag and --remove-tag"]
  - id: D4
    question: How are a project's tags managed?
    answer: "goodflows change tags list, create <name> [--color <c>], edit <name> [--name <new>] [--color <c>] and delete <name> --yes. --json prints change_tags, change_tag and change_tag_delete"
    by: user
    why: "Accepted recommendation (Q4): tags only label changes"
    rejected: ["a top-level goodflows tags command"]
  - id: D5
    question: What filters does change list take?
    answer: "--assignee <email>|none, --tag a,b (every tag must match), --priority with one or more priorities and --sort updated|rank|priority (default updated). Rows also show assignee, priority and tags. The server's 422 exits 1"
    by: user
    why: "Accepted recommendation (Q5)"
    rejected: []
  - id: D6
    question: How are a change's moves read?
    answer: "goodflows change moves <id> lists every recorded move newest first, following every page, each with from, to, cause, version, note, who made it and when. --json prints change_moves"
    by: user
    why: "Accepted recommendation (Q6)"
    rejected: []
  - id: D7
    question: How does change validate work once the server validates?
    answer: "It sends each change's files and artifact listings to the server's validate route, keeps today's output, exit codes and --json event name, and carries the server's {path, message} lists. An unreachable server or a 503 exits 1 saying so and naming --local; it never falls back by itself. --local runs the offline validator with no config or key"
    by: user
    why: "Accepted recommendation (Q7)"
    rejected: []
  - id: D8
    question: Where does the specs snapshot come from?
    answer: "goodflows change specs push fetches the project's default branch as the server names it and uploads goodflows/specs/ at its tip, with the ids of the changes archived there as archived. --json prints change_specs_push with commit, files and unchanged"
    by: user
    why: "Accepted recommendation (Q8): the server keeps one current snapshot, so a feature branch must never replace it"
    rejected: ["the current branch's specs"]
  - id: D9
    question: When is the snapshot uploaded without asking?
    answer: "change validate without --local, the move to ready_for_human and the move to ready_for_agent upload it first, unless one read of the server's current snapshot shows it already has the default branch's tip commit. No local record of uploads is kept. A failed upload stops the command before it validates or moves"
    by: user
    why: "Accepted recommendation (Q9, revised by Q18): nothing is checked against old specs without anyone noticing, and a local record would miss uploads from other checkouts"
    rejected: []
  - id: D10
    question: When does an upload send approval change?
    answer: "cr scenarios upload of an intent set to a change request linked to a change always sends approval: change. A change approval the server does not record still exits 0; text names the server's reason and --json carries change_approval as the server sends it. Diff sets never send it"
    by: user
    why: "Accepted recommendation (Q10)"
    rejected: []
  - id: D11
    question: What does a refused move or open say?
    answer: "A move refused with transition_not_allowed, state_derived, change_request_active, approver_forbidden or change_invalid exits 1 naming the reason, the from and to states and a next step, listing the validation errors for change_invalid. cr open --change answered change_not_approved exits 1 naming the state and saying to approve the change first. No new exit codes"
    by: user
    why: "Accepted recommendation (Q11)"
    rejected: []
  - id: D12
    question: What is retried?
    answer: "A move or a validation answered 503 with retry-after is retried up to 3 times, retry-after seconds apart, at most 10 seconds. Field edits, tag commands and the snapshot upload are not retried"
    by: user
    why: "Accepted recommendation (Q12): a repeated move records nothing on the server"
    rejected: []
  - id: D13
    question: How fast is validating many changes?
    answer: "change validate with no id sends at most 4 requests at once and reports in id order; for 50 small changes it finishes in under 15 seconds against the verify skill's server"
    by: user
    why: "Accepted recommendation (Q13): the server allows each validation up to 5 seconds"
    rejected: ["one request at a time"]
  - id: D14
    question: What if the default branch cannot be fetched?
    answer: "The upload fetches the default branch first; --no-fetch uses the branch as this checkout has it, as cr open does. A failed fetch exits 1 and uploads nothing"
    by: user
    why: "Accepted recommendation (Q14)"
    rejected: []
  - id: D15
    question: Does the CLI check the snapshot's size?
    answer: "No; the server's 422 or 413 exits 1 as an ordinary error naming the limit, as change push treats size limits"
    by: user
    why: "Accepted recommendation (Q15)"
    rejected: []
  - id: D16
    question: How are notes and server text handled?
    answer: "Move notes, tag names and validation messages from the server are printed with control characters escaped. A note over 4,000 characters or holding a NUL exits 2 and sends nothing"
    by: user
    why: "Accepted recommendation (Q16)"
    rejected: []
  - id: D17
    question: What does the agents guide say?
    answer: "goodflows agents documents the new commands, the board states, which moves are a person's and which the change request drives, and that moving to ready_for_agent is the approval under the approver policy"
    by: user
    why: "Accepted recommendation (Q17): skills read the guide"
    rejected: []
  - id: D18
    question: Can a copy with no sync record be approved?
    answer: "Only with --version: a copy without a record counts as not synced"
    by: agent
    why: "Without a record the CLI does not know which version the approver read"
    rejected: []
  - id: D19
    question: Which archived ids does the snapshot list?
    answer: "Every change archived at the default branch's tip: each entry under goodflows/changes/archive/ named YYYY-MM-DD-<change id>, a directory or that name with .md, the id being the part after the date without .md, each id once. Entries of any other shape are skipped"
    by: agent
    why: "archive-changes-to-summary will write summary files, and one malformed entry must not make every upload a 422 that blocks validation and approval for the whole project"
    rejected: []
  - id: D20
    question: Which checks does change push still make itself?
    answer: "Its structural checks only: the allowed files, artifact paths, symlinks, conflict markers, that change.md is goodflows-change/2 with id <id>, and the links rules. Other validation errors no longer stop a push, since the server validates every version and gates the moves. change archive without --local validates through the server; archive --local keeps the offline checks"
    by: agent
    why: "Otherwise push refuses what the server accepts, as the offline and server rules differ on depends_on and delta targets, and approach A keeps the offline validator for local mode only"
    rejected: ["push keeps refusing on every offline validate error"]
  - id: D21
    question: What does change validate report when the server refuses a change's files?
    answer: "A 400, 413, 415 or 422 from the validate route is that change's error, naming the file the server names and quoting its message; the other changes are still validated and the command exits 1. An id with no directory is that change's error and sends nothing. The goodflows-change/2 format check and the links check run locally before sending, so their messages are the CLI's in both modes and a links value is never sent when it breaks the rules"
    by: agent
    why: "Keeps the pinned format and thread URL messages, and a token in a rejected thread URL never leaves the machine"
    rejected: []
  - id: D22
    question: What shape do validation results take in --json?
    answer: "change_validation carries errors and warnings as {path, message} in both modes, --local turning each offline error into that shape, with schema_version 2 like the other change events"
    by: agent
    why: "One event type must not carry strings in one mode and objects in the other"
    rejected: ["keep strings and schema_version 1"]
  - id: D23
    question: How does --no-fetch work for the commands that upload the snapshot by themselves?
    answer: "change validate, change move and change archive take --no-fetch; with it they skip the automatic upload and use the server's current snapshot. A fetch of a branch origin lacks exits 1 naming it and saying to correct it on the server. A failed automatic upload's error names --no-fetch"
    by: agent
    why: "An automatic upload of a stale local branch would replace a newer snapshot for every change of the project"
    rejected: ["upload the local branch with --no-fetch"]
  - id: D24
    question: What does change archive check without --local?
    answer: "It uploads the snapshot first as change validate does and takes --no-fetch, validates through the server, and also refuses, changing nothing, when a delta cannot be merged into the checkout's goodflows/specs/ or a depends_on change is not archived in the checkout, as today"
    by: agent
    why: "The merge into goodflows/specs/ is local and merges to main, so a server pass alone must never write a partial merge"
    rejected: ["trust the server's pass and merge what applies"]
  - id: D25
    question: What does path hold in a change_validation error?
    answer: "The file's path relative to the change directory, or null for an error about no single file of the change, in both modes; an offline error about a file outside the change has path null with the file named in message. Each change also carries errors_total and warnings_total, since the server lists at most 200 of each"
    by: agent
    why: "Skills parse path the same way in both modes, and a capped list must not read as complete"
    rejected: []
  - id: D26
    question: Which ref is the default branch with --no-fetch, and what if there is no origin?
    answer: "The fetched ref, refs/remotes/origin/<default_branch>, never the local branch with unpushed commits. Without an origin remote, or without that ref, specs push and the automatic upload exit 1 and send nothing"
    by: agent
    why: "An unpushed local commit must never become the project's one snapshot"
    rejected: ["the local branch"]
  - id: D27
    question: Which of push's checks does change validate run locally?
    answer: "All of push's structural checks: allowed files, artifact paths, symlinks, conflict markers, goodflows-change/2, an id equal to the directory, and the links rules, reporting them as --local does and sending nothing for that change"
    by: agent
    why: "The validate route cannot see symlinks or a mismatched id, so validate would otherwise pass what push refuses"
    rejected: ["only the format and links checks"]
  - id: D28
    question: What if one change of many cannot be validated?
    answer: "A change still answered 503 after its retries, answered any other 5xx, or whose request failed in transport, is reported in change_validation as not validated, with one error with path null saying so and naming --local; the other results are kept and the command exits 1. A 401, 403 or 404 stops the command with exit 1 and no change_validation event"
    by: agent
    why: "One failed request must not throw away 49 finished results or change the event type. Changed by D38: the answer first named only 503 and transport failures, so a 500, 502 or 504 stopped the whole run"
    rejected: ["one error event for the whole run"]
  - id: D29
    question: What does the CLI do with a spec file the server could not store?
    answer: "A spec file at the commit that is not UTF-8 or holds U+0000 exits 1 naming the file, sending nothing. change specs push says to fix the file on the default branch; the automatic upload before validate, move and archive also says --no-fetch uses the server's current snapshot. Every other refusal is the server's 422, as D15 says"
    by: agent
    why: "Such a file cannot be sent as JSON text at all, and the error must point past the block. Changed by D36: the answer first gave the --no-fetch advice to change specs push too, where --no-fetch reads this checkout's copy of the default branch and never uses the server's snapshot"
    rejected: []
  - id: D30
    question: How is a note's 4,000-character limit counted?
    answer: "In extended grapheme clusters, as the server counts characters"
    by: agent
    why: "Counting code points would refuse notes with emoji or combining marks that the server accepts"
    rejected: ["code points", "bytes"]
  - id: D31
    question: How does cr reopen name the change when the server refuses it with change_not_approved?
    answer: "The reopen refusal carries the change's state but not its id, so cr reopen reads the change request once (GET .../change-requests/<n>) after the refusal and names the change_id it links; when that read fails, the message names the state without the id. Nothing else is sent"
    by: agent
    why: "Found while building: the requirement says the rewrite names the change, and goodflows_web's ChangeRequestLinkConflictResponse has only error, state and detail"
    rejected: ["parse the id out of the server's detail text"]
  - id: D32
    question: How does cr scenarios upload learn whether the change request links a change?
    answer: "For an intent set it reads the change request's change_id: from the listing of the current branch's draft or open change requests when the change request is picked from the branch, which adds no request, else with one GET .../change-requests/<n> before the upload. A diff set reads nothing more. The scenario_set event carries change_approval exactly when approval was sent, null when the server's answer has none; the text adds one line, naming the reason and a next step, only when recorded is false"
    by: agent
    why: "Found while building: the requirement sends approval only when the change request has a change_id, and the upload route's request and answer do not carry it, so with --number the CLI must read the change request first"
    rejected: ["send approval on every intent upload and let the server refuse it", "read the change request even when the branch listing already has it"]
  - id: D33
    question: What else does the agents guide say about this change's commands?
    answer: "Besides the board, its moves and the new commands, the guide documents the rewritten refusals in its conflicts table (change_not_approved, change_done and change_not_found on cr open --change, change_not_approved on cr reopen, and the move refusals of D11 plus version_conflict), that cr open --change needs the change in ready_for_agent or later, that an intent upload to a linked change request sends approval change and that change_approval with recorded false means the set still needs approval, that change validate without --local and change archive without --local validate through the server, and that only change validate --local reads no config"
    by: agent
    why: "Found while building: the requirement names the board and the commands but not the refusals, the intent set's approval or the archive and validate corrections, and the guide said change validate read no config and described archive's old offline checks, which this change made false"
    rejected: ["leave the conflicts table and the archive text as they were"]
  - id: D34
    question: Which requirements name the local checks change validate runs before it asks the server?
    answer: "change push reads one change directory and push refuses files with conflict markers. A change file with a conflict marker is that change's error, reported as --local reports it, and validate sends nothing for that change"
    by: agent
    why: "Found while building: validate reads each change the way push does, and push refuses conflict markers under its own requirement, so the text named only part of the checks D27 lists"
    rejected: ["send files with conflict markers to the server"]
  - id: D35
    question: Does the approving move's sync check send anything?
    answer: "When the sync check fails, the move sends no move or upload. It reads the change once (GET .../changes/<id>) to learn its latest version, which tells behind or diverged from synced"
    by: user
    why: "tbrewer accepted the recommendation (build question 1)"
    rejected: []
  - id: D36
    question: What else does change specs push say about the default branch and the files it reads?
    answer: "A project whose default_branch the server does not name, or that is not a valid branch name, exits 1 and sends nothing, saying to correct it on the server. The snapshot skips goodflows/specs/<capability>/spec.md paths whose capability is not a name change validate accepts. For a spec file that is not UTF-8 or holds U+0000, change specs push says to fix the file on the default branch and does not name --no-fetch; validate, move and archive keep the --no-fetch advice"
    by: user
    why: "tbrewer accepted the recommendation (build question 2)"
    rejected: []
  - id: D37
    question: How does change set read --tags?
    answer: "It trims each name and drops empty names"
    by: user
    why: "tbrewer accepted the recommendation (build question 3)"
    rejected: []
  - id: D38
    question: Which failed validations keep the other changes' results?
    answer: "Any 5xx from POST .../changes/validate for one change, after the 503 retries for a 503, reports that change as not validated, with one error with path null naming --local, keeps the other results and exits 1. A 401, 403 or 404 stops the command with exit 1 and no change_validation event"
    by: user
    why: "tbrewer accepted the recommendation (build question 5)"
    rejected: []
  - id: D39
    question: What does --no-fetch together with --local do?
    answer: "It exits 2 and sends nothing. The automatic upload stays last-writer-wins, and the next command the server checks against the specs uploads the newest tip again"
    by: user
    why: "tbrewer accepted the recommendation (build question 6)"
    rejected: []
links:
  threads: ["https://ampcode.com/threads/T-01a247d3-57a7-72de-aed3-6517c67221e3"]
left_to_builder:
  - "Text output of every new command, as long as a move names the new state, a validation names each error's file when it has one, and a change moves row for a move a change request made names that change request"
  - "Updating the verify-goodflows-cli feature files for the new commands"
  - "Wording of every error a person reads, with the bar that each names the input or state at fault and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
---

## Why

tbrewer wants goodflows changes to work as project-management items with the server as the source of truth. sync-changes-with-server keeps a change's files in step with the server, but a person or agent still cannot move a change across the board, approve it, assign it or tag it from the terminal, and `change validate` still answers from an offline copy of rules the server now owns.

## Context

goodflows_web's approved server changes add the routes this change calls. add-change-states and drive-change-state-from-change-requests add `POST .../changes/:id/state` for a person's moves, the start move and the approving move under `scenarios.approver`, and `GET .../changes/:id/transitions`. add-change-work-fields adds `PATCH .../changes/:id` for title, assignee, priority, tags and rank, the tag routes, and the list's `assignee`, `tag`, `priority` and `sort` parameters. add-server-change-validation adds `POST .../changes/validate`, `PUT` and `GET .../specs` for the project's specs snapshot, whose default branch `GET /api/v1/projects/:project` already names as `default_branch`, and the `change_invalid` gate on the move to `ready_for_human`, the approving move and the archive push. The server also refuses `cr open --change` with `change_not_approved` unless the change is `ready_for_agent` or later, and credits an intent upload sent with `approval: "change"` to the approving move.

Today `cr scenarios upload` never sends `approval`, and `cr open --change` uploads no scenarios. `change validate` runs offline in Rust, and `change push` refuses any change with offline validate errors.

This change depends on sync-changes-with-server because both change `change list`, the stored-change conventions and the reporting-settings list, and because an approval reads its sync record. Like it, this change is built only after those server changes are merged, and ships in the one CLI release after all four CLI changes land.

## Approaches

- **A, picked:** the server validates by default, the offline validator stays only behind `--local`, and the specs snapshot always comes from the default branch, uploaded before every command the server checks against it. Two validators exist, but only local mode uses the offline one.
- **B:** the server is the only validator and the offline one is deleted. Local mode and `change archive --local` would archive changes nothing checked.
- **C:** the offline validator stays primary and the server checks only at its gates, so agents would see a different answer from the gate's.
