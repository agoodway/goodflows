---
format: goodflows-change/2
id: refine-over-specification-checks
size: small
door: two_way
capabilities: [change-skills, change-validation]
depends_on: []
goals:
  - {id: G1, text: "Text added to a change after the over-spec check also gets checked for excess"}
  - {id: G2, text: "A goal, non-goal, anti-goal or decision the person agreed to is never dropped without telling them"}
  - {id: G3, text: "The person does not have to ask why a change they are asked to approve has validation warnings"}
non_goals:
  - {id: N1, text: "The server's count of scenarios, which a separate change in goodflows_web fixes"}
anti_goals:
  - {id: A1, text: "An over-specification check or warning that blocks a change"}
  - {id: A2, text: "A second round of questions from the checks"}
decisions:
  - id: D1
    question: When does the second over-spec pass run, and on what?
    answer: Once per version of the change, after the person's answers to the check questions are applied and before the handover, on only the lines added or rewritten since the first pass
    by: user
    why: "Accepted recommendation: at that point it covers text added for the builder check and text added for the person's answers."
    rejected: [run it before the question round, run the checks again until nothing is left]
  - id: D2
    question: What may the agent do with the second pass's findings?
    answer: Apply cuts without asking, as long as the behavior the person or the builder check settled stays. A finding that needs the person's view stays in the change and is named in the handover
    by: user
    why: "Accepted recommendation: the person still gets one round of questions."
    rejected: [ask the person about the findings]
  - id: D3
    question: What happens when two lines the person agreed to say the same thing?
    answer: Both stay unless the person says to drop one, and the handover points out the overlap
    by: user
    why: "Accepted recommendation: a repeated non-goal costs little, and losing one the person agreed to is the failure this change fixes."
    rejected: [delete one and tell the person]
  - id: D4
    question: Which scenarios does the warning about more than 3 scenarios skip?
    answer: Those the modified requirement already has with the same name and the same text, ignoring differences in whitespace. An edited or renamed scenario counts
    by: user
    why: "Accepted recommendation: the warning is about what the change adds, and a MODIFIED requirement must repeat the scenarios it keeps."
    rejected: [remove the warning, skip every scenario whose name the requirement already has]
  - id: D5
    question: Does the skill explain that the warning also counts copied scenarios?
    answer: No. It says that warnings are advice, that text is never cut only to silence one, and that the handover explains each one that remains
    by: user
    why: "Accepted recommendation: the explanation would be out of date once both counts are fixed."
    rejected: [describe the false warning in the skill]
  - id: D6
    question: Which version of a requirement are its scenarios compared with?
    answer: The one the offline checks already apply the delta to, which is the durable spec with the deltas of the change's active dependencies and the change's own renames applied
    by: agent
    why: A scenario copied from a dependency is as much a copy as one from the durable spec.
    rejected: [compare with the durable spec alone]
  - id: D7
    question: What does "once per version" cover?
    answer: One run of the checks, from the first over-spec check to the handover, however many versions are pushed in between. Edits the person asks for in reply to the handover are not checked again. An edit to an approved change starts a new run, as today
    by: agent
    why: Every push makes a new version on the server, so the second pass's own cuts would otherwise allow another. The person asked for the edits they make at the handover and sees them before approving.
    rejected: [another pass after each edit at the handover]
  - id: D8
    question: Does the protection of agreed lines cover the other checks?
    answer: Yes. No finding of any check removes an agreed line or changes what it says without the person. The agent asks in the question round, or in the second pass keeps the line and names the finding in the handover
    by: agent
    why: The review check's fixes are applied without asking, so an agreed line could still be lost that way.
    rejected: [cover the over-spec check only]
  - id: D9
    question: What if the second pass fails, or the agent can no longer tell what was added since the first?
    answer: It hands over anyway and says that the late additions were not checked
    by: agent
    why: The check is advice, so its failure must not hold a change (A1).
    rejected: [stop before the handover, check the whole change again]
  - id: D10
    question: Do the skill's own limits on a change still apply when validate only warns about them?
    answer: Yes. A change over its size limit is still split, and left_to_builder is still never empty
    by: agent
    why: These are the skill's rules, whatever validate reports. Treating them as optional would let oversized changes through with an explanation.
    rejected: [explain them in the handover like any other warning]
left_to_builder:
  - Wording and placement of the new text in gf-change-write and its check prompts, as long as the over-spec prompt says to judge a line by whether it decides something, not by its length.
  - How the agent finds the text added since the first pass, as long as it works in local mode and with files git does not track, and the second pass can still spot new text that repeats an older line.
  - The text of `goodflows agents` about the scenario warning, as long as it says which scenarios the offline checks count and does not claim the same of the server.
  - The wording of the scenario warning, as long as it names the requirement and how many scenarios counted.
  - Whether the scenario warning also appears when the modified requirement does not exist, as long as the existing error is still reported.
  - The verify skill's recipes and helpers for scenarios 1 to 3, as long as a session saves what each check was given and what it reported.
  - How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test.
links:
  threads: ["https://ampcode.com/threads/T-3ca398cb-6ee8-4bce-8ed3-5a3ac4e9fcdc"]
---

## Why

Planning add-code-review-records in goodflows_web showed three gaps in how gf-change-write looks for over-specification. Decisions and requirement text added to fix the builder check's findings were never checked for excess. The agent deleted three non-goals the person had accepted, because the over-spec check proposed it, and the handover did not say so. The person then had to ask why the change had validation warnings, and both warnings counted only scenarios the change had copied from the durable spec.

## Context

gf-change-write runs the builder check and the over-spec check at the same time, sorts their findings, asks the person one round of questions, and hands over. It says not to run the checks again for the same version. The over-spec check reads the change's files, the durable specs of its capabilities and the code it needs to judge a line, but never the conversation. Decisions in a change say who made them, but goals, non-goals and anti-goals do not, although the skill says they hold what the person said.

`goodflows change validate` warns when a requirement in a delta has more than 3 scenarios. A MODIFIED requirement repeats every scenario it keeps, so modifying a requirement that already has more than 3 always warns. The rule exists twice, in this repository's offline checks for `--local` and in the goodflows_web server, which validates by default. Until the change in goodflows_web lands, validation through the server still gives the false warning, and the two differ only in that warning.

`support-change-types` also edits gf-change-write and the offline checks, and `add-covering-scenarios-during-build` edits gf-change-write, but neither touches the same requirements. The changes land independently, and each later one resolves any merge conflict.

## Approaches

- One change in each repository, picked. Both counts get fixed and the warning stays useful for scenarios a change adds. It costs a second plan and approval.
- Only this repository. One approval, but validation through the server keeps giving the false warnings.
- Remove the scenario warning from both. The least code, but planners no longer hear when they add too many scenarios.
