## ADDED Requirements

### Requirement: The agents guide describes scenarios added after approval
Refs: G1, D1, D5, D10
The change section of `goodflows agents` SHALL say that, on a server at API 1.7.0 or later under `scenarios.approver` `any`, an intent set that only adds scenarios covering the change's added or modified requirements keeps the change approval, and lists them in `change_approval.added`; that under `other_member` or `admin` the set then needs a person's approval; that the archive push accepts such a set under every policy; and that an older server refuses it, so the build restores the approved file. It SHALL no longer say that every edit to `qa-scenarios.md` during a build goes back to the person.
