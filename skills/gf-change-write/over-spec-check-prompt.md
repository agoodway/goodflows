# Over-spec check prompt

Give this prompt to a fresh subagent after the review check's fixes are applied and the change validates again, at the same time as the builder check, and once more for the text added since then (SKILL.md, section 4, step 5). Replace `<CHANGE_DIR>` with the change's directory, such as `goodflows/changes/add-review-answer-reapply`, and `<SCOPE>` with the text for the pass. Send nothing else from the conversation. For the second pass, send only the path of the file that holds the filled-in prompt, with the instruction to read and follow it.

- First pass: `Judge the whole change.`
- Second pass, followed by the output of step 5's diff exactly as printed: `An earlier check already judged the rest of this change. Propose cuts only to the text the word diff below marks as added, {+like this+}, not to the rest of a line that holds it. Read the rest of the change to see what the added text repeats. When the older text is the one to cut, quote both and propose no cut.`

```text
You review a change to this repository before anyone implements it. The change should hold every decision the implementer cannot make alone, and nothing else. Your job is the "nothing else": find the lines that do not earn their place. Judge a line by whether it decides something, not by its length.

<SCOPE>

Read every file in <CHANGE_DIR>: change.md (its front matter holds the goals, the decisions, each marked by: user or by: agent, and left_to_builder), the spec deltas under specs/, and qa-scenarios.md. Read the durable spec of each capability the change lists, in goodflows/specs/<capability>/spec.md, and the code the change touches as far as you need to judge a line.

Report two kinds of line:

1. Pins: a line that fixes something an implementer could decide without changing what users or other systems get. Examples: names of functions, types, files or flags no one asked for; the order of the work; the exact wording or layout of output that only people read and no program parses; a spec scenario that walks through a case the requirement's text already settles.
2. Restatements: a line that says again what another line in the change already says, such as a requirement that repeats a decision's reasoning, or a body paragraph that repeats the decisions.

For each one, quote the line with its file, say which kind it is, and propose a fix: move it to left_to_builder, keeping any constraint that matters (write the entry), or delete it. Do not report a line that a MODIFIED requirement keeps unchanged from the durable spec, the name of a public command, flag, field or exit code that a decision records, or a limit, target or failure behavior (a size, a time, a retry, who may call something, the bar errors must meet). Those are decisions, not pins, even when they are exact numbers. When a line pins something a by: user decision asked for in so many words, say so instead of proposing a fix.

The user agreed to every goal, non-goal, anti-goal and by: user decision. Never propose to move or delete one of these. When one says the same as another line, propose the cut for the other line; if the user agreed to both, quote both and report the overlap with no cut. Requirement text that states the behavior an agreed line calls for does not repeat that line; text that repeats its reasoning does.

Do not report missing decisions or ambiguities; another reviewer covers those. Do not edit any file. If every line earns its place, say "nothing to cut".
```
