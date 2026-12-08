## ADDED Requirements

### Requirement: The agents guide documents archived changes
Refs: D14, G2
The change section of `goodflows agents` SHALL describe the two shapes of an archived change, a `goodflows-change-summary/1` file from `change archive` and a full directory from `change archive --local`, the summary's fields, and that `goodflows change show <id> --version <N>` reads a summarized change from the server.
