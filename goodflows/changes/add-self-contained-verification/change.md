---
format: goodflows-change/2
id: add-self-contained-verification
size: project
door: one_way
capabilities: [change-skills, feature-index]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-216af234-2014-4a79-979b-f060acf22884", "https://ampcode.com/threads/T-5a7bfd8c-52da-4908-a7d2-a45ffae12af8"]
goals:
  - {id: G1, text: "A downstream project can create, run and maintain verification with the installed GoodFlows distribution alone."}
  - {id: G2, text: "Keep everyday verification proportional to the change while preserving trustworthy evidence."}
non_goals:
  - {id: N1, text: "Code review, broader onboarding and a separate downstream evaluation."}
  - {id: N2, text: "Changing server APIs, evidence formats, approval rules or review policy."}
anti_goals:
  - {id: A1, text: "Requiring GoodStack or a GoodFlows source checkout in a consuming project."}
  - {id: A2, text: "Passing an unproven journey or changing its expected result to hide a regression."}
decisions:
  - {id: D1, question: "How does a project start?", answer: "Offer creation during setup with consent. Keep compatible skills and offer migration for gaps without losing custom work.", by: user, why: "Accepted recommendation: existing projects already have working controls.", rejected: ["mandatory regeneration"]}
  - {id: D2, question: "Which applications qualify?", answer: "Any programmatically exercisable app, including multiple apps per checkout. Generate local helpers when useful and ask before adding app dependencies or external services.", by: user, why: "Accepted recommendation: use the tooling each project already has.", rejected: ["fixed framework list"]}
  - {id: D3, question: "How much should discovery prove?", answer: "Inventory and exercise every discoverable feature on creation and explicit full audits. Run to completion with progress. Still generate skills when prerequisites are missing and disclose gaps.", by: user, why: "Accepted recommendation: reading source alone cannot prove a journey.", rejected: ["sample only", "pause for a cost estimate"]}
  - {id: D4, question: "Which targets and captures are safe?", answer: "Use isolated targets and disposable data and credentials. Sanitize before saving or sending evidence. Ask before external charges or paid provisioning.", by: user, why: "Accepted recommendation: avoid real effects and disclosure.", rejected: ["redact after upload"]}
  - {id: D5, question: "What does a run prove?", answer: "Require observable proof for every pass. Combine all participating applications into one run per set. Allow standalone local verification.", by: user, why: "Accepted recommendation: partial runs cannot represent a cross-app journey.", rejected: ["agent assertions", "one upload per app"]}
  - {id: D6, question: "Who drives the run?", answer: "Respect project model preferences, otherwise use the current model. Parallelize only independent isolated journeys under one result owner.", by: user, why: "Accepted recommendation: keep verification portable and results consistent.", rejected: ["required provider"]}
  - {id: D7, question: "When can a run resume?", answer: "Reuse successful journeys only for unchanged tested code, scenario set and relevant environment.", by: user, why: "Accepted recommendation: avoid repeating work without crediting stale results.", rejected: ["resume by branch alone"]}
  - {id: D8, question: "How does the CLI narrow the search?", answer: "Add local goodflows features affected --base <ref> with --json and repeatable --dir. Include changes since the merge base through untracked files and both rename paths. Exit 0 for results, 1 for analysis failure and 2 for misuse.", by: user, why: "Accepted recommendation: catch drift before committing without sending whole maps to the agent.", rejected: ["server-only matching", "committed files only"]}
  - {id: D9, question: "When does a build need maintenance?", answer: "Check for drift in the existing verification pass. Investigate unmatched paths, fall back to manual analysis on errors and invoke targeted maintenance only for concrete gaps.", by: user, why: "Accepted recommendation: a path match alone cannot establish changed behavior.", rejected: ["audit every build"]}
  - {id: D10, question: "What may maintenance change?", answer: "Repair project verification files for intended changes. Report regressions, leave shipping to the caller and block on unresolved proof of required behavior only, subject to existing policy.", by: user, why: "Accepted recommendation: keep verification edits with the change without creating a separate release workflow.", rejected: ["independent pull request", "new blanket gate"]}
  - {id: D11, question: "How should matching handle shared code?", answer: "Report all matching features and unmatched paths before policy exclusions, using a features_affected event with affected and unmapped lists.", by: agent, why: "Shared code may affect several apps. A local discovery check has no authoritative server policy.", rejected: ["first match wins"]}
  - {id: D12, question: "What if the driver cannot establish continuity?", answer: "Start fresh when unsure, including after an unproven change to dirty inputs.", by: agent, why: "The same commit can represent different working trees.", rejected: ["trust the commit alone"]}
  - {id: D13, question: "What if the set itself contains sensitive data?", answer: "Refuse before copying and request a safe replacement under existing approval rules.", by: agent, why: "Redacting an approved set would change its identity.", rejected: ["edit the copy"]}
  - {id: D14, question: "What survives interruption or a delayed upload?", answer: "Verify or recreate prerequisites for pending steps. Check the clean head, set, proof and environment before reusing a completed run for submission.", by: agent, why: "A preserved report cannot restore disposable state or prove what a dirty checkout tested.", rejected: ["reuse any folder for HEAD"]}
  - {id: D15, question: "Which existing controls can run unchanged?", answer: "Reuse only controls that preserve isolation, safe capture and one combined result. Report any missing safe execution path.", by: agent, why: "A legacy helper may persist raw data before a shared runner can filter it.", rejected: ["trust all installed helpers"]}
  - {id: D16, question: "What if the caller cannot establish the complete map list?", answer: "Withhold replacement sync and identify the unresolved directories.", by: agent, why: "Partial replacement drops other applications from the index.", rejected: ["sync only the selected app"]}
left_to_builder:
  - "Choose project controls, helpers and documentation layout to suit the application. Preserve applicable license notices when adapting GoodStack material."
  - "Choose error wording. Name the input or state at fault and what to do next."
  - "Choose how to test each requirement. Breaking any Must scenario's behavior must fail an automated test. For agent decisions, check observable outcomes of driven skill sessions, not wording alone. This does not require a model provider in routine CI."
---

## Why

An installation in a fresh repository lacks the verification creator. Build preflight also expects a GoodStack maintainer when a feature map exists. Our own workspace supplies both, hiding the gap.

## Context

The CLI validates and syncs maps but cannot select features for a local diff. A sync replaces the project index, and a graded run accounts for the entire scenario set. The concurrent changes to planning, build and merge can land independently because none defines this selection or the project controls.

## Approaches

Copying standalone skills would duplicate evidence rules in every project. A full execution framework would require common controls across unrelated platforms. We chose a hybrid: adapt GoodStack's discovery and maintenance practices, keep app controls in the project and update the shared runner through GoodFlows.
