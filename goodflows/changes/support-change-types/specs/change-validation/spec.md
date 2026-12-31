## ADDED Requirements

### Requirement: change validate --local applies the type's rules
Refs: D1, D2, D3, G2
`goodflows change validate --local`, and the offline checks of `change archive --local`, SHALL apply the rules of the change's `type`, one of `feature`, `fix` and `chore`, and SHALL reach the same result on those rules as the server does for the same files. A missing `type` SHALL mean `feature`. Any other value SHALL be an error, and the change SHALL be checked as a `feature`. A `feature` SHALL follow the rules that applied before types existed. A `fix` SHALL be an error without `qa-scenarios.md` or without at least one `must` scenario in it, and MAY have no spec delta. A `chore` SHALL be an error when it has a spec delta, when it has `qa-scenarios.md`, or when its `door` is not `two_way`. In a `chore`, and in a `fix` without a spec delta, a goal or decision that no requirement cites SHALL be neither an error nor a warning. Every other rule SHALL apply to all three types.

## MODIFIED Requirements

### Requirement: change validate accepts only goodflows-change/2
Refs: D2
`goodflows change validate` SHALL report an error, exiting 1, for a `change.md` whose `format` is not `goodflows-change/2` or whose front matter has a `status` key, and SHALL otherwise check `goodflows-change/2` front matter as it checked `goodflows-change/1`, which differs only by having no `status` and by taking an optional `type`. The error SHALL say to drop `status` and set `format: goodflows-change/2`. Every `change.md` under `goodflows/changes/` outside `archive/` SHALL be `goodflows-change/2`.
