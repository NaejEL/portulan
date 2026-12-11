# 0040. Answers after the independent review of the specifications

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Amends: ADR 0013 (time series, temporarily), ADR 0011 (plain HTTP made concrete)
- Complements: ADR 0016, ADR 0025, ADR 0029, ADR 0035, ADR 0037, ADR 0038

## Context

An independent review of every specification left questions that only the maintainer can settle. They were put to him on 10 December 2026, each with options and a recommendation. His answers are recorded here as he gave them.

## Decision

- **HTTP/TLS client of the http executor**: `rustls` with `ring`, and a small HTTP/1.1 client written in the crate. No ureq, no reqwest. ("rustls+ring, client maison")
- **The http executor's policy** is written by the core itself. No command is pasted on the core host for an appliance enrolment or an opt-in. ("Le cœur l'écrit")
- **PostgreSQL in the offline build**: the distribution's PostgreSQL server packages are installed in the build image. **Time series**: a plain PostgreSQL table for now, accepted explicitly as a temporary departure from ADR 0013 until the extension is chosen (U10). ("Paquet distrib + table simple")
- **Front end**: the product keeps the libraries of the accepted prototype, at their exact versions. The npm side gets the same safeguards as ADR 0016: Node image pinned by digest, `npm ci --ignore-scripts`, offline build. ("Oui aux deux")
- **Latest version when the package manager knows of no update**: the latest version equals the installed version, and the age of the package index is shown. ("= installée, âge de l'index")
- **Plain `http://` targets**: allowed when the policy says so, and reported as in clear. ("Permis si la politique le dit")
- **"GC never ran"** is an explicit value emitted by the module, not an absent field. ("Booléen explicite")
- **OPNsense "Status: Services"** is carried by a second module. ("Second module")
- **Hand-written policy fragments** in modules are dropped; the policy generated from the manifest is what gets tested. ("Les supprimer")
- **Address of the target**: the core adds it to what a module reports. ("Le cœur l'ajoute")
- **Nothing is dropped from the collectors.** Asked whether he accepted the agents' cuts (no CPU utilisation and no SMART on the generic host, dpkg only, opkg only on OpenWrt, no `memory.used` on OPNsense and PBS), he answered: "non j'abandonne rien".
- **Reading streams** (added on 11 December 2026, when the rewritten collector specification asked how the OPNsense processor utilisation, which exists only as a never-ending stream, is to be read): the http executor reads streaming endpoints in the first version. The reading is not postponed and no extra privilege is given to the OPNsense key. ("Ben un collecteur qui lit des flux, ça semble évident. Me dit pas que tu n'as pas avancé à cause de ça") This settles, for the http executor, the `streams` capability that ADR 0025 lists among the independent executor capabilities. A stream is read as a bounded sample and marked as such, so ADR 0036 still holds: it is never presented as a complete answer.
- **Defaults applied without him**: the login and drift-evaluation specifications are not built until he has read their open questions. ("Je relis avant")

## Consequences

- The two collector specifications must be rewritten to cover what was not dropped (CPU, SMART, other package managers, apk on OpenWrt, memory readings) and stay blocked until then.
- The build image gains PostgreSQL server packages from the distribution, outside crates.io; `docs/supply-chain.md` must record them.
- ADR 0013's time-series extension remains required; the plain table is a stage, not a replacement.
- O4, O5 and O16 are settled.
- The http executor specification gains a bounded read of a streaming response, with a manifest key and a policy field for it; the OPNsense collector reads its processor utilisation that way.
