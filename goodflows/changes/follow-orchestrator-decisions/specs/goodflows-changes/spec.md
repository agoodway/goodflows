## MODIFIED Requirements

### Requirement: gf-change-land shows a held build's questions
Refs: D1, D6, D30, G1
When gf-change-land runs gf-change-build and the build returns held, gf-change-land SHALL show the person the held questions and SHALL NOT run gf-change-build again until they are answered, by the person or by answers recorded on the server, or the person says to ship anyway, except that a wake or another agent's message SHALL make it run gf-change-build to read the recorded answers.
