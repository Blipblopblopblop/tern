# Threat Model

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-SEC-001 | 0.2 | Draft | @Blipblopblopblop | 2026-12-13 |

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
| Path traversal or archive bombs in the CPIO payload | **Implemented (`tern-airdrop::archive`):** relative paths only, no `..`; regular files and directories only (symlinks, devices, hard links refused); `O_NOFOLLOW\|O_EXCL`, no overwrites; files 0600, directories 0700; entry, file-size and total-size caps checked before writing; tested against each attack |
| Privilege escalation through the daemon | Capabilities limited to the link component; parsers and HTTPS unprivileged |
| Passive recording of AirDrop TLS for later decryption ("harvest now, decrypt later") | TLS 1.3 with a fresh key per run. **Open item:** the *ring* provider has no post-quantum key exchange (deprecated in rustls 0.23.48). Move to aws-lc-rs once its native build is accepted in packaging, and check whether iOS offers a hybrid PQ group (capture of E5) |
| Contact-hash leakage in BLE adverts | Tern never computes or sends hashes of the user's contacts |
