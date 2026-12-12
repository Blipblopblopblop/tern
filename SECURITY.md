# Security Policy

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-GOV-005 | 1.0 | Approved | @Blipblopblopblop | 2026-12-13 |

Tern handles input from strangers in radio range. We take reports seriously.

**Report privately** through GitHub → Security → *Report a vulnerability*.
Do not open public issues for vulnerabilities.

- First response target: 7 days. Fix or mitigation target for high-severity issues: 30 days.
- Supported versions: the latest release only (pre-1.0).
- In scope: memory safety, remote code execution, unsolicited file
  delivery, privilege escalation, tracking and identifier leaks, and the
  regulatory guard (channels and transmit power).

The threat model is [TN-SEC-001](docs/THREAT_MODEL.md).
