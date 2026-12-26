---
format: goodflows-change/2
id: sync-several-feature-dirs
size: small
door: two_way
capabilities: [feature-index]
depends_on: []
goals:
  - id: G1
    text: One features sync uploads the feature files of several directories as one index, such as a framework's verify skill and a product's own recipes.
  - id: G2
    text: A feature id that two directories share fails validate and sync with both files named, and sends nothing.
non_goals:
  - id: N1
    text: Discovering product recipe directories without --dir; discovery still finds only the one verify-*/features directory.
  - id: N2
    text: Reading feature directories from goodflows.toml.
  - id: N3
    text: Any server change; the index body is unchanged.
anti_goals:
  - id: A1
    text: Letting one directory's file override another's by --dir order or any other precedence.
  - id: A2
    text: Removing dir from the JSON events that readers of a single directory take.
decisions:
  - id: D1
    question: What happens when two directories hold files with paths that share an id?
    answer: The same problem as two such files in one directory, feature id <id> is used by <file> and <file>; give each file its own id, and sync exits 1 with no request.
    by: user
    why: An override would let a product's copy keep stale globs after an upstream release moves code, leaving the moved files unmapped with no error. The server already refuses duplicate ids with 422, so failing locally only names the files earlier. A product that changes an upstream feature adds its own feature with its own id; one file can map to several features.
    rejected:
      - The last --dir wins; reordering flags would silently change which recipe counts.
      - An overrides key in front matter; nothing needs it yet, and it can be added later as an explicit opt-in.
  - id: D2
    question: In what order are features uploaded?
    answer: --dir order, then file name order within each directory.
    by: agent
    why: It keeps today's file name order for one directory and lets the caller decide the order across directories.
  - id: D3
    question: What does the JSON event say about the directories?
    answer: dirs, the list of directories read, always; dir, a string, only when exactly one was read.
    by: agent
    why: Existing readers of dir keep working for one directory, and a single dir string would misstate a sync of several.
  - id: D4
    question: What happens when the same directory is passed twice?
    answer: It is read once, compared by canonical path.
    by: agent
    why: Reading it twice would report every id in it as shared with itself, which names no real problem.
left_to_builder:
  - Exact help text and README wording.
---

## Why

Goodbase keeps a product's verify recipes in `app/apps/<app>/verify/`, apart from the framework's own verify skill, so an upstream update never touches product files. `features sync` reads one directory and each sync replaces the whole index, so a product can't have both its recipes and the framework's in its feature index: syncing one drops the other, and every changed file of the dropped side shows up as an unmapped area.

## Context

`--dir` takes one directory today, and without it sync uses the one `verify-*/features` directory under `.agents/skills`, `.claude/skills` or `.cursor/skills`. Duplicate ids among files with `paths` are already refused within that directory, before any request. The server refuses a body with duplicate ids with `422`.

## Approaches

Repeating `--dir` and checking the files of every directory together reuses the existing per-file and duplicate-id checks unchanged (D1). A config key for the directories was left out (N2): the flag covers the one caller that needs it, and a key can come later.
