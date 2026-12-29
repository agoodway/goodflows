## ADDED Requirements

### Requirement: The waiting orchestrator registers the handoff
Refs: D1, D3, D7, G1, G2
Outside local mode, `gf-change-write` at handover and `gf-change-build` when handing back a revision for approval SHALL call `goodflows_watch_change` themselves for the exact version awaiting review. They SHALL tell the person whether approval will start or resume work, that only holds known in this thread apply, and, if the tool is absent or fails, how to ask this thread to continue after approval. Failure SHALL neither block handoff nor start polling. Local mode SHALL register nothing.

### Requirement: The waiting thread acts only on verified approval
Refs: D1, D2, D3, D4, D5, G1, G2
On a wake the waiting thread SHALL independently recheck the same project, change, latest version, approved version, state and person move against GoodFlows before acting. A verified approval from any channel SHALL start `gf-change-build` under the normal branch rules or resume the waiting build on its existing branch with its progress and closed CR. The thread SHALL NOT start twice on typed approval and delivery, start if already claimed, act on supersession or failed verification, or override a known hold or prohibition. It SHALL report a blocked continuation and what is needed. A wake SHALL neither make the approving move nor grant merge authority. The existing typed-message rule governs making the move; a server-confirmed move needs no second approval to build through verdict.
