# Threat Model

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-SEC-001 | 0.1 | Draft | @Blipblopblopblop | 2026-12-13 |

## Assets
User files; the device's identity and location privacy; system integrity
(Tern holds network capabilities).

## Adversaries
Anyone within radio range (around 30 m or more with a good antenna), with
full control of the frames, mDNS records and HTTPS traffic they send.

## Known AirDrop/AWDL risks (TN-RES-002 S2)

| Threat | Mitigation |
|---|---|
| Memory corruption in frame parsing | Rust; pure parsers in `tern-awdl`; fuzzing (M2) |
| Unsolicited files ("cyber-flashing") | Every transfer needs an explicit accept, with a preview hidden until accepted |
| Long-term tracking via stable MACs or hostnames | Random AWDL MAC and hostname per session |
| Denial of service by flooding | Rate limits per peer; receive mode switches itself off on a timer |
| Path traversal or archive bombs in the CPIO payload | Extract into a private staging directory; size and entry limits; no symlinks or device nodes |
| Privilege escalation through the daemon | Capabilities limited to the link component; parsers and HTTPS unprivileged |
| Contact-hash leakage in BLE adverts | Tern never computes or sends hashes of the user's contacts |
