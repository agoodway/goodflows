---
format: goodflows-verification/1
change: resolve-merge-conflicts-in-merge-commit
base: 2efaf65ca41bd7dcc7a4534d22a24d6bb36e7016
deltas:
  "change-merge": 1a54a5c8b432e7e54c9338794fdd8d8ba7a9c441fc447c4e42d067d0089bd164
files:
  "skills/gf-change-merge/SKILL.md": b6efcd316a74d498704f9dc6578db098392d77a0108a1271b6c2275c97bea412
open: []
---

Verified by reading the skill as an agent that follows it literally, in four checks: spec to code, code to spec with decisions and bars, a gs-review production-risk pass checked against goodflows_web's merge-result rules, and two scoped re-checks of the repair. The repair fixed the person handoff so that one run holds every scenario of a set, made the skill upload the person's run itself on the kept commit, kept `kept.json` cumulative, made local mode stop on a person-only scenario, and made the stop remedies name who acts. The full check gate passed: fmt, clippy, test and doc. The Must scenarios are driven at the pushed head against an isolated goodflows_web through verify-goodflows-cli.
