---
format: qa-scenarios/2
source: intent
change: "drop-routine-change-request-asks"
specs: 3a72141f5f521832cd29374a2b5c828be1b685c4
review: null
scenarios:
  - id: 1
    name: "gf-change-build names what an approved change authorizes and reads a don't-merge brief as stop at the verdict"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "An approved change authorizes the steps up to the verdict"
        implied: true
  - id: 2
    name: "No change request skill asks before commit, push, open or ready"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "An approved change authorizes the steps up to the verdict"
        implied: true
  - id: 3
    name: "gf-change-land takes a merge named with the answers as the merge yes, only at mergeable"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A merge named with the answers is the merge yes"
        implied: true
  - id: 4
    name: "gf-change-land offers an approve-and-merge reply"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A merge named with the answers is the merge yes"
        implied: true
  - id: 5
    name: "A numbered answer settles a marked item and yes to all does not"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A numbered answer settles an item that needs its own answer"
        implied: true
  - id: 6
    name: "gf-change-build watches a change request it leaves short of mergeable"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build watches a change request it leaves short of mergeable"
        implied: true
  - id: 7
    name: "gf-change-land watches whenever it stops short of mergeable"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-land watches whenever it stops short of mergeable"
        implied: true
  - id: 8
    name: "gf-change-merge accepts the merge yes and still checks the verdict"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-merge accepts the merge yes gf-change-land took"
        implied: true
  - id: 9
    name: "gf-change-write takes a numbered answer for a marked question"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write takes a numbered answer as a question's own answer"
        implied: true
  - id: 10
    name: "skills install for Amp writes the plugin byte for byte"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "skills install writes the Amp plugin for Amp"
        implied: true
  - id: 11
    name: "skills install without Amp writes no plugin"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "skills install writes the Amp plugin for Amp"
        implied: true
  - id: 12
    name: "skills update rewrites an existing plugin and creates none"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "skills update rewrites an Amp plugin the repository has"
        implied: true
  - id: 13
    name: "skills update with no skills installed leaves the plugin alone"
    priority: must
    covers:
      - capability: "file-schemas"
        requirement: "skills update rewrites an Amp plugin the repository has"
        implied: true
  - id: 14
    name: "An unwritable plugin path fails install with the file named"
    priority: should
    covers:
      - capability: "file-schemas"
        requirement: "skills install writes the Amp plugin for Amp"
        implied: true
---

# QA: drop-routine-change-request-asks

Run these against a goodflows binary built from the branch, in empty scratch directories, with no server. The skill scenarios read the skill files `goodflows skills install --harness amp` writes, so they check what consuming repositories get.

## Scenarios

### 1. gf-change-build names what an approved change authorizes and reads a don't-merge brief as stop at the verdict (Must)

1. In an empty directory, run `goodflows skills install --harness amp` and read `.agents/skills/gf-change-build/SKILL.md`.
   - Expect: the skill says an approved change authorizes commit, a non-force `cr push`, opening the change request, the uploads and `cr ready` with no further yes.
   - Expect: it says a brief that says not to merge, or to stop and report, means stopping at the verdict, not before the push, and that a brief explicitly forbidding one of these steps is obeyed.
   - Expect: it says merging, force-push, secrets, deploys and the first answer on one-way doors, migrations and auth stay a person's call.

### 2. No change request skill asks before commit, push, open or ready (Must)

1. In the same directory, read every file under `.agents/skills/gf-change-build/`, `gf-change-land/` and `gf-change-merge/`.
   - Expect: no step tells the agent to ask a person whether to commit, push, open the change request or mark it ready.
   - Expect: the ship prompt still runs `goodflows cr ready` on a draft before it waits for the verdict.

### 3. gf-change-land takes a merge named with the answers as the merge yes, only at mergeable (Must)

1. Read `.agents/skills/gf-change-land/SKILL.md`.
   - Expect: a message that answers the round and names a merge of this change request ("and merge", "then merge", "merge #N") counts as the merge yes, with no separate "Merge #N into <target>?" turn.
   - Expect: it merges only once the verdict is mergeable at the head the person answered, and the yes lapses when the head changes first or a new item needs the person, after which it asks again.
   - Expect: "ship it", "land it", "looks good", a merge naming another change request number, a message naming no merge, a plugin wake message and a note recorded on the web page do not merge, and the yes never covers a force-push.
   - Expect: a yes given while an item marked (answer individually) stays open lapses, and the agent asks again.
2. Read the final report step of `.agents/skills/gf-change-build/SKILL.md`.
   - Expect: at mergeable it tells the person they can name the merge in their answer, such as "merge #N"; it does not say gf-change-land will ask a separate merge question.
   - Expect: it marks items that need their own answer (answer individually) and says a numbered answer covers them.
   - Expect: without a merge yes, gf-change-land still asks whether to merge at mergeable, and a yes holds across a wake until a lapse condition fires.

### 4. gf-change-land offers an approve-and-merge reply (Must)

1. Read the round step of `.agents/skills/gf-change-land/SKILL.md`.
   - Expect: a round whose every item is recommended approve offers "Approve all and merge" as a suggested reply, and a round with an item recommended otherwise, or with no recommendation, offers no merge reply.
   - Expect: when the round has items marked (answer individually), the offered reply names the item numbers instead of "all".

### 5. A numbered answer settles a marked item and yes to all does not (Must)

1. Read the rules and the record step of `.agents/skills/gf-change-land/SKILL.md`.
   - Expect: an answer naming the item's number ("1 approve, 2 approve", "1, 3 approve", "approve 1-4") counts as that item's own answer.
   - Expect: "approve all", "yes to all" and a bare "yes" leave a marked item open, and it is asked again.
   - Expect: the first round that lists a marked item tells the person a numbered answer covers it.

### 6. gf-change-build watches a change request it leaves short of mergeable (Must)

1. Read `.agents/skills/gf-change-build/SKILL.md` and its prompts.
   - Expect: outside local mode, when the run stops after ship on a verdict other than mergeable (needs_review, pending after the wait, or blocked on a person's reasons), the orchestrator itself, not a subagent, calls `goodflows_watch_change_request` with the change request number before the final report when the harness has the tool, and the report says the thread is watching.
   - Expect: without the tool, or when the call fails, the report says nothing watches the change request, quoting the error when it failed, and the skill does not poll.
   - Expect: in local mode, and at mergeable, it calls no watch tool.
   - Expect: a woken thread continues as gf-change-land from reading the verdict.

### 7. gf-change-land watches whenever it stops short of mergeable (Must)

1. Read `.agents/skills/gf-change-land/SKILL.md`.
   - Expect: it calls `goodflows_watch_change_request` after each round and whenever it ends its turn on an open or draft change request that is not mergeable, when the harness has the tool.
   - Expect: without the tool, or when the call fails, it says nothing watches, quoting the error when it failed, and does not poll.

### 8. gf-change-merge accepts the merge yes and still checks the verdict (Must)

1. Read `.agents/skills/gf-change-merge/SKILL.md`.
   - Expect: a merge the person named in a message gf-change-land took as the merge yes counts as its approval, at the head the person answered.
   - Expect: it still reads the verdict right before pushing, stops when it is not mergeable, and never force-pushes.
   - Expect: a verdict turning mergeable is not approval by itself.

### 9. gf-change-write takes a numbered answer for a marked question (Must)

1. Read `.agents/skills/gf-change-write/SKILL.md`.
   - Expect: an answer naming a question's number, such as "1-9 yes" or "Q3 yes", settles a question marked (answer individually).
   - Expect: a bare "yes to all" still does not settle such a question.

### 10. skills install for Amp writes the plugin byte for byte (Must)

1. In an empty directory, run `goodflows skills install --harness amp --json`.
   - Expect: exit 0, and `.amp/plugins/goodflows.ts` exists with the same SHA-256 as the repository's `.amp/plugins/goodflows.ts` at the built commit.
   - Expect: the `skills_installed` event's `files` lists `.amp/plugins/goodflows.ts`.
2. Write `local edit` into `.amp/plugins/goodflows.ts` and run the same command again with no flag but `AGENT=amp` set and no other harness variable.
   - Expect: exit 0, the file has the bundled SHA-256 again, and `files` lists it.

### 11. skills install without Amp writes no plugin (Must)

1. In an empty directory, with no harness variable set, run `goodflows skills install --json`.
   - Expect: exit 0, the skills are in `.agents/skills/`, no `.amp/` directory exists, and `files` does not list `.amp/plugins/goodflows.ts`.
2. In another empty directory, run `goodflows skills install --harness codex --json`, then `goodflows skills install --harness claude --json`.
   - Expect: both exit 0, and neither creates `.amp/`.

### 12. skills update rewrites an existing plugin and creates none (Must)

1. In a directory with goodflows skills in `.agents/skills/` and `.amp/plugins/goodflows.ts` holding `old`, run `goodflows skills update --json`.
   - Expect: exit 0, the plugin has the bundled SHA-256, and the `skills_updated` event's `files` lists `.amp/plugins/goodflows.ts`.
2. In a directory with goodflows skills and no `.amp/` directory, run `goodflows skills update --json` with `HOME` pointed at a scratch directory holding `.config/amp/plugins/goodflows.ts` with `old`.
   - Expect: exit 0, no `.amp/` directory is created, `files` does not list the plugin, and the file under the scratch `HOME` still holds `old`.
3. Make `.amp/plugins/goodflows.ts` in the first directory a symbolic link to the scratch `HOME`'s plugin, and run `goodflows skills update --json` again.
   - Expect: exit 0, `.amp/plugins/goodflows.ts` is a regular file with the bundled SHA-256, and the scratch `HOME`'s file still holds `old`.

### 13. skills update with no skills installed leaves the plugin alone (Must)

1. In a directory with `.amp/plugins/goodflows.ts` holding `old` and no goodflows skills, run `goodflows skills update --json`.
   - Expect: exit 2 with `no_skills_installed`, and the plugin still holds `old`.

### 14. An unwritable plugin path fails install with the file named (Should)

1. In an empty directory, create a directory at `.amp/plugins/goodflows.ts`, then run `goodflows skills install --harness amp`.
   - Expect: exit 1, the error names `.amp/plugins/goodflows.ts`, and the skills under `.agents/skills/` were written.
