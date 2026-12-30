---
format: goodflows-change/2
id: fix-merge-queue-release
size: project
door: two_way
capabilities: [merge-coordination, change-merge, amp-plugin]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-582c90f5-1710-4e77-85d9-a7b0cdccd634"]
goals:
  - {id: G1, text: "Describe the lease failures the Blood CLI actually returns."}
  - {id: G2, text: "Stop for review only when the current lease needs it."}
  - {id: G3, text: "Keep newly registered Amp watches through reload after cache damage."}
non_goals:
  - {id: N1, text: "Changing the CLI output, server protocol, queue order or valid cache format."}
anti_goals:
  - {id: A1, text: "Pushing on a lost lease or treating a notification as permission to merge."}
decisions:
  - id: D1
    question: Which lease messages govern callers?
    answer: Keep Blood's existing distinction between dedicated errors and ordinary HTTP failures.
    by: agent
    why: Restoring the former messages would change the CLI for existing callers.
    rejected: [Restore the Rust wording]
  - id: D2
    question: What identifies a review stop?
    answer: Only the dedicated heartbeat diagnostic for the active lease, including on retry and when read back later.
    by: agent
    why: An unrelated server response can quote the same words.
    rejected: [Search the whole output for needs_review]
  - id: D3
    question: What survives an invalid watch cache?
    answer: Warn and restart only the malformed store with an empty thread map. Preserve every valid store.
    by: agent
    why: An array cannot persist named thread keys. Guessing which thread owns damaged data risks waking the wrong agent.
    rejected: [Accept arrays, Stop all watches]
left_to_builder:
  - How to parse errors and validate cache containers without changing valid data.
  - Warning wording that identifies the affected store and tells the owner to register again without exposing cached data.
  - How to test each requirement so breaking any Must scenario fails an automated test.
---

## Why

The merge queue handoff passed in two orbs, but a misleading failure can send a merge to review and a damaged cache can leave the waiting thread asleep.

## Context

GoodFlows CR #36 exposed these gaps and stale lease examples. Manual cleanup left an array where the plugin expected a thread map. Normal writes start with a map. The active webhook, orchestrator and change-type proposals do not supply behavior these fixes need.

## Approaches

One change lets the three fixes proceed in parallel and checks the installed skill and plugin together. Separate changes would require repeated integration of the generated bundle.
