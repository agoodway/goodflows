## MODIFIED Requirements

### Requirement: An approved change authorizes the steps up to the verdict
Refs: D11, G3
The gf-change-build skill SHALL state that an approved change authorizes the run to commit, push with `goodflows cr push` without force, open the change request, upload scenario sets, runs, code reviews and claims, and run `goodflows cr ready`, with no further yes from a person; that a brief telling it not to merge, or to stop and report, means stopping at the verdict, not before the push; and that a brief explicitly forbidding one of these steps, such as "don't push", is obeyed. Merging, force-pushing, secrets, deploys and the first answer on one-way doors, migrations and auth SHALL stay a person's call, except that a recorded merge approval SHALL authorize the merge as *A recorded merge approval is a merge yes* says, and a recorded answer SHALL settle a held question as *gf-change-build applies answers recorded on the server* says. None of gf-change-build, gf-change-land and gf-change-merge SHALL ask a person whether to commit, push, open the change request or mark it ready.

### Requirement: The skills stop on an older goodflows
Refs: D11, D14, G3
Each gf-change-* skill, and gf-change-request only when the branch implements a goodflows change, SHALL first check that the installed goodflows has `goodflows change move`, and otherwise SHALL stop before any other step, saying to upgrade goodflows. When the server has no change state route, gf-change-write and gf-change-build SHALL keep the local files and stop, saying the GoodFlows server must be upgraded. When a goodflows command cannot reach the server, or the server answers with a `5xx`, each skill SHALL keep the local files, stop with the error, and SHALL NOT continue in local mode by itself. Only for gf-change-build's code review uploads and their reconciliation reads, the builder SHALL instead report the failure and continue in full mode.

## ADDED Requirements

### Requirement: Distribute a self-contained production reviewer
Refs: D1, G1
`goodflows skills install` and `skills update` SHALL deliver `gf-review` and all required references for every supported harness, alongside the build skill, without modifying separately installed GoodStack skills. The installed reviewer SHALL work without a global skill, GoodStack configuration, a GoodFlows source checkout or an external model CLI.

### Requirement: Run production review in every build mode
Refs: D1, D10, G1, G3
`gf-change-build` SHALL use bundled `gf-review` even when `gs-review` is present, across local and full builds and all supported change types, including those without scenarios. Review the whole branch in verification and repair rounds. Missing or incomplete review SHALL yield `not_verified` with a reason in the build record and final report, never a skipped success. Preserve unrelated verification and approval rules.

### Requirement: Route findings through existing repairs
Refs: D8, D10, D15, G3
The builder SHALL route confirmed blockers as critical and confirmed should-fix findings as warnings, lowering plausible findings one level. Preserve existing scope filters for intermediate repair and verdict rounds, existing code versus spec ownership, human decisions and escalation limits. Hold suggested test deletions and an unrecognized one-way door for a person. Keep comment cleanup report-only. Preserve actionable evidence even if publication fails. Reviewers never apply repairs.

### Requirement: Review the final clean commit
Refs: D4, D10, G3
Before shipping a head or completing a local build, the builder SHALL review the full clean committed branch after close, including archive changes, and repeat for subsequent committed changes including publication-time maintenance. Never promote a working-tree review. Route newly discovered risks without intermediate scope filters through the same bounded repairs, respecting archived-change rules. Verify corrections and review the resulting commit again. Record any missing review as unverified, without adding a merge gate.

### Requirement: Submit all eligible rounds to the linked request
Refs: D9, D11, D14, G3
When publication is allowed, full builds SHALL submit each validated complete branch round through `cr code-reviews upload` to the original linked project and request, including earlier dirty and negative rounds, before the verdict handoff. Keep held rounds pending until publication is allowed. Never post local builds, focused reviews, incomplete work or to a substituted destination. Preserve the original ID and document for retries. Use CLI recovery without multiplying its retry budget. Report each round's upload status and server coverage separately from its outcome. Keep refused or uncertain records locally with a next step, without automatic replay of permanent refusals, code repairs for transport errors or blocking otherwise successful work.

### Requirement: Resume only matching review work
Refs: D12, D14, G3
On resume the builder SHALL reuse a complete result only with proof of identical commit, reviewed contents including any dirty inputs, base, scope, guidance, effective preferences and review methodology. If uncertain, review again with a new ID. Server `covers_head` alone is insufficient. Keep delivery state separate from review reuse, reconcile uncertain submissions by original ID and destination before further attempts and never duplicate a confirmed record.
