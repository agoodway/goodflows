## ADDED Requirements

### Requirement: gf-change-write tells planners how to add and cite artifacts
Refs: D6, D5, D21, D24, D39, G1
The `gf-change-write` skill that `goodflows skills install` writes SHALL tell the planner to put mockups and bug screenshots under the change's `artifacts/`, to cite each one a scenario relies on in that scenario's steps as `artifacts/<path>#sha256=<64 lowercase hex>` inside backticks, saying in the step whether the build must match it or reproduce it, to crop screenshots and keep clips short, and that replacing a cited artifact needs the intent set approved again.

### Requirement: gf-change-build gives the builder every artifact
Refs: D20, D21, D23, D42, D48, G2
The build step of the `gf-change-build` skill SHALL give the builder every file under the change's `artifacts/`, each with the scenarios that cite it, and tell it to look at each before changing code. For a scenario that cites a bug screenshot, the bug SHALL be reproduced and captured once, on the unchanged code before any slice changes code, using the project's verify skill when preflight found one, and when it cannot, SHALL set that scenario aside as a question in `held.md` instead of building a fix. When the builder cannot view an artifact a scenario cites to match or reproduce, that scenario SHALL be held in `held.md` as `not_verified` instead of built.

### Requirement: gf-change-build verify compares results with cited artifacts
Refs: D22, D48, G2
The QA scenarios check in the verify step of the `gf-change-build` skill SHALL look at its capture beside each artifact the scenario cites as something to match, and SHALL fail the scenario when they differ in layout, text, controls or state the artifact shows. Differences an image cannot settle, such as exact pixels or font rendering, SHALL NOT fail it. When the check cannot view a cited artifact, the scenario SHALL be held as `not_verified`, never passed.

### Requirement: gf-change-build ship never uploads a pass the artifact check did not give
Refs: D49, D59, D61, D62, A1
The ship step of the `gf-change-build` skill SHALL NOT upload a verify run that marks passed a scenario the local QA check failed, or could not check because it could not view the cited artifact or its capture, against a cited artifact; it SHALL stop with that scenario's question held in `held.md`.

### Requirement: gf-change-land shows cited artifacts before the intent set is approved
Refs: D60, D5, A1
The scenario-set approval item of the `gf-change-land` skill SHALL show each artifact the intent set cites, read from the change directory at the packet head, with whether its SHA-256 matches its citation, images inline, and the scenarios that cite it. It SHALL give no recommendation for the set when a cited artifact does not match its citation, was replaced since gf-change-write, or cannot be viewed.
