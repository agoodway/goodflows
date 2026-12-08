## ADDED Requirements

### Requirement: change validate accepts only goodflows-change/2
Refs: D8, D31
`goodflows change validate` SHALL report an error, exiting 1, for a `change.md` whose `format` is not `goodflows-change/2` or whose front matter has a `status` key, and SHALL otherwise check `goodflows-change/2` front matter as it checked `goodflows-change/1`, which differs only by having no `status`. The error SHALL say to drop `status` and set `format: goodflows-change/2`. Every `change.md` under `goodflows/changes/` outside `archive/` SHALL be `goodflows-change/2`.
