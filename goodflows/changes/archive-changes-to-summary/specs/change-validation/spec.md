## ADDED Requirements

### Requirement: change validate --local counts dependencies archived as summaries
Refs: D24
The offline `depends_on` check of `change validate --local` SHALL count a change as archived when `goodflows/changes/archive/` holds an entry for it named `YYYY-MM-DD-<change id>`, as a directory or with `.md`.
