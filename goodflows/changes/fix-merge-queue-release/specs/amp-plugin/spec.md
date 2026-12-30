## ADDED Requirements

### Requirement: A malformed watch container cannot swallow new registrations
Refs: D3, G3
For both change request and change approval watches, the plugin SHALL accept only a JSON object with a non-null, non-array object as `threads`. For invalid JSON or an invalid container it SHALL warn which store needs re-registration without logging cache contents, start that store empty and persist subsequent registrations across reload. A missing file SHALL start empty without warning. Recovery SHALL leave the other store intact and preserve concurrent registrations through the same Amp host, including across reload. It SHALL NOT infer owners or emit wakes from invalid data.
