---
format: qa-scenarios/2
source: intent
change: "add-covering-scenarios-during-build"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Upload names the scenarios added after approval"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
  - id: 2
    name: "Upload of an edited approved scenario names no additions"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
  - id: 3
    name: "Archive sends a set that only adds scenarios"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change archive pushes the archived version before it changes the checkout"
        implied: true
  - id: 4
    name: "gf-change-build adds a covering scenario and stays approved"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build adds covering scenarios without re-approval"
        implied: true
  - id: 5
    name: "A refused archive restores the approved set and holds"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "An archive that refuses added scenarios restores the approved set and holds"
        implied: true
  - id: 6
    name: "A merge named at approval survives a recorded change approval with additions"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "A change approval with added scenarios keeps a merge named at approval"
        implied: true
  - id: 7
    name: "gf-change-land and gf-change-request list added scenarios"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-land compares the intent set with the approved version"
        implied: true
      - capability: "change-skills"
        requirement: "gf-change-request reads the intent set from the server"
        implied: true
  - id: 8
    name: "The agents guide describes scenarios added after approval"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "The agents guide describes scenarios added after approval"
        implied: true
  - id: 9
    name: "Additions under other_member wait on a person"
    priority: should
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
---

# QA: add-covering-scenarios-during-build

Run these with this checkout's goodflows against the isolated GoodFlows server the verify-goodflows-cli skill launches from a goodflows_web checkout at API 1.7.0 or later, with its disposable key and `scenarios.approver` `any` unless a scenario says otherwise. Skill scenarios read the skills `goodflows skills install` writes into an empty directory.

## Scenarios

### 1. Upload names the scenarios added after approval (Must)

1. Create a change whose `qa-scenarios.md` has scenarios 1 and 2, approve it by moving it to `ready_for_agent`, and open a change request for it with `goodflows cr open --change <id>`.
   - Expect: the change request links the change.
2. Append scenario 3, covering an ADDED requirement of the change's delta, to a copy of the approved `qa-scenarios.md`, and run `goodflows cr scenarios upload <copy>` and again with `--json`.
   - Expect: both exit 0, and the `--json` event's `change_approval` has `recorded` true and `added` `["3"]`.
   - Expect: the text output has a second line that names scenario 3 as added after approval.

### 2. Upload of an edited approved scenario names no additions (Must)

1. On the change request from scenario 1, upload a copy of the approved `qa-scenarios.md` that rewords a step of scenario 2 and appends scenario 4.
   - Expect: exit 0, `change_approval` has `recorded` false and `reason` `content_differs`.
   - Expect: the text output names the reason with a next step that fits both an added and an edited set, and names no scenario as added.

### 3. Archive sends a set that only adds scenarios (Must)

1. Create a change approved with scenarios 1 and 2, open a change request for it with `goodflows cr open --change <id>`, append a covering scenario 3 to `goodflows/changes/<id>/qa-scenarios.md`, record it with `goodflows change verified <id>`, and run `goodflows change archive <id>`.
   - Expect: exit 0, the summary file exists, and `goodflows change show <id> --version <archived version> --file qa-scenarios.md` holds scenario 3.
2. With a second change approved with scenarios 1 and 2 and opened the same way, reword approved scenario 2 in its `qa-scenarios.md`, record it with `goodflows change verified <id2>`, and run `goodflows change archive <id2>`.
   - Expect: exit 1 naming the server's reason on `qa-scenarios.md`, and `goodflows/changes/<id2>/` is unchanged.

### 4. gf-change-build adds a covering scenario and stays approved (Must)

1. Read the gf-change-build skill.
   - Expect: before archiving, the build may append a scenario that cites no artifact and whose `covers` names only ADDED or MODIFIED requirements of the approved version's deltas, at any priority, with a new id, and records it in its build report with the requirement it covers; no re-approval follows.
   - Expect: when the build would also edit an approved scenario, it adds none and holds the edit and the additions as questions.
   - Expect: ship uploads the set whenever it differs from the change request's current intent set, and gf-change-write says the build may add covering scenarios after the approving move.
   - Expect: editing, removing or reordering an approved scenario, changing the intro or front matter, and any addition after archiving still go to the person.
   - Expect: when the upload's change approval is not recorded, the change stays approved and the final report says the intent set waits on the person in gf-change-land.

### 5. A refused archive restores the approved set and holds (Must)

1. Read the gf-change-build skill.
   - Expect: when the archive is refused on `qa-scenarios.md` after scenarios were added, the build writes back the approved version's file byte for byte, holds each added scenario in `held.md` with its recommended text, and holds the push until the person answers.
   - Expect: an accepted addition sends the change back for re-approval; when every addition is declined, the build archives the approved file and the change stays approved.
   - Expect: the build does not read the server's version before adding a scenario.

### 6. A merge named at approval survives a recorded change approval with additions (Must)

1. Read gf-change-land's rule on a merge named at approval.
   - Expect: the merge yes holds when the server's change approval on the intent set (channel change) lists added scenarios.
   - Expect: when scenarios were added and the server recorded no change approval on the set, the merge yes lapses and the person is asked again at mergeable.

### 7. gf-change-land and gf-change-request list added scenarios (Must)

1. Read gf-change-land's scenario-set approval step and gf-change-request's intent set step.
   - Expect: each lists every scenario the set has and the approved version's `qa-scenarios.md` lacks, with its id, name and the requirement it covers, whether or not the change approval approved the set.
   - Expect: both compare with the change's `approved_version`, never the archived version, so the list still shows after archive.
   - Expect: once the change is archived, gf-change-land recommends approving an unapproved set that differs only by such additions and names who may approve under the policy; before archiving, or for any other difference, it recommends nothing.
   - Expect: gf-change-request lists none in local mode.

### 8. The agents guide describes scenarios added after approval (Must)

1. Run `goodflows agents` and read its change section.
   - Expect: it says an intent set that only adds covering scenarios keeps the change approval under `any` on API 1.7.0 or later and lists them in `change_approval.added`, needs a person's approval under `other_member` or `admin`, is accepted by the archive push under every policy, and is refused by an older server.
   - Expect: it no longer says every edit to `qa-scenarios.md` during a build goes back to the person.

### 9. Additions under other_member wait on a person (Should)

This needs an owner or admin key to set the policy; drive it with the verify run's disposable key only when that key may write the policy.

1. Set `scenarios.approver` to `other_member` with `goodflows policy set`, and repeat scenario 1's upload with an added scenario.
   - Expect: exit 0, `change_approval` has `recorded` false and `reason` `content_differs`, and the text names no scenario as added.
