# Documentation Index

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-IDX-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-13 |

The register of all controlled documents. Every document carries a header with
its ID, revision and status. Changes are recorded in
[REVISION_HISTORY.md](REVISION_HISTORY.md).

**ID scheme:** `TN-<TYPE>-<NNN>`. GOV = governance, PLN = planning,
ARC = architecture, INV = inventory, RES = research, LEG = legal,
SEC = security, HW = hardware, ADR = decision record, REF = reference.

**Statuses:** Draft → In review → Approved → Superseded.

## Governance (repository root)

| ID | Document | Status |
|---|---|---|
| TN-GOV-001 | [README](../README.md) | Draft |
| TN-GOV-002 | [Contributing](../CONTRIBUTING.md) | Approved |
| TN-GOV-003 | [Code of Conduct](../CODE_OF_CONDUCT.md) | Approved |
| TN-GOV-004 | [Governance](../GOVERNANCE.md) | Approved |
| TN-GOV-005 | [Security policy](../SECURITY.md) | Approved |
| TN-GOV-006 | [Support](../SUPPORT.md) | Approved |
| TN-GOV-007 | [Changelog](../CHANGELOG.md) | Living |
| TN-GOV-008 | [Licence (GPL-3.0-only)](../LICENSE) | Approved |

## Planning, architecture, research

| ID | Document | Status |
|---|---|---|
| TN-PLN-001 | [Project plan](PLAN.md) | Draft |
| TN-ARC-001 | [Architecture](ARCHITECTURE.md) | Draft |
| TN-INV-001 | [Inventory](INVENTORY.md) | Living |
| TN-RES-001 | [Research programme](research/RESEARCH.md) | Draft |
| TN-RES-002 | [Public sources register](research/SOURCES.md) | Draft |
| TN-LEG-001 | [Legal and interoperability policy](LEGAL.md) | Draft |
| TN-SEC-001 | [Threat model](THREAT_MODEL.md) | Draft |
| TN-HW-001 | [Hardware compatibility](HARDWARE.md) | Living |
| TN-REF-001 | [Revision history](REVISION_HISTORY.md) | Living |
| TN-REF-002 | [Glossary](GLOSSARY.md) | Approved |
| TN-IDX-001 | Documentation index (this document) | Approved |

## Architecture decision records

| ID | Decision | Status |
|---|---|---|
| TN-ADR-0001 | [Rust, GPL-3.0-only](adr/0001-rust-and-gpl.md) | Accepted |
| TN-ADR-0002 | [Pluggable link strategies; no non-AirDrop fallback](adr/0002-pluggable-link-strategies.md) | Accepted |
| TN-ADR-0003 | [Clean-room reverse engineering for interoperability only](adr/0003-clean-room-interoperability.md) | Accepted |
| TN-ADR-0004 | [Receive first](adr/0004-receive-first.md) | Accepted |
