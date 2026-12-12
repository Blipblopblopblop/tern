# Contributing

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-GOV-002 | 1.0 | Approved | @Blipblopblopblop | 2026-12-13 |

Thanks for helping. Please read [LEGAL.md](docs/LEGAL.md) (TN-LEG-001) first:
the sourcing rules are mandatory.

## Workflow
- Branch from `main`; open a pull request. `main` is protected and needs
  green CI and a review.
- Commits: imperative subject (72 characters or fewer) and a body explaining why.
- Update the documents you affect together with the code: bump the document
  header revision, add a row to `docs/REVISION_HISTORY.md`, keep
  `docs/INVENTORY.md` and `CHANGELOG.md` current.
- Significant design choices get an ADR in `docs/adr/`.

## Protocol facts need a source
Any constant or field layout about Apple protocols must cite a TN-RES-002
reference or an experiment/capture ID in a comment or the PR description.

## Checks
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
shellcheck -x experiments/*.sh
```

## Hardware reports
Run `tern-probe --json` and file a *Hardware report* issue. Results from
experiments are especially valuable. Do not attach raw captures publicly.
