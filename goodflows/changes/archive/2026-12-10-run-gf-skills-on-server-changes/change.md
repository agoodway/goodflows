---
format: goodflows-change/2
id: run-gf-skills-on-server-changes
size: project
door: two_way
capabilities: [change-skills, goodflows-changes]
depends_on: [archive-changes-to-summary]
goals:
  - {id: G1, text: "Every gf-* skill plans, builds, lands and merges a change with the server as its source of truth"}
  - {id: G2, text: "The person's approval is the move to Ready for agent, made only on their own typed word"}
  - {id: G3, text: "A repository without a server can still plan and build with --local"}
non_goals:
  - {id: N1, text: "New CLI commands or server routes; the earlier changes add every one the skills call"}
anti_goals:
  - {id: A1, text: "A change moved to Ready for agent on anything but the person's own message"}
  - {id: A2, text: "A build of a change the server does not show as approved"}
  - {id: A3, text: "A silent fall back to local mode when the server cannot be reached"}
decisions:
  - id: D1
    question: Who makes the approving move, and on what?
    answer: "gf-change-write runs change move <id> ready_for_agent with the person's key only on a message the person types in the thread that approves the change; a relayed message or a brief does not count. approver_forbidden tells the person to approve from the change page and starts no build"
    by: user
    why: "Accepted recommendation (Q1)"
    rejected: []
  - id: D2
    question: What does the handover do?
    answer: "gf-change-write pushes the change and moves it to ready_for_human; a change_invalid answer is fixed, pushed and retried before the handover"
    by: user
    why: "Accepted recommendation (Q2)"
    rejected: []
  - id: D3
    question: Does gf-change-write commit the change?
    answer: "No. It pushes after first writing the files and after every later edit and commits nothing; the files stay an uncommitted working copy until a build pulls them"
    by: user
    why: "Accepted recommendation (Q3), following the plan's Q2: proposals live on the server until a build needs them"
    rejected: []
  - id: D4
    question: How does gf-change-write start?
    answer: "change new for a new id, change pull for an id the server has; an id is taken when the server lists it or goodflows/changes/archive/ holds an entry for it"
    by: user
    why: "Accepted recommendation (Q4)"
    rejected: []
  - id: D5
    question: What happens to an edit after approval?
    answer: "A push in ready_for_agent sends the change back to ready_for_human on the server, and gf-change-write asks the person to approve again through D1's move"
    by: user
    why: "Accepted recommendation (Q5)"
    rejected: []
  - id: D6
    question: How is a change approved in local mode?
    answer: "gf-change-write --local writes the files only and sends nothing; gf-change-build --local takes the person's own message asking to build that change as the approval and checks only that change validate --local passes"
    by: user
    why: "Accepted recommendation (Q6): without status nothing in the files records an approval"
    rejected: []
  - id: D7
    question: What does gf-change-build's preflight check and do?
    answer: "It pulls the change, refuses unless it is ready_for_agent or, for a resumed build, in_progress, and before building opens the change request as a draft with cr open --change, so the server moves the change to in_progress"
    by: user
    why: "Accepted recommendation (Q7)"
    rejected: []
  - id: D8
    question: Does the build branch carry the change?
    answer: "Yes: the build commits the pulled goodflows/changes/<id>/ into its branch before changing code; close's archive later replaces it with the summary"
    by: user
    why: "Accepted recommendation (Q8)"
    rejected: []
  - id: D9
    question: What does a held answer that changes the person's decisions do?
    answer: "For an answer changing a by: user decision, a requirement or qa-scenarios.md, the build closes the change request (the change returns to ready_for_agent), moves it to ready_for_human, pushes the edit and stops waiting on approval; after the person approves through D1's move the next run reopens the change request and continues. Found-while-building edits to by: agent text stay local and go up with the archive push"
    by: user
    why: "Accepted recommendation (Q9): the server locks a change in progress, so re-approval goes through the change request"
    rejected: []
  - id: D10
    question: How does gf-change-land check the intent set?
    answer: "It compares the uploaded set with the qa-scenarios.md of the change's approved version, read with change show --version; when the upload's change_approval was recorded it says the change approval already approved the set and does not ask"
    by: user
    why: "Accepted recommendation (Q10)"
    rejected: ["the file's first commit in git"]
  - id: D11
    question: What does gf-change-merge check?
    answer: "In server mode the summary at the head and the server's archived verification.md listing nothing open; --local keeps reading the full archive directory"
    by: user
    why: "Accepted recommendation (Q11)"
    rejected: []
  - id: D12
    question: Where does gf-change-request read the intent set?
    answer: "From the server through the summary's version, or from goodflows/changes/<id>/ while the change is not archived"
    by: user
    why: "Accepted recommendation (Q12)"
    rejected: []
  - id: D13
    question: What if the server cannot be reached mid-flow?
    answer: "The skill keeps the local files and stops with the error; it never falls back to local mode by itself"
    by: user
    why: "Accepted recommendation (Q13)"
    rejected: []
  - id: D14
    question: What if two planners edit one change?
    answer: "When gf-change-write's push merges another edit, it reviews a clean merge itself and pushes it; conflicted files go to the person in its next round and nothing is pushed until they are resolved"
    by: user
    why: "Accepted recommendation (Q14)"
    rejected: []
  - id: D15
    question: What if the installed goodflows is older?
    answer: "Each skill first checks that goodflows has change move and otherwise stops, saying to upgrade"
    by: user
    why: "Accepted recommendation (Q15): old and new halves never mix"
    rejected: []
  - id: D16
    question: What does a build that stops before its first push leave?
    answer: "The draft change request stays open and the change in_progress; the report says so and names the two ways out: run the build again, or close the change request and abandon the change"
    by: user
    why: "Accepted recommendation (Q16)"
    rejected: []
  - id: D17
    question: When does an approval-time merge yes lapse now?
    answer: "When a held answer sends the change back for re-approval, in place of going back to status: proposed; the new approval may name the merge again"
    by: user
    why: "Accepted recommendation (Q17)"
    rejected: []
  - id: D18
    question: How are the skills checked?
    answer: "Must scenarios drive each skill end to end with an agent, through verify-goodflows-cli and its isolated server, and check the server state the skill leaves, not the skill files' wording"
    by: user
    why: "Accepted recommendation (Q18)"
    rejected: []
  - id: D20
    question: What happens to qa-scenarios.md's specs line in server mode?
    answer: "It stays uncommitted, and nothing edits qa-scenarios.md after the approving move except through re-approval, so the server's byte-equal checks on the archive push and the change approval hold"
    by: agent
    why: "Pinning specs after approval changed the approved bytes, so every archive push and change approval would fail"
    rejected: ["pin specs before approval"]
  - id: D21
    question: Where may an in_progress change resume?
    answer: "Only on the branch that holds its draft or open change request; elsewhere preflight stops naming that change request and its branch"
    by: agent
    why: "The server allows a second change request linked to one change, which would split its review"
    rejected: []
  - id: D22
    question: How does a build thread in another environment get the change?
    answer: "The build takes the files with change pull and creates its own branch under the existing branch rules when it starts on the default branch; when the base must be the current branch, gf-change-write pushes that branch before handing off, or keeps the build in the session"
    by: agent
    why: "gf-change-write commits nothing, so another orb would otherwise get neither branch nor files"
    rejected: []
  - id: D23
    question: What about other planned changes left uncommitted in the checkout?
    answer: "Another change's untracked goodflows/changes/<other id>/ neither blocks preflight's clean-tree check nor is committed by the build"
    by: agent
    why: "Under D3 every planned change stays untracked, so the build must step around them"
    rejected: []
  - id: D24
    question: What does a gf-change-land answer that changes the person's decisions do once a change request exists?
    answer: "Before archiving it takes D9's path: close the change request, move the change to ready_for_human, push, re-approve, reopen. gf-change-write meeting change_locked tells the person to route the edit that way"
    by: agent
    why: "The server refuses ordinary pushes in progress and in review, so only D9's path lets the edit through"
    rejected: []
  - id: D25
    question: Does the approval-time merge yes lapse on re-approval by any route?
    answer: "Yes: it lapses whenever the server shows approved_version cleared or changed, whether by a held answer, a gf-change-land answer or a dashboard move"
    by: agent
    why: "Widens D17 to match the old rule, which lapsed whenever the change went back to status: proposed by any route"
    rejected: ["only on a held answer"]
  - id: D26
    question: How is a local-mode build re-approved after a held answer?
    answer: "The run writes the edit and stops; the person's next own message asking to build the change is the re-approval"
    by: agent
    why: "Local mode has no server moves, and D6 already makes a build request the approval"
    rejected: []
  - id: D27
    question: Can a change planned or archived in local mode ship in server mode?
    answer: "No: it ships and merges only in local mode. A non-local run stops and names change new, push and approval for an unarchived change, or gf-change-merge --local for an archived one"
    by: agent
    why: "Such a change has no server record or summary, so server mode cannot read it"
    rejected: []
  - id: D29
    question: Does gf-change-request check the goodflows version for every branch?
    answer: "Only when the branch implements a goodflows change"
    by: agent
    why: "It also writes claims for change requests with no goodflows change, which need no change commands"
    rejected: []
  - id: D30
    question: When does preflight pull the change?
    answer: "Only when the build branch holds no committed goodflows/changes/<id>/; a pull refused for local edits stops, naming the files and saying to push them first. With a committed copy, preflight uses it and does not pull"
    by: agent
    why: "A resumed build carries found-while-building edits that a pull would refuse or a forced pull would discard"
    rejected: ["pull --force", "always pull"]
  - id: D31
    question: What stops a second change request for one change?
    answer: "A build of a change whose change request was closed for re-approval runs only on that change request's branch. After claiming, when change show lists more than one draft or open change request for the change, the run with the higher-numbered one closes it and stops"
    by: agent
    why: "The server allows several change requests per change, which splits the review"
    rejected: []
  - id: D32
    question: What does preflight do in the states no rule covered?
    answer: "ready_for_agent with an archived version on a branch without its summary stops, naming the archived version; in_progress with no change request gets a new draft; a brief that forbids building or opening a change request stops before the change is claimed"
    by: agent
    why: "Each would otherwise leave a build with no files, no change request, or a claimed change nobody builds"
    rejected: []
  - id: D33
    question: What does the approving move check first, and what happens when it is refused?
    answer: "The session that gets the typed approval pulls first; edits the person has not been shown in this session, including a merge its own push made, are shown and the approval asked again. The move names the version shown. Any refusal stops without a retry: change_invalid is fixed, pushed and shown, version_conflict is pulled and shown, and both wait for a new typed approval"
    by: agent
    why: "Otherwise a retry or a clean merge approves bytes the person never saw"
    rejected: []
  - id: D34
    question: What does approver_forbidden tell the person?
    answer: "It names the project's approver policy and who may approve, and starts no build; once another member approves, the person's request to build starts it"
    by: agent
    why: "Under other_member the agent pushes with the person's key, so the person can never approve their own version"
    rejected: ["approve from the change page"]
  - id: D35
    question: Which archived version does gf-change-merge check?
    answer: "The server's latest archived version, which must be the one the summary names; otherwise it stops naming both"
    by: agent
    why: "A later archive push can store a newer archived version than the branch's summary"
    rejected: []
  - id: D36
    question: What does an answer that changes the person's decisions do after the change is archived?
    answer: "It edits goodflows/specs/ directly with the person's answer as the approval; a changed qa-scenarios.md is uploaded to the change request for the person to approve in gf-change-land; the server's archived version stays as the approved plan"
    by: user
    why: "Accepted recommendation (Q19): re-archiving is out of scope (Q15 on archive-changes-to-summary)"
    rejected: ["re-approval on the server after archiving"]
  - id: D37
    question: What does preflight do with a committed copy older than the approved version?
    answer: "When change status reports the committed copy behind or diverged, preflight commits the local found-while-building edits, pulls the change, which merges them into the approved version, and commits the result before it saves the approved text; a conflicted pull stops, naming the files"
    by: agent
    why: "Found while building: after a re-approval of edits made in another session, a build that kept the committed copy would build, check and archive the older version, and the archive push would store it over the approved one"
    rejected: ["always use the committed copy"]
  - id: D38
    question: Does preflight pull a change an earlier run already archived?
    answer: "No: when the branch holds the change's archive summary or archived directory, preflight neither pulls nor commits the change"
    by: agent
    why: "Found while building: change pull refuses an archived change, so a verdict-loop resume of an archived build would stop in preflight"
    rejected: []
  - id: D39
    question: What does a skill do when the server answers with a 5xx?
    answer: "The same as when the server cannot be reached (D13): every gf-change-* skill and gf-change-request keeps the local files and stops with the error, and none continues in local mode by itself"
    by: agent
    why: "Found while building: only gf-change-write's requirement stated D13, and a 5xx leaves the server's state as unknown as no answer does"
    rejected: []
  - id: D40
    question: Does the requirement name the build branch a build creates on the default branch?
    answer: "Yes: a build that starts on the default branch first creates a build branch named after the change id, under gf-change-write's branch rules (D22)"
    by: agent
    why: "Found while building: D22 decided it, but the requirement did not say so"
    rejected: []
  - id: D41
    question: Does the requirement say gf-change-write pushes the current branch before a build thread in another environment?
    answer: "Yes: when the build goes to a build thread in another environment and the build branch must start from the current branch, gf-change-write pushes the current branch first (D22)"
    by: agent
    why: "Found while building: D22 decided it, but the requirement did not say so"
    rejected: []
  - id: D42
    question: Where does gf-change-request read the intent set of a change archived in local mode?
    answer: "From qa-scenarios.md in the change's goodflows/changes/archive/<date>-<id>/ directory, which has no summary or server version (D27)"
    by: agent
    why: "Found while building: D12 covers an unarchived change and one archived with a summary, not a local-mode archive"
    rejected: []
  - id: D43
    question: How do ship, gf-change-request and gf-change-merge treat other changes' untracked directories, and what does ship's hiding leave behind?
    answer: "Another change's untracked goodflows/changes/<other id>/ stops none of preflight, ship, gf-change-request or gf-change-merge, and none commits it. Ship hides those directories in info/exclude only while it runs and leaves the ignore files as it found them; the orchestrator removes a block ship left, preflight removes a stale block of its own change, and preflight stops, naming the other change, when another change's block hides this change's directory"
    by: agent
    why: "Found while building: D23 named only preflight and the build, so gf-change-merge stopped on another planned change and never took its lease, and info/exclude is shared by every worktree, so a ship killed mid-wait or running in another worktree left a directory ignored that a later preflight could not commit"
    rejected: ["move the other directories out of the checkout during ship"]
  - id: D44
    question: What does preflight do with a committed copy when change status reports it untracked?
    answer: "It compares the copy as the branch first committed or last pulled it with the approved version. When they match it uses the copy; otherwise it commits the local edits, restores the copy to the bytes it came from, pulls, and reapplies the edits. It stops naming the files when the pull or the reapply conflicts or is refused, or when the copy matches no server version"
    by: agent
    why: "Found while building: a fresh checkout has no sync record, so status reports untracked, and under D37 the build would run on version N while N+1 is approved"
    rejected: ["always pull an untracked copy"]
  - id: D45
    question: What do the skills do when the server has no change state route?
    answer: "gf-change-write, on a bare 404 from change move, and gf-change-build, when the server's OpenAPI document lacks the state route, keep the local files and stop, saying the GoodFlows server must be upgraded"
    by: agent
    why: "Found while building: D15 covers an older CLI only, and an older server answers change move with a bare 404 that would otherwise read as a missing change"
    rejected: []
links:
  threads: ["https://ampcode.com/threads/T-01a247d3-57a7-72de-aed3-6517c67221e3"]
left_to_builder:
  - "The wording of each skill's instructions and reports, as long as each report names the change's server state and the next step"
  - "How verify-goodflows-cli drives a skill session (scratch app, stub skills, session driver, how a held question is forced and a relayed message is presented), with the bars that a session uses only the run's disposable key and never the orb's own, and that a Must scenario's run finishes in under 30 minutes"
  - "Wording of every error a person reads, with the bar that each names the input or state at fault and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test or a verify run"
---

## Why

tbrewer wants goodflows changes to be project-management items with the server as the source of truth. The three CLI changes before this one give the CLI the server workflow; the gf-* skills still set and read `status`, commit proposals to the repo and read archived directories, so they break against the new server until they move to it.

## Context

Today gf-change-write writes `goodflows-change/1` with `status: proposed`, sets `status: approved` on the person's approval and commits the change on the build branch. gf-change-build's preflight requires `status: approved`, opens the change request at ship, right before the first push and after close archives, and sends a change back to `status: proposed` when a held answer changes the person's decisions. gf-change-land compares the intent set with the file approved in gf-change-write. gf-change-build's preflight already assumes the change is uncommitted, while gf-change-write commits it; the two disagree today. gf-change-merge, gf-change-request and gf-change-land read `goodflows/changes/archive/<date>-<id>/`.

After the earlier changes, the server holds each change's state; a change in progress takes no ordinary push and a person may only abandon it; a draft change request linked to an approved change moves it to In progress; closing every linked change request returns it to Ready for agent with its approval; `cr scenarios upload` sends `approval: "change"`; `change archive` leaves a summary in server mode and the full directory with `--local`. It ships in the one CLI release after the three earlier CLI changes.

## Approaches

- **A', picked:** no start move; the build opens its change request as a draft at preflight, and re-approval goes through closing and reopening it. Needs no server change, at the cost of a draft change request from the start of a build and a close and reopen on re-approval.
- **B:** a new server move from In progress back to Ready for human; needs a seventh goodflows_web change and still the close and reopen once a change request exists.
- **C:** record re-approval in the thread only; the server's approved version would not be what was built.
