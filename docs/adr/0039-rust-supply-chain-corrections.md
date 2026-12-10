# 0039. Rust supply chain: corrections after review

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Amends: ADR 0016 ("The tool is cargo-deny alone")
- Complements: ADR 0013, ADR 0021

## Context

A review of the supply-chain tooling found defects. The maintainer chose a dedicated correction specification, starting with the refusal to run as root. Five points of that specification needed his decision; he accepted all five recommendations ("Oui, tout").

## Decision

- **Unreachable index at fetch**: the previous valid cache is kept. The fetch fails; it does not destroy what was valid.
- **`[patch]` and `[replace]`**: the fetch step refuses them before `cargo vendor`, in addition to the refusal in the audit (ADR 0021).
- **Copy of the sources given to a container**: tracked files, plus untracked files that are not ignored.
- **Host with no default route**: no build.
- **Tools of the audit**: cargo-deny, and the two Python scripts that do what cargo-deny cannot (the scan for `[patch]`/`[replace]` and the check for yanked crates, ADR 0021). ADR 0016's "cargo-deny alone" is amended accordingly.

## Consequences

- The scripts run as root are refused first, as the maintainer asked when he chose the correction specification.
- If cargo-deny turns out to accept a package with no `license` field and a licence file, the build of the correction stops and the point comes back to the maintainer.
