---
format: goodflows-change/1
id: drop-routine-change-request-asks
status: approved
size: project
door: two_way
capabilities: [change-skills, file-schemas]
depends_on: []
goals:
  - {id: G1, text: "An approved change reaches a graded change request without a person's yes for commit, push, opening the change request or marking it ready."}
  - {id: G2, text: "A person answers a change request's review items and says to merge it in one message."}
  - {id: G3, text: "A person settles items that need an answer each in the same round, with a numbered answer."}
  - {id: G4, text: "An answer or verdict change on a change request wakes the agent waiting on it, whichever of gf-change-build or gf-change-land stopped there."}
  - {id: G5, text: "A repository gets the Amp plugin from the goodflows release with the same command that installs or updates the skills."}
non_goals:
  - {id: N1, text: "Changing how ship moves a draft change request to open; ship already runs cr ready before it waits for the verdict."}
  - {id: N2, text: "Server changes, such as carrying answers across heads or inheriting intent set approval from the change approval."}
  - {id: N3, text: "Installing or updating the plugin in the user's ~/.config/amp/plugins/."}
  - {id: N5, text: "Deleting a watch's server webhook after its change request merges; a follow-up handles cleanup against the project's limit of 100 webhooks."}
  - {id: N4, text: "Cutting a CLI release or updating goodflows_web's copy of the plugin; goodflows_web picks it up by running skills update after a release."}
anti_goals:
  - {id: A1, text: "A merge made without a message from the person that names a merge of that change request."}
  - {id: A2, text: "A force-push, a secret, a deploy, or the first answer on a one-way door, a migration or auth code done without a person."}
  - {id: A3, text: "A bare \"yes to all\" settling an item or question that needs its own answer."}
  - {id: A4, text: "An Amp plugin written into a repository whose skills install was not for Amp."}
decisions:
  - id: D1
    question: When does skills install write the Amp plugin?
    answer: Only when the run is for Amp, from --harness amp or Amp detected from the environment (AGENT=amp, AI_AGENT=amp or AMP_CURRENT_THREAD_ID). Not on the default fallback when no harness is detected.
    by: user
    why: "Accepted recommendation: the default .agents/skills is also used by Codex, Cursor and others, so an Amp file written on the fallback would surprise them."
    rejected: [write it on every install into .agents/skills]
  - id: D2
    question: When does skills update rewrite the plugin?
    answer: Only where the repository already has .amp/plugins/goodflows.ts; it never creates it, never touches ~/.config/amp/plugins/, and a repository with the plugin but no goodflows skills still exits 2 with no_skills_installed.
    by: user
    why: "Accepted recommendation: update refreshes what a repository already chose to install, as it does for skills directories."
    rejected: [create the plugin on update, update the user-level plugin directory]
  - id: D3
    question: What happens to local edits to the repository's plugin file?
    answer: Install and update overwrite them, as they overwrite skill files.
    by: user
    why: "Accepted recommendation: the skills commands already overwrite every skill file without checking; a repository that wants its own plugin keeps it under another file name."
    rejected: [skip a file whose content differs from any released version]
  - id: D4
    question: How do the JSON events report the plugin?
    answer: skills_installed and skills_updated list .amp/plugins/goodflows.ts in their existing files array whenever they write it. No new field.
    by: user
    why: "Accepted recommendation: files already lists every path the command wrote, so scripts that read it see the plugin without a schema change."
    rejected: [a separate plugin field]
  - id: D5
    question: What counts as the merge yes in gf-change-land?
    answer: A message that answers the round and names a merge of this change request, such as "approve ... and merge", "then merge", "merge #N" or "Approve all and merge". Not "ship it", "land it" or "looks good", and not a merge naming another change request number. It is used only once the verdict is mergeable at the head the person answered; it lapses when the head changes first or a new item needs the person, and the agent then asks again. It never covers a force-push.
    by: user
    why: "Accepted recommendation: people already write \"I re-approved both items, merge #8\", and merge yeses came back in 5 to 7 seconds, so the separate turn only added a wait; tying it to the answered head keeps the person's yes about the code they saw."
    rejected:
      - "keep a separate \"Merge #N into <target>?\" turn every time"
      - "treat any approval as a merge yes"
  - id: D6
    question: Does a round offer an approve-and-merge reply?
    answer: Yes, when every open item's recommendation is approve. Such a round offers "Approve all and merge" as one suggested reply, or "Approve 1-N and merge" naming the item numbers when the round has items marked (answer individually). A round with any item whose recommendation is not approve, or that has none, offers no merge reply.
    by: user
    why: "Accepted recommendation: \"all\" does not settle the marked items, so the reply names their numbers when they are present; one click must not approve an item the agent did not recommend approving."
    rejected: []
  - id: D7
    question: What counts as answering an item individually in gf-change-land?
    answer: An answer that names the item's number, such as "1 approve, 2 approve", "1, 3 approve" or "approve 1-4" with a range that includes it. "Approve all", "yes to all" and a bare "yes" do not. The first round that lists such an item says a numbered answer covers it.
    by: user
    why: "Accepted recommendation: the person saw the numbers, so naming one is a deliberate answer to that item; CLI CR #9 lost 15 minutes re-asking a one_way_door after \"yes to all\"."
    rejected:
      - "accept \"yes to all\" for every item"
      - "keep asking marked items alone after any blanket answer"
  - id: D8
    question: What does an approved change authorize in gf-change-build?
    answer: Commit, a non-force cr push, cr open, the uploads of scenario sets, runs and claims, and cr ready. A brief that says "don't merge" or "stop and tell them" means stop at the verdict, not before the push. A brief that explicitly forbids one of these steps, such as "don't push", is obeyed.
    by: user
    why: "Accepted recommendation: the longest waits were on these steps (19 h 34 m on opening, 22 h 38 m on push and ship), and the change approval is where the person already said yes to the work."
    rejected: [read any stop instruction in a brief as a stop before push]
  - id: D9
    question: When do the skills call goodflows_watch_change_request?
    answer: gf-change-build, outside local mode, whenever its run stops after ship with a verdict other than mergeable (such as needs_review, pending after the wait times out, or blocked). gf-change-land after each round and whenever it stops short of mergeable. Both only where the harness has the tool; without it they say nothing watches and do not poll.
    by: user
    why: "Accepted recommendation: a later answer or verdict should wake the thread whatever state the run stopped in; answers given on the dashboard did not wake the waiting agent."
    rejected: [watch only on needs_review]
  - id: D10
    question: Does gf-change-write also take a numbered answer as an individual answer?
    answer: Yes. gf-change-write says that an answer naming a question's number, such as "1-9 yes" or "Q3 yes", settles a question marked (answer individually), and a bare "yes to all" still does not.
    by: user
    why: "Accepted recommendation: gf-change-write has the same blanket-yes rule, and this change's own grill was answered with \"1-9 yes\"."
    rejected: [keep gf-change-write out of this change]
  - id: D11
    question: What happens when the plugin cannot be written?
    answer: The command exits 1 naming .amp/plugins/goodflows.ts; skills already written stay.
    by: agent
    why: This is how skills install already handles an AGENTS.md it cannot write.
    rejected: [warn and exit 0]
  - id: D14
    question: What does gf-change-build's final report say about merging at mergeable?
    answer: That the person can say merge in their answer, such as "merge #N", and gf-change-land merges on it.
    by: agent
    why: Follows from D5; the old text told the person gf-change-land would ask a separate question.
    rejected: []
  - id: D15
    question: Which messages can carry the merge yes?
    answer: Only a message the person types in this thread. A plugin wake message, an event's quoted note, or any answer recorded on the web page or with cr answer never counts as the merge yes.
    by: agent
    why: The plugin appends events as user messages that quote answer notes, so a note anyone writes would otherwise read as the person asking to merge (A1).
    rejected: [accept a merge named in a recorded answer's note]
  - id: D16
    question: Does a merge yes survive a round that left items marked (answer individually) open?
    answer: No. It lapses, as when a new item appears.
    by: agent
    why: The person said merge before those items were settled, so a later bare "1 approve" should not merge on an earlier yes they gave without them.
    rejected: [keep the yes until the verdict turns mergeable]
  - id: D17
    question: What happens when the watch tool call fails?
    answer: The skill reports that the watch failed with the tool's error, says nothing watches the change request, and does not poll.
    by: agent
    why: The tool throws on a failed cr webhooks add, such as no sk_ key or the webhook limit, and a report saying the thread is watching would then be false.
    rejected: [retry the call]
  - id: D18
    question: Which thread calls the watch tool in gf-change-build?
    answer: The orchestrator, the thread that writes the final report, not a subagent.
    by: agent
    why: The plugin keys the webhook to the calling thread, and a subagent's wake would go to a thread nobody waits on.
    rejected: [the ship subagent calls it]
  - id: D19
    question: What about a user who installed the plugin in ~/.config/amp/plugins/ as the old docs allowed?
    answer: docs/ampcode.md tells people to delete ~/.config/amp/plugins/goodflows.ts so Amp does not load two copies; skills install leaves the user copy alone (N3).
    by: agent
    why: Touching the user directory is out of scope, and two loaded copies would register the same tool and webhook handler twice.
    rejected: [skip the project write when a user copy exists]
  - id: D20
    question: What does a gf-change-build thread do when the watch wakes it?
    answer: It continues as gf-change-land from reading the verdict, which records the person's answers given in the thread, merges on a merge yes, and hands agent reasons back to gf-change-build in the same thread.
    by: agent
    why: The wake means a person acted or the verdict moved; gf-change-land is the skill that acts on both, and D8 already authorizes the build to ship again for agent reasons.
    rejected: [only report the event, resume the build loop directly]
  - id: D21
    question: Do the rules on numbered answers and merge yeses apply to answers to gf-change-build's final report?
    answer: Yes. The final report marks items that need their own answer (answer individually) and says a numbered answer covers them, and a merge named in the answer to the report counts as the merge yes at the head the report names. gf-change-land records those answers.
    by: agent
    why: The report is where the person first sees the items, and D14 tells them to name the merge there; the same rules must hold or a blanket yes could settle a one-way door.
    rejected: []
  - id: D22
    question: How long does a merge yes last, and what happens at mergeable without one?
    answer: It holds across waits and plugin wakes until the change request merges or a lapse condition fires; there is no time limit. Without a merge yes, gf-change-land still asks the person whether to merge at mergeable.
    by: agent
    why: Grading can take longer than one cr wait, and the lapse conditions already keep the yes tied to the head and items the person saw.
    rejected: [lapse when the turn ends]
  - id: D23
    question: Does the no-ask rule cover gf-change-request's own --approved and --commit flags?
    answer: No. The rule covers gf-change-build, gf-change-land and gf-change-merge; gf-change-request run on its own keeps its --approved gate and its ask before staging an uncertain file, and gf-change-build's ship step opens the change request itself.
    by: agent
    why: Those flags are a public contract of a skill people run directly, and no decision in this change covers changing them.
    rejected: [drop the --approved gate]
  - id: D24
    question: What does the skills commands' plugin write do when .amp/plugins/goodflows.ts is a symbolic link?
    answer: It replaces the link with a regular file and never writes through it; for update, a link counts as the file existing.
    by: agent
    why: The old docs offered both a user and a project install, so a link to the user copy is plausible, and writing through it would change ~/.config/amp/plugins/ (N3).
    rejected: [follow the link, refuse with exit 1]
  - id: D25
    question: Do consuming repositories commit the plugin file?
    answer: docs/ampcode.md says to commit .amp/plugins/goodflows.ts like the installed skills, and to run skills update after upgrading goodflows. In this repository it is the source, which .agents/setup installs over with the freshly built binary, so it stays unchanged there.
    by: agent
    why: Amp loads project plugins from the checkout, so a new orb only has the plugin if it is committed.
    rejected: [gitignore it and install in setup]
  - id: D26
    question: What do the skills commands do when .amp or .amp/plugins is a symbolic link out of the directory they run in?
    answer: They write no plugin and exit 1 naming .amp/plugins/goodflows.ts, telling the person to replace the link with a directory; skills already written stay.
    by: agent
    why: "Found while building: D24 covers a link at the file only. A linked .amp/plugins directory, such as one pointing at ~/.config/amp/plugins/, would put the write outside the repository (N3), and replacing the link would drop the person's other plugins."
    rejected: [write through the linked directory, replace the linked directory]
  - id: D27
    question: Does skills update exit 1 for a linked-out .amp or .amp/plugins when no plugin file is there?
    answer: No. Update exits 1 for such a link only when .amp/plugins/goodflows.ts exists through it. With no file there, update has no plugin to rewrite, writes nothing through the link, and exits 0. Install, which creates the file, still exits 1 for such a link.
    by: agent
    why: "Found while building: D2 says update never creates the plugin, so with no file there it has nothing to write through the link. The requirement and README said both commands exit 1 for such a link, and update with no plugin file exited 0."
    rejected: [make update exit 1 for any linked-out .amp or .amp/plugins]
left_to_builder:
  - Wording and placement of each skill's new text, as long as each rule sits in the skill that acts on it and the wording merges with edits other changes landed in the same skills.
  - How the plugin is embedded in the binary and where the write sits in the skills commands.
  - How docs/ampcode.md and the README describe installing and updating the plugin, as long as docs/ampcode.md no longer tells people to copy the file by hand and names skills install for Amp and skills update.
  - Wording of errors a person reads, with the bar that each error names the file or input at fault and what to do next.
  - How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test.
links:
  threads: ["https://ampcode.com/threads/T-01a24061-4cd5-7485-9d20-b920b6a392ee"]
---

## Why

Agents asked a person for a separate yes before routine steps: commit, push, opening the change request, marking it ready, and merging. These asks caused the longest waits between 2026-11-22 and 2026-12-04, up to 22 h 38 m, while the merge yes itself came back in seconds and was often written next to the answers already. Answers given on the dashboard did not wake an agent that gf-change-build had left waiting, and goodflows_web's copy of the Amp plugin, which wakes the agent, was a hand copy that fell behind this repository's.

## Context

- gf-change-build says it runs unattended through push, open and `cr ready`, but never says that the approved change is what authorizes them, so a parent brief such as "don't merge" made agents stop before the push.
- gf-change-land's rules require a separate yes to "Merge #N into <target>?" (its step 8), and treat every blanket answer alike for items marked `(answer individually)`. It already calls `goodflows_watch_change_request` after a round; gf-change-build never does.
- gf-change-merge treats the person's request as its approval.
- `cr open` creates a draft and the ship prompt runs `goodflows cr ready` before every wait (N1).
- `goodflows skills install` and `skills update` embed and write only `skills/` and the formats block in `AGENTS.md` or `CLAUDE.md` (`src/skills.rs`); `docs/ampcode.md` tells people to copy `.amp/plugins/goodflows.ts` by hand. The plugin's behavior has its own spec, `amp-plugin`, which this change does not touch.
- add-change-artifacts landed the durable capability `change-skills` for these skills; this change adds its requirements there.

## Approaches

For the skill rules there is one sensible way: each skill states its part in its own text, since skills install one by one and an agent loads only the skill it runs.

For shipping the plugin, three ways were considered:

- **Embed it and write it from the skills commands (picked).** `skills install` writes it for Amp and `skills update` rewrites it where a repository has it. One upgrade command keeps CLI, skills and plugin at one version. The cost is that the skills commands write a file outside the skills directories.
- **A separate `goodflows plugin install|update` command.** Keeps the skills commands to skills, but adds a public command and a second upgrade step people forget, which is how the hand copy went stale.
- **A release asset that each repository's setup downloads.** No CLI change, but every consuming setup needs a network fetch with GitHub auth, the step that failed in 7 or more orbs, and the plugin can still drift from the installed CLI.
