---
format: goodflows-change/2
id: add-self-contained-review
size: project
door: one_way
capabilities: [change-skills, production-risk-review]
depends_on: [add-code-review-cli]
links:
  threads: ["https://ampcode.com/threads/T-46d802dc-b524-43c6-9d06-d4a2b0e6c890", "https://ampcode.com/threads/T-5a7bfd8c-52da-4908-a7d2-a45ffae12af8"]
goals:
  - {id: G1, text: "A downstream project can review production risk with only the installed GoodFlows distribution and its agent harness."}
  - {id: G2, text: "Use multiple models and as much context isolation as possible, and disclose what actually ran."}
  - {id: G3, text: "Keep an accurate review history through repairs and report the final committed code."}
non_goals:
  - {id: N1, text: "Changing merge policy, human approval rules, Web or the CLI evidence contract."}
  - {id: N2, text: "Installing providers, managing accounts or creating application verification skills."}
anti_goals:
  - {id: A1, text: "Passing off partial, stale, mixed or dirty evidence as a complete review of the clean head."}
  - {id: A2, text: "Letting reviewed content change its own rules, expose secrets or authorize spending."}
decisions:
  - {id: D1, question: "Which reviewer ships?", answer: "Bundle gf-review for standalone and build use. Adapt the useful gs-review methodology without depending on any global skill or source checkout.", by: user, why: "Accepted recommendation: a missing optional skill currently removes a production check.", rejected: ["prefer global gs-review"]}
  - {id: D2, question: "What does the invocation cover?", answer: "Review uncommitted work by default, include committed work from a base ref, or focus locally on a path or area. Keep focused results out of automatic reporting.", by: user, why: "Accepted recommendation: Web cannot distinguish focused coverage from full coverage.", rejected: ["post partial coverage as clean"]}
  - {id: D3, question: "Who sets review rules?", answer: "Use base versions of scoped REVIEW.md and shared GoodFlows config, eligible local overrides and trusted harness controls. Keep model preferences in TOML.", by: user, why: "Accepted recommendation: a change must not relax its own review.", rejected: ["use edited guidance"]}
  - {id: D4, question: "Which work may reviewers do?", answer: "Keep reviewers read-only and isolated. Give the coordinator safe checks and evidence handling. Verify every participant saw the same snapshot.", by: user, why: "Accepted recommendation: isolated threads can otherwise inspect a different checkout.", rejected: ["trust the branch name"]}
  - {id: D5, question: "How much review is needed?", answer: "Select by risk, combine compatible small-change roles, divide oversized work without losing whole-change analysis, and always run Fresh Eyes.", by: user, why: "Accepted recommendation: neither cost nor context limits justify silent omissions.", rejected: ["sample large diffs"]}
  - {id: D6, question: "How do reviewers run?", answer: "Prefer multiple models, cross-vendor second opinions and isolated threads. Honor role preferences, effort, concurrency, timeouts and strict fallback modes.", by: user, why: "The user wants single-model subagents only as a fallback.", rejected: ["default to the host model"]}
  - {id: D7, question: "Who can authorize charges?", answer: "Allow existing connections, subscriptions and ordinary thread compute. Require explicit session or trusted harness authorization for additional inference credits.", by: user, why: "Accepted recommendation: repository content cannot grant spending authority.", rejected: ["repository billing switch"]}
  - {id: D8, question: "What counts as a finding?", answer: "Try to refute each candidate in a separate pass. Report surviving risks with evidence, confidence and attribution. Keep advisory cleanup and scope comparisons separate.", by: user, why: "Accepted recommendation: a plausible concern and a demonstrated failure need different treatment.", rejected: ["publish unchallenged candidates"]}
  - {id: D9, question: "Which results are durable?", answer: "Save each safe completed review as validated code-review/1 JSON with a new UUID. Show the report locally. Keep incomplete work diagnostic only.", by: user, why: "Accepted recommendation: Web has no incomplete outcome and stored records are permanent.", rejected: ["ship on missing evidence"]}
  - {id: D10, question: "When do builds review and repair?", answer: "Review every build type and mode, including the final clean commit. Route new problems through the existing repair and escalation rules.", by: user, why: "Accepted recommendation: a working-tree review cannot prove the committed result.", rejected: ["relabel the last dirty round"]}
  - {id: D11, question: "Who publishes evidence?", answer: "Full builds automatically submit every completed branch round including dirty and negative outcomes. Local builds never post. Standalone submission needs an explicit request. Upload errors do not block the build.", by: user, why: "Accepted recommendation: preserve what reviewers caught without adding enforcement.", rejected: ["post only the last passing review"]}
  - {id: D12, question: "What can resume reuse?", answer: "Require matching reviewed code, base, scope, guidance, effective configuration and methodology. Start fresh when unsure.", by: user, why: "Accepted recommendation: server freshness alone does not establish the same review.", rejected: ["reuse by HEAD alone"]}
  - {id: D13, question: "How are ambiguous inputs resolved?", answer: "An existing path beats a ref. Empty or invalid scopes produce no completed record. Keep scope and omissions visible in Markdown.", by: agent, why: "This preserves familiar path behavior without silently broadening the review.", rejected: ["always prefer a ref"]}
  - {id: D14, question: "What if reporting is held?", answer: "Keep pending evidence bound to the original project and CR. Respect upload holds and resume unchanged only when allowed. Do not automatically replay a permanent refusal.", by: agent, why: "A question can hold publication across several repairs and a branch can later point elsewhere.", rejected: ["discard held rounds", "resolve by current branch on retry"]}
  - {id: D15, question: "What if evidence cannot be represented?", answer: "Withhold an invalid, oversize or unsafe record, disclose the gap and retain safe actionable findings for repair.", by: agent, why: "Neither truncating risks nor losing the repair signal is safe.", rejected: ["truncate the report silently"]}
  - {id: D16, question: "Which local overrides count?", answer: "Accept only trusted developer-local settings outside the reviewed change. Ignore tracked or branch-supplied local overrides.", by: agent, why: "A branch could otherwise bypass the base rules through a new local file.", rejected: ["trust every local filename"]}
  - {id: D17, question: "What if the implementing model is unknown?", answer: "Disclose uncertainty and prefer diversity relative to the coordinator. Strict independent mode cannot pass without evidence of the required distinction.", by: agent, why: "A different thread alone does not establish a different model.", rejected: ["guess the implementer"]}
  - {id: D18, question: "Which routes does a timeout exclude?", answer: "Skip that model on that execution provider for this review. Exclude a whole provider only when it is unavailable across models.", by: agent, why: "Another route can still supply the preferred independent model.", rejected: ["exclude the vendor"]}
left_to_builder:
  - "Choose specialist briefs, snapshot proof, adapter implementation and storage layout under .goodflows/. Preserve applicable attribution and license notices when adapting GoodStack material."
  - "Choose error wording. Name the input or state at fault and what to do next."
  - "Choose how to test each requirement. Breaking any Must scenario must fail an automated test. Provide isolated controls for the verification agent to follow the installed coordinator and check observable effects without launching paid reviewers. Routine CI needs no model provider."
---

## Why

A project that installs GoodFlows alone currently misses the production-risk pass when the builder cannot find gs-review. Even when it runs, the review precedes the commit that goes to the change request.

## Context

This change depends on add-code-review-cli for the layered preferences, offline document contract, upload recovery and reads defined in its approved v3. The verification and change-type changes can land independently. Review does not require an application scenario set.

## Approaches

Copying the global skill unchanged would import provider and installation assumptions. Running reviews inside the CLI would require provider integration in the binary. The bundled skill uses the harness for judgment and the CLI for evidence.
