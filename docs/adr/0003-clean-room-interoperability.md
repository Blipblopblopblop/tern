# ADR-0003: Clean-room reverse engineering for interoperability only

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| TN-ADR-0003 | Accepted | 2026-12-13 | @Blipblopblopblop |

## Context
AirDrop and AWDL are undocumented. To interoperate we must observe and
describe Apple's protocol behaviour.

## Decision
- Learn protocol behaviour only from public research (TN-RES-002) and
  **over-the-air observation of devices we own** (captures of our own
  iPhone and Mac).
- Do not decompile, disassemble or include Apple software or firmware in
  the repository. Do not use leaked material.
- Record every protocol fact with its source (a TN-RES-002 reference or a
  capture/experiment ID).
- Use Apple trademarks only to describe compatibility ("works with Apple
  AirDrop"), never in the project name or logo.

## Alternatives considered
Binary analysis of iOS or macOS components: possibly lawful for
interoperability in some jurisdictions, but legally riskier, and published
research already covers most of what we need. We will revisit this only with
legal advice.

## Consequences
Some details will take longer to pin down. Contributions must state their
source (CONTRIBUTING.md).
