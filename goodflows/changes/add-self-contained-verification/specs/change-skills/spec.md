## ADDED Requirements

### Requirement: Install the shared verification skills
Refs: D1, G1
Skills install and update SHALL supply `gf-create-verification`, `gf-maintain-verification` and `gf-verify` with their resources in each supported harness without replacing project verification or GoodStack skills. Setup, planning, build and merge SHALL support verification with these skills and the project alone, including local workflows without server access.

### Requirement: Adopt existing project controls
Refs: D1, D15, G1
`gf-setup` SHALL offer to create missing verification with consent, keep compatible project skills usable without migration, and identify gaps and offer migration that preserves custom instructions and helpers. Declining SHALL leave those files intact and explain any remaining prerequisite.
The runner SHALL reuse only controls that preserve isolation, safe capture and a single combined result. If it cannot bypass an incompatible part safely, it SHALL report the affected journey as unverified.

### Requirement: Generate controls for each application
Refs: D2, G1
Creation SHALL generate a project `verify-<app>` skill for each selected application. It SHALL teach the agent how to prepare, drive, observe, reset and clean up that application using its own tooling and delegate common execution to `gf-verify`. Guidance SHALL cover web apps, APIs, CLIs, libraries, desktop, native iOS and Android without restricting frameworks. The creator MAY add project-local fixtures and helpers but SHALL ask before adding application dependencies or external services.

### Requirement: Inventory and prove the full application
Refs: D3, G1
Creation and explicitly requested full audits SHALL discover user-facing features beyond the current diff, produce or reconcile `feature-file/1` journeys with relevant source globs and unique IDs across maps, validate them together and attempt every journey. They SHALL report progress through completion without a cost confirmation, distinguish passes, failures and unverified work, and identify discovery gaps. Missing prerequisites SHALL leave generated controls available with the missing prerequisites named, never a claim of full verification.

### Requirement: Isolate application effects
Refs: D4, G1
Every drive SHALL use isolated targets, disposable data and safe disposable credentials. It SHALL refuse production or uncertain targets and real external effects, including through a mobile backend, and require permission before paid provisioning or external charges. It SHALL clean up its own resources on completion or controlled failure.

### Requirement: Retain only safe observable proof
Refs: D4, D5, G2
Verification SHALL use synthetic data where possible and exclude credentials, tokens and sensitive personal data from saved or transmitted evidence, notes and diagnostics. It SHALL sanitize before persistence, withhold unsafe captures and require nonempty observable evidence of the expected outcome for every pass. When safe proof is unavailable it SHALL report the gap without passing the scenario.

### Requirement: Grade one set across applications
Refs: D2, D5, D13, G1
`gf-verify` and its callers, including build and merge, SHALL refuse a sensitive set before their first copy, drive or submission and request a safe replacement through the applicable approval process without quoting the value.

`gf-verify` SHALL coordinate relevant project controls for intent and diff sets, keeping one run folder per set and attempt with a byte-identical `scenarios.md`, `verify-run-notes/1` notes, evidence and exactly one result per scenario. It SHALL distinguish observed failures from `not_run` with reasons for unexecuted steps, preserve artifact checks, record the tested revision and dirty state, and validate the folder with `goodflows cr validate` before handing it to the caller. Only the calling workflow may upload it.

### Requirement: Verify without a change request
Refs: D5, G1
`gf-verify` SHALL also drive a requested feature or full regression without a planned change, scenario file, server or change request, retaining results and evidence locally without inventing an approved set.

### Requirement: Respect project execution preferences and isolation
Refs: D6, G2
The runner SHALL follow project model preferences when present and otherwise use the current model without requiring a provider or setup questionnaire. It SHALL allow parallel execution only for independent journeys with isolated environments and data, serialize conflicting journeys and assign one owner to assemble and validate results.

### Requirement: Resume only proven work
Refs: D7, D12, D14, G2
The runner SHALL verify that prerequisite state for pending journeys survives or can be restored and verified, otherwise repeat the prerequisite.

After interruption the runner SHALL reuse completed successful journeys with intact evidence when it can establish unchanged tested code, scenario set or standalone scope, and relevant environment. Otherwise it SHALL start fresh. It SHALL finish outstanding work without duplicating results or mixing attempts from different inputs.

### Requirement: Detect drift within build verification
Refs: D8, D9, G2
Each applicable build SHALL run `features affected` against its base and relevant maps in the existing verification pass. Compare candidates and unmatched paths with observed behavior changes, including new journeys within mapped files. On analysis failure disclose the cause and inspect the diff manually. Routine checks SHALL reuse applicable proof, avoid reading the entire map into agent context or starting a separate maintenance agent, and escalate only concrete gaps to targeted maintenance.

### Requirement: Repair instructions without hiding regressions
Refs: D9, D10, G2
`gf-maintain-verification` SHALL update project skills, helpers and maps for intended behavior and prove affected journeys only unless a full audit was requested. It SHALL report regressions or unclear intent to the builder without weakening expectations. Unresolved gaps that prevent required proof SHALL block the build. Other gaps SHALL remain visible without adding a gate beyond existing policy.

### Requirement: Keep publication with the caller
Refs: D10, D2, D14, D16, G1
Before reusing a completed folder for submission the caller SHALL validate it and establish the same clean head, exact set, intact proof and unchanged relevant environment. Otherwise it SHALL drive a fresh run.

Maintenance SHALL return edits without committing, pushing or syncing. When publishing maps, the calling workflow SHALL validate and sync all project maps together, including directories identified by project skills outside default discovery, and rerun grading for a changed head before claiming coverage. If discovery and project instructions leave the complete list uncertain, the caller SHALL withhold sync and report what needs clarification.
