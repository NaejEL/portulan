# 0029. OPNsense and OpenWrt access, pinning, interface login

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0008, ADR 0011, ADR 0024
- Amended by: ADR 0034 (request methods), ADR 0035 (enrolment of appliances read over HTTP)

## Decision

- **OPNsense**: the API key holds the "Lobby: Dashboard" privilege only by default, and Portulan sends only GET requests. "Status: Services" is offered as an option, with a warning that it can also start and stop services.
- **OpenWrt**: the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router.
- **Pinning at enrolment**: the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert.
- **Interface login in the first version**: local accounts, with sessions and tokens. OIDC / SSO comes later, as a module.
