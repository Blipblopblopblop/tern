# Legal and Interoperability Policy

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-LEG-001 | 0.1 | Draft | @Blipblopblopblop | 2026-12-13 |

This is project policy, not legal advice.

## Purpose
Tern exists to make Linux devices interoperate with Apple AirDrop. Laws in
several jurisdictions recognise reverse engineering for interoperability,
for example Article 6 of EU Directive 2009/24/EC and 17 U.S.C.
§ 1201(f). The EU Digital Markets Act also requires Apple to support
interoperability with connected devices.

## Rules for contributors
1. **Sources.** Protocol knowledge comes from public research (TN-RES-002)
   or from over-the-air captures of devices you own (TN-ADR-0003).
2. **No Apple material.** Do not submit Apple code, binaries, firmware,
   keys or certificates, or anything derived from leaks.
3. **No credential forgery.** Tern will not impersonate an Apple ID, forge
   validation records, or enable Contacts Only by deception.
4. **Radio law.** Tern transmits only on channels the kernel regulatory
   database permits. Contributions that bypass regulatory limits will not be
   accepted.
5. **Privacy of captures.** Captures contain MAC addresses, device names and
   hashed contact identifiers. Share them only in private issues or
   attachments, never in the repository.
6. **Trademarks.** Use "AirDrop", "AWDL" and "Apple" only nominatively.
   Never put them in names, logos or package names.
