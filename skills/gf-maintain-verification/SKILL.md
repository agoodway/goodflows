---
name: gf-maintain-verification
description: Repairs project verification controls and feature maps for intended changes and proves affected journeys. Use for concrete verification gaps or an explicit full audit, not a routine build scan or publication.
---

# Maintain verification without changing the product

For an explicit full audit use `gf-create-verification`'s full inventory and proof procedure across the requested apps, retaining custom controls. Otherwise work only on the supplied gaps.

## Map discovery (also for callers)

List `verify-*/features` under `.agents/skills`, `.claude/skills`, `.cursor/skills`, `.grok/skills` and any other project skill roots. Read project instructions and each project driver's map locations, including paths outside those roots. Resolve aliases and include every app, not just the one under test. When a directory is missing, ambiguous or unreadable, name it and what needs clarification; never substitute a partial list for publication. Send `{"version":1,"action":"inventory","data":{"dirs":[".agents/skills/verify-app/features"]}}` with all actual map directories on stdin to `goodflows skills run verify --json`. It returns validated `features` or rejects invalid or skipped files. For details run `goodflows features validate --json` with one `--dir <directory>` per map together. Only the caller may sync the same complete list, since each sync replaces the index.

## Targeted repair

1. Read the affected recipes and controls, the intended behavior from the approved change or project contract, and the observed results. A changed file alone is not drift. Check for new entry points in mapped files, missing paths, stale selectors, seeds and obsolete instructions. If intent is unclear or the product regressed, report expected versus observed to the builder and preserve the original expectation. Do not repair the product or change approved scenarios.
2. For an intended change update only the necessary project `verify-<app>` instructions, helpers, fixtures and maps. Read `goodflows schema show feature-file/1` before writing recipes. Keep stable IDs and relevant globs, including shared paths. Validate all maps together as above. Never drop coverage to silence a verdict.
3. Reuse applicable proof under `gf-verify`'s continuity rules; drive only affected journeys still needing proof with that runner. Return edits, evidence, regressions and remaining gaps. Identify which gaps prevent required proof: these block the build until resolved. Keep other gaps visible without adding a gate beyond policy. Never commit, push, open a change request or sync.
