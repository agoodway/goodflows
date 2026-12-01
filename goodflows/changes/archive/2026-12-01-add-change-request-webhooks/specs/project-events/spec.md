## MODIFIED Requirements

### Requirement: goodflows events reads one page of the event feed
Refs: D10
`goodflows events` SHALL send `GET events` for the project, as the change-requests capability specifies for reads, with the query parameters `after`, `limit` and `wait` each only when it has a value, in that order, and `change_request` with `--number`. Without `--follow` it SHALL send exactly one request, print the page and exit 0.

#### Scenario: Oldest kept events
- **WHEN** a user runs `goodflows events`
- **THEN** goodflows sends `GET /api/v1/projects/<project>/events` with no query, prints the page and exits 0

#### Scenario: Limit and wait
- **WHEN** a user runs `goodflows events --limit 2 --wait 0`
- **THEN** goodflows sends `GET /api/v1/projects/<project>/events?limit=2&wait=0`

## ADDED Requirements

### Requirement: --number reads one change request's events
Refs: D1, D10, D11, G3
`goodflows events --number <N>` (`-n`, N at least 1, else exit 2 and no request) SHALL send the query parameter `change_request=<N>` on every request, including each request of `--follow`. A page holding an event whose `number` is not N SHALL fail with exit 1, saying the server does not support the change request filter, and SHALL NOT print that page.
