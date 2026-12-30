---
format: goodflows-change/2
id: add-covering-scenarios-during-build
size: small
door: two_way
capabilities: [change-skills, stored-changes, qa-scenario-sets, goodflows-changes]
depends_on: []
goals:
  - {id: G1, text: "An agent that finds a missing test scenario while building an approved change adds it and keeps going, without asking the person to approve the change again"}
  - {id: G2, text: "The person sees every scenario added after approval wherever they review the change"}
non_goals:
  - {id: N1, text: "Editing, removing or reordering an approved scenario, or changing the set's intro or front matter, without re-approval"}
  - {id: N2, text: "A goodflows command or field that reports the server's API version"}
  - {id: N3, text: "Changing the GoodFlows server, which goodflows_web CR #62 already changed"}
anti_goals:
  - {id: A1, text: "An added scenario that weakens or replaces what the person approved"}
  - {id: A2, text: "A build stuck on a server older than API 1.7.0 because it added a scenario"}
links:
  threads: ["https://ampcode.com/threads/T-a5838ef5-3f8f-4a03-afdf-edd94902af77"]
decisions:
  - id: D1
    question: What does the build do on a server older than API 1.7.0, which refuses an archive whose qa-scenarios.md is not the approved file byte for byte?
    answer: Add the scenario without checking the server's version first. When the archive push refuses qa-scenarios.md, put back the approved version's file, hold each added scenario as a question in held.md, and go on through the re-approval path that exists today
    by: user
    why: "Accepted recommendation: no goodflows command reads the server's version, and the same fallback also catches an addition that edits approved text by mistake. Answered in this thread's dialog Q1"
    rejected: [check the public /api/v1/version first and hold below 1.7.0, add a goodflows command or field that reports the server's version]
  - id: D2
    question: Under scenarios.approver other_member or admin, where the change approval does not count for a set with additions (content_differs), does the build still add scenarios?
    answer: Yes. The change stays approved; a person approves only the intent set in gf-change-land, which shows the additions
    by: user
    why: "Accepted recommendation: the server accepts the archive under every policy, so only the set's approval waits on a person. Answered in this thread's dialog Q2"
    rejected: [add only under any and hold as today under other_member or admin]
  - id: D3
    question: Where does the person see the scenarios added after approval?
    answer: In the change request description gf-change-request writes, in gf-change-land's round next to the intent set, and in the text output of goodflows cr scenarios upload, as well as on the dashboard, which already lists them
    by: user
    why: "Accepted recommendation: the person reviews in several places, and an addition they cannot see is one they cannot reject. Answered in this thread's dialog Q3"
    rejected: [gf-change-land's round and the upload output only, the dashboard only]
  - id: D4
    question: Does a merge named at approval still stand when the build added scenarios?
    answer: It stands when the server recorded the change approval on the uploaded set (channel change), additions included. When the server did not record it, as under other_member or admin, the merge yes lapses and gf-change-land asks again at mergeable
    by: user
    why: "Accepted recommendation: a recorded change approval means the server checked that the set only adds covering scenarios to what the person approved. Answered in this thread's dialog Q4"
    rejected: [any added scenario ends the merge yes]
  - id: D5
    question: Which additions may the build make?
    answer: Only new scenarios appended to qa-scenarios.md right after the last approved scenario inside the Scenarios section, each with a non-empty covers naming a requirement under the ADDED or MODIFIED heading of a delta in the change's approved version, any spec scenario it names belonging to that requirement in that delta, and no artifact cited. Every approved scenario, its front matter entry, the intro and the other front matter keys stay byte for byte as approved, apart from trailing whitespace the server ignores
    by: agent
    why: "This is the contract goodflows_web CR #62 checks, against the approved version's deltas; any other edit gets content_differs or a refused archive. A new artifact would need the person to see it, and the artifacts step runs before code changes"
    rejected: [let the build edit an approved scenario's steps when they are wrong]
  - id: D6
    question: Which priority may an added scenario have?
    answer: Any of must, should or could, chosen by the builder
    by: agent
    why: "The server allows any priority, and the missing scenario is often a Must the build needs to prove a requirement"
    rejected: [should or could only]
  - id: D7
    question: May the build add scenarios after the change is archived?
    answer: No. Once archived, a new scenario keeps today's path, uploaded to the change request for a person to approve in gf-change-land
    by: agent
    why: "The archive push is the last point the server checks additions against the approved version, and the archived version is the plan gf-change-merge drives"
    rejected: [add after archive under the same rule]
  - id: D8
    question: Is the merge-yes rule for additions a change to the existing "A merge named with the answers is the merge yes" requirement or a new one?
    answer: A new requirement that names the existing one and amends its lapse conditions, so this change does not rewrite a requirement that the approved change follow-orchestrator-decisions also modifies
    by: agent
    why: "Two changes that both replace the same requirement would overwrite each other's text when the second archives; naming the amended requirement keeps the two SHALLs from contradicting each other"
    rejected: [modify the existing requirement]
  - id: D9
    question: When does ship upload a set with added scenarios, given that it uploads only when the change request has no intent set today?
    answer: Whenever the change's qa-scenarios.md, or the archived version's once archived, differs from the change request's current intent set
    by: agent
    why: "Found by the review check: a resumed build has already uploaded the approved file, so its additions would never reach the change request, the server's check or the person's review"
    rejected: [upload only when no intent set exists]
  - id: D10
    question: What next step does the content_differs line give, now that it covers both an added and an edited set?
    answer: One that fits both cases, approving the set when it only adds scenarios or pushing and re-approving the change when it was edited, in the upload text and the agents guide
    by: agent
    why: "Found by the review check: today's step, push and re-approve, is wrong for additions under other_member or admin and contradicts D2"
    rejected: [keep today's next step]
  - id: D11
    question: What does gf-change-land recommend for an unapproved set that only adds covering scenarios?
    answer: Approve, once the change is archived and its own comparison with the approved version finds only additions the build may make; nothing before archiving or for any other difference
    by: agent
    why: "Found by the review check: without a recommendation the round blocks Approve all and merge, though the additions are the kind the person allowed. Found by the builder check: before archiving, an older server and other_member or admin give the same content_differs answer, and only an accepted archive push shows the server took the additions"
    rejected: [recommend nothing, as for any difference today]
  - id: D12
    question: After a refused archive holds the added scenarios, what do the person's answers lead to?
    answer: The push is held until they answer; an accepted addition sends the change back for re-approval, and when every addition is declined the build archives the approved file and the change stays approved
    by: agent
    why: "Found by the review check: without this, a refused archive could send the change back before the person answers, or leave a declined addition unresolved"
    rejected: [send the change back for re-approval at once]
  - id: D13
    question: After archiving, may ship replace a set uploaded for the person's approval with the archived version's?
    answer: No. Ship re-uploads a differing set except when the change request's current set was uploaded after archiving for the person's approval
    by: agent
    why: "Found by the builder check: D9 alone would overwrite the set D7's after-archive path uploads on purpose"
    rejected: [always re-upload the archived version's set when it differs]
  - id: D14
    question: Who does gf-change-land say may approve a set with additions under other_member or admin?
    answer: It names who may approve under the project's scenarios.approver, since the member in the thread, who opened the change request, often may not
    by: agent
    why: "Found by the builder check: under other_member the approval needs a membership other than the one that opened the change request"
    rejected: [recommend approve without naming the approver]
left_to_builder:
  - Wording of errors a person reads, as long as each names the input or state at fault and what to do next
  - How each requirement is tested, as long as breaking the behavior of any Must scenario fails an automated test
  - Wording and layout of the upload's text line that names added scenarios, as long as it lists every added id
  - How gf-change-request and gf-change-land lay out the added scenarios, as long as each shows its id, name and the requirement it covers
  - Where in the build's steps the addition is made and recorded, as long as each addition is recorded in the build report with the requirement it covers
---

## Why

While building an approved change, an agent often finds that a requirement needs one more test scenario. Today the skills and docs forbid any edit to `qa-scenarios.md` during a build, so the agent stops and asks the person to approve the whole change again. goodflows_web CR #62 (API 1.7.0) now accepts a set that only adds covering scenarios to the approved one, so that stop is no longer needed.

## Context

The server side is live on goodflows_web main 6c856de, API 1.7.0. Under `scenarios.approver` `any`, an intent upload with `"approval": "change"` keeps the change approval when it only adds scenarios to the approved `qa-scenarios.md`, and the response's `change_approval.added` lists them. Editing or removing an approved scenario, or changing the intro or front matter, gets `content_differs`. Under `other_member` or `admin` only the exact approved file is credited. An archive push accepts a set that only adds scenarios under every policy. The dashboard lists the added ids on the change approval.

On goodflows main 9568c2b, `goodflows change archive` makes no client-side check of `qa-scenarios.md`: it sends the directory and reports the server's refusal. `cr scenarios upload` passes `change_approval` through in `--json` unchanged, `added` included, but its text output never names the added scenarios. No goodflows command reads the server's version.

The rules that forbid the edit live in gf-change-build ("Who owns the spec", the build, verify, fix and close prompts), in gf-change-write's note on the approving move, and in the agents guide. gf-change-land's merge-yes exception and its intent set comparison assume byte equality.

follow-orchestrator-decisions (approved) and support-change-types (waiting for review) also edit the change-skills capability and the same skill files, without touching a requirement this change modifies.

## Approaches

D1 records the approaches: check the server's version before adding, add a version command to the CLI, or add first and rely on the archive push. The last was picked.
