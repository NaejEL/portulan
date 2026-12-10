# Portulan contract: draft specification

- **Status: PROPOSED. Nothing in this document is decided.**
- Written by an agent on 9 December 2026, for the maintainer to arbitrate.
- Only statements marked **Settled (ADR NNNN)** restate an Accepted ADR. Everything else is a proposal. Every choice an Accepted ADR does not already make is an explicit question (C1, C2, …) with options, trade-offs and a **suggested default**. A suggested default is a suggestion, not a decision (CLAUDE.md §1).
- Research used here (`docs/research/`) is itself Proposed material. Where this draft relies on it, it says so. Facts from that research that were never checked live are still Unverified.
- All examples are generic. Addresses come from the documentation ranges (RFC 5737 for IPv4, RFC 7042 for MAC addresses). No example describes a real installation (ADR 0001).
- **Updated 10 December 2026** against ADRs 0017–0021 (Accepted 9 December 2026). Questions those ADRs answer are marked **Answered by ADR NNNN** with the answer; they are kept, not deleted. Facts from the shell-executor feasibility prototype (`prototypes/shell-executor/README.md`, run 9 December 2026 in containers, not on real hardware) are cited as "prototype". The prototype is evidence, not a decision: U3 stays Unverified in `docs/open-questions.md` until the maintainer reviews it. The ranked list of decisions still needed is §11; the change log is at the end.
- **Updated 10 December 2026 (second pass)** against ADRs 0022–0031 (Accepted 10 December 2026). Questions those ADRs answer are marked **Answered by ADR NNNN** (or **Partly answered**), and suggested defaults, recommendations and statements they contradict are marked **Overtaken by ADR NNNN** in place; nothing was deleted and no section was rewritten, so the JSON examples and the §8 and §11 lists still show the earlier proposals. The main reversals: each module declares the coverage degree it brings (ADR 0028); a module is a manifest plus a JavaScript script run by an engine embedded in the core, and the names a module reports are declared by its manifest, never a list fixed in the core (ADR 0030); manifests and policies can be written in YAML or JSON (ADR 0025, ADR 0031); each collector fetches the latest version of its own product (ADR 0028). Where this draft and an Accepted ADR differ, the ADR wins.

## How to read this document

Sections 1 to 7 each follow the same pattern:

1. **Settled**: what the ADRs already fix.
2. **Proposed shape**: a concrete proposal with small JSON examples.
3. **Rationale**: why, tied to ADR lines.
4. **Questions**: C-numbered, each with 2 to 4 options, trade-offs and a suggested default.

Section 8 lists all the questions in priority order: what blocks the first collectors (ADR 0014) comes first. Section 9 lists contradictions and gaps found in the ADRs.

**Reference conventions (added after review, 9 Dec 2026).** Section numbers are written with `§` (e.g. §2.10) and question ids without it (e.g. C2.10), because both share the same `N.M` pattern. Findings in §9 are cited as **CF-n** (contract finding n); findings in `collectors-v1.md` §8 as **KF-n**. Questions in other drafts keep their prefixes: K (`collectors-v1.md`), S and W (`security-ai-and-widgets.md`). A cross-reference table of questions asked in more than one draft is at the end of this document.

## Contents

0. Scope and the parts of the contract
1. Wire conventions
2. Data model
3. Module manifest
4. Core API and MCP
5. Executor protocol
6. Versioning and evolution
7. Conformance and the test bench
8. Consolidated questions, in priority order
9. Contradictions and gaps found in the ADRs
10. Proposed vocabulary table
11. Decisions still needed, ranked (added 10 Dec 2026)

---

## 0. Scope and the parts of the contract

**Settled.**

- Portulan is "a contract, plus a core that knows no service" (ADR 0002). "The project provides the contract and its ADRs."
- The core holds identity, a credentials vault, the module registry with each module's availability state, and the reference inventory with its links (ADR 0002).
- "The written specification is authoritative" (ADR 0011). It must be "complete enough to write an executor without reading any Portulan code" (ADR 0011, Consequences).

**Proposed shape.** The contract has four parts, each with its own published schema and version (see section 6). ⚠ This sentence and the suggested default of C6.1 ((a) one version for everything in 0.x) disagree; see C6.6.

| Part | Between | Section |
|---|---|---|
| Data model | everyone | 2 |
| Module manifest | a module and the core | 3 |
| Core API (HTTP + JSON, SSE) and the MCP derived from it | the core and its clients | 4 |
| Executor protocol | the core and an executor | 5 |

The conformance rules (section 7) apply to all four.

**Rationale.** ADR 0005 separates what the API serves from what manifests declare. ADR 0011 makes the executor "an implementation of the contract" and asks for a test bench that examines it "from the outside". Splitting the contract this way lets each part be versioned and certified on its own.

**Questions.**

- **C0.1 One contract version, or one per part?** See C6.1.

---

## 1. Wire conventions

**Settled.**

- Messages are JSON (ADR 0013).
- The protocol is "structured text, no mandatory SDK" (ADR 0011).
- Nothing of the contract travels in clear (ADR 0011).

**Proposed shape.**

| Item | Proposal | Source (CLAUDE.md §3 order) |
|---|---|---|
| Encoding | UTF-8 JSON (RFC 8259). | IETF |
| Timestamps | RFC 3339 in UTC, e.g. `2026-12-09T08:30:00Z`. | IETF (RFC 3339 is a profile of ISO 8601) |
| Calendar dates | ISO 8601 calendar date `2026-12-09`, with reduced precision allowed (`2026-08`, `2026`). | ISO |
| Durations | ISO 8601 duration, e.g. `P8M`, `P14D`. | ISO |
| Core-assigned identifiers | UUID (RFC 9562). | IETF |
| Units | UCUM case-sensitive codes (`Cel`, `By`, `%`, `/min{rpm}`). | other standards body; research shows Redfish uses UCUM too (vocabulary-mapping §4.6) |
| Schemas | JSON Schema. | open-source usage (an IETF draft series, never an RFC) |
| Field names | `snake_case`. | open-source usage |

Example of a reduced-precision date (a vendor publishes only a month, as the research found for some end-of-life tables):

```json
{ "eol_date": "2026-08", "eol_date_precision": "month" }
```

**Rationale.** ADR 0010 asks for ISO first, then IETF. JSON itself is fixed by ADR 0013. Reduced-precision dates are needed because some sources give only a month (factual-open-questions, O10, Proxmox FAQ table).

**Questions.**

- **C1.1 Unknown fields: ignore or reject?**
  - (a) *Must ignore* unknown fields everywhere. Forward compatible; a newer core can talk to an older executor. A typo in a manifest goes unnoticed.
  - (b) *Must reject* unknown fields everywhere. Strict and safe; every addition becomes a breaking change.
  - (c) Reject in manifests and policies (security-relevant, human-checked documents); ignore in protocol messages and API responses.
  - *Suggested default: (c).* A manifest is shown to the user before activation (ADR 0004), so silent extra fields would weaken that display. Messages need to evolve.
  - Prototype fact (10 Dec 2026): the shell executor restricts object keys to `[A-Za-z0-9_-]+` in requests and policies and answers `protocol.malformed` to any other key, which deviates from "ignore unknown fields" for keys outside that charset (prototype, "What does not work", item 6). If (a) or (c) is chosen, the contract must say whether a key charset applies before "ignore" does; see C1.5.
- **C1.5 A strict JSON profile for messages and policies.** (Added 10 Dec 2026, from the prototype.) RFC 8259 leaves duplicate keys undefined. The prototype found that `jq` and OpenWrt's `jsonfilter` accept duplicate keys (last wins) and silently drop `\u0000`, and that `jsonfilter` also accepts trailing garbage, two objects on one line and a trailing comma; its own awk parser rejects all of these. Two parsers that read one message differently are a parser-differential hazard (the core and the executor could disagree on what was asked).
  - (a) Strict profile, required of every implementation: reject duplicate keys, trailing data after the object, `\u0000` in strings, nesting deeper than a fixed limit, and object keys outside `[A-Za-z0-9_-]`; then apply C1.1 to unknown (well-formed) keys.
  - (b) Plain RFC 8259, with only "duplicate keys are refused" added.
  - (c) Plain RFC 8259, no extra rule.
  - *Suggested default: (a)*, because the prototype shows that the strict form is implementable in about 70 lines of awk on BusyBox and mawk, and because the lenient parsers found on small targets are exactly where a differential would appear.
- **C1.2 Reduced-precision dates.**
  - (a) Allow ISO 8601 reduced precision in the value itself (`2026-08`). Compact; every consumer must parse three shapes.
  - (b) Always a full date plus a separate `precision` field. One parse path; the full date is partly invented.
  - (c) Full dates only. Simple; forces sources to invent a day.
  - *Suggested default: (a)*, since it is ISO 8601 as written and invents nothing.
- **C1.3 Schema language for the published schema.**
  - (a) JSON Schema (draft 2020-12) for data, OpenAPI 3.1 for the HTTP API (OpenAPI 3.1 embeds JSON Schema 2020-12). Wide tooling; OpenAPI is an extra layer.
  - (b) JSON Schema only, routes described in prose. Smaller; no generated clients.
  - *Suggested default: (a).* ADR 0009 asks that AIs read the endpoints easily; OpenAPI is what most of them know. Neither is ISO or IETF; both are the most common open-source choice.
- **C1.4 Field-name casing.** (a) `snake_case`; (b) `camelCase` (Redfish, OPNsense ACL shows the mix in the wild). *Suggested default: (a)*, easier to produce from shell and matches RFC 8345 YANG names after a hyphen swap. Low stakes, but needs to be fixed once.

---

## 2. Data model

### 2.1 Entities and entity types

**Settled (ADR 0006).**

- Four types: **equipment** (physical), **guest** (VM or container hosted by an equipment), **service** (an application in a guest or on an equipment), **network** (a VLAN, a tunnel).
- The vocabulary covers switching: ports, the VLAN of each port, physical links between ports.
- **Every entity has a coverage degree**: equipment, guests, services and networks, not only equipment (ADR 0019, amending ADR 0006; this line read "Each equipment has a coverage degree" before 10 Dec 2026).

**Proposed shape.** An entity on the wire:

```json
{
  "id": "6f1c2a4e-0b7d-4c1e-9a55-1d2f3e4a5b6c",
  "type": "equipment",
  "kind": "router",
  "name": { "value": "router-1", "untrusted": true },
  "identifiers": [
    { "scheme": "serial_number", "value": "SN-0001", "strength": "strong" },
    { "scheme": "mac_address", "value": "00:00:5e:00:53:01", "strength": "weak" }
  ],
  "roles": ["firewall", "dns_recursive_resolver"],
  "coverage": "module_with_roles",
  "facts": [],
  "sources": []
}
```

- `id`: assigned by the core. Never supplied by a module (a module supplies identifiers; the core merges).
- `type`: one of the four types of ADR 0006, plus `port` if C2.1 (b) or (c) is chosen.
- `kind`: an optional free refinement (`router`, `nas`, `access_point`, `vm`, `container`, `vlan`, `tunnel`). Proposed as a common vocabulary list, extensible by modules (see C2.2).
- `name`: a display name. Marked untrusted because it comes from equipment (ADR 0009, CLAUDE.md §6). See C4.7 for how untrusted text is marked (corrected after review: the earlier reference to C4.6 was wrong). ⚠ `security-ai-and-widgets.md` proposes a different wire shape (an envelope with `untrusted_text`, `origin`, `altered`, `truncated`), returns RFC 1123-valid host names unwrapped as "constrained strings", and does not return free text such as `name` by default (its S1). These disagreements are put as C2.44 and C4.7 (d), not resolved here. **Overtaken by ADR 0028**: "every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field. An AI always sees it as data." The `{"value": …, "untrusted": true}` wrapper used in this draft's examples is not that shape, and host names are not returned unwrapped.
- `facts`: attributes with origin and source (2.3).
- `sources`: which modules see this entity, and their availability (2.11).

**Rationale.** ADR 0006 fixes the four types and says modules "supply" identifiers and the merge is "automatic". The core assigning ids keeps merging in one place.

**Questions.**

- **C2.1 Where do ports live?** ADR 0006 puts ports, VLAN of a port and physical links in the vocabulary, but lists only four entity types.
  - (a) A port is a **component** inside an equipment (a nested list, no own id outside the equipment). Keeps four types; a physical link then points to `equipment_id + port_name`.
  - (b) A port is a **fifth entity type**. Uniform handling (merge, facts, links); contradicts the "four types" wording of ADR 0006 and would need the maintainer to supersede it.
  - (c) A port is a **sub-entity** with its own id but no merging of its own (it merges with its equipment). Middle ground; one more concept.
  - *Suggested default: (c)*, because physical links (RFC 8345 "link") need stable endpoints, and (b) would require a new ADR. Vocabulary: "port" (Redfish Port, ISO/IEC 30115 side) over "termination point" (RFC 8345), since ISO outranks IETF; but the ISO edition of Redfish may not contain Port (vocabulary-mapping caution 4), so this is itself to be checked. (Review note: the vocabulary part is a research task, reading the ISO edition of Redfish, not a decision the maintainer can take from this text.)
- **C2.2 Can a module add entity kinds?**
  - (a) No: `kind` is a closed list in the contract. Clean cross-module views; every new device class needs a contract release.
  - (b) Yes, freely: `kind` is a free string. Flexible; two modules will name the same thing differently.
  - (c) Common kinds in the contract, plus module-own kinds namespaced by the module (`x.<module-id>.<kind>`), which cross-module views show under their entity type only.
  - *Suggested default: (c)*, mirroring ADR 0005's common types vs own types.
  - **Partly answered by ADR 0030** (10 December 2026): the names of what a module reports "are declared by the module's manifest" and "are never a list fixed in the core"; a closed list in the core is acceptable "only where an ADR closes it (entity types, coverage degrees, UCUM units, drift-rule operators)". No ADR closes the list of kinds, so option (a) is excluded as things stand. How common names for cross-module views (ADR 0005) are agreed without a core-fixed list, and the namespacing of (c), stay open.
- **C2.3 How is a container told apart from a VM?** `guest` covers both (ADR 0006). (a) `kind: vm | container`; (b) two sub-types with different required facts. *Suggested default: (a).* Research found no standard term for container as a guest (vocabulary-mapping §3); "guest", "vm", "container" are open-source usage.

### 2.2 Identifiers, merging and the user's corrections

**Settled (ADR 0006).**

- Merging (same entity seen twice) and linking (two entities related) are different operations.
- Both are automatic from identifiers supplied by modules; the user only corrects.
- Strong identifiers (machine identifier, serial number) merge alone. Weak identifiers (MAC address, IP address, host name) merge only without ambiguity.

**Proposed shape.**

```json
{
  "identifiers": [
    { "scheme": "machine_id", "value": "0a1b2c3d4e5f60718293a4b5c6d7e8f9" },
    { "scheme": "serial_number", "value": "SN-0001" },
    { "scheme": "mac_address", "value": "00:00:5e:00:53:01", "permanent": true },
    { "scheme": "ip_address", "value": "192.0.2.10" },
    { "scheme": "hostname", "value": "node-a" }
  ]
}
```

- The **contract**, not the module, fixes the strength of each scheme. A module cannot declare its MAC "strong".
- Proposed common schemes: `machine_id` (strong), `serial_number` (strong), `uuid` (strong, e.g. SMBIOS or hypervisor VM UUID), `mac_address` (weak), `ip_address` (weak), `hostname` (weak). Field names follow RFC 8348 where one exists (`serial-num`, `uuid`; vocabulary-mapping §2.2).
- Every identifier is scoped where needed: an IP address is meaningless across NAT. Proposed: `ip_address` carries an optional `network_id`.
- **User corrections** are facts with origin `declared` of two kinds: `same_as` (force merge) and `not_same_as` (forbid merge). They win over automatic merging.

```json
{ "correction": "not_same_as", "entities": ["<uuid-1>", "<uuid-2>"], "origin": "declared", "at": "2026-12-09T08:30:00Z" }
```

**Rationale.** ADR 0006 says strength is a property of the identifier kind. Putting it in the contract stops a third-party module from forcing merges.

**Questions.**

- **C2.4 Is a serial number strong across vendors?** Serial numbers collide between manufacturers and some virtual devices report placeholders (e.g. "To be filled by O.E.M."; general knowledge, unverified).
  - (a) Strong alone, as ADR 0006 says.
  - (b) Strong only together with a manufacturer or model field; plus a contract-level deny list of known placeholder values.
  - *Suggested default: (b)*, as a refinement the maintainer must accept; it narrows ADR 0006 and so must be his call.
- **C2.5 Machine identifier scope.** `/etc/machine-id` is cloned with VM templates (general knowledge, unverified). (a) Strong as ADR 0006 says (**the ADR-compliant option**); (b) strong, but two entities sharing one with conflicting strong identifiers raise a "merge conflict" for the user instead of merging. *Suggested default: (b).* **⚠ (b) narrows ADR 0006 ("A strong identifier is enough on its own to merge") — would need a superseding ADR.** Like C2.4 (b), it must be the maintainer's call.
- **C2.6 What is "ambiguous" for weak identifiers?**
  - (a) A weak identifier merges only if exactly one existing entity carries it *and* no strong identifier conflicts.
  - (b) Weak identifiers never merge on their own; they only *propose* a merge the user confirms.
  - (c) Two concordant weak identifiers of different schemes (e.g. MAC + hostname) merge; one alone proposes.
  - *Suggested default: (c).* (b) contradicts "automatic" in ADR 0006; (a) merges a cloned MAC too easily.
  - **⚠ (c) also contradicts ADR 0006 — would need a superseding ADR.** ADR 0006 says merging is "automatic" and "Weak identifiers merge only when there is no ambiguity"; (c) turns a single **unambiguous** weak identifier into a proposal the user confirms, which is the same objection the draft raises against (b), applied to fewer cases (review D2). `collectors-v1.md` §5.1 relies on (c) (OPNsense, with only weak identifiers, would then never merge automatically). **Option (a) is the one that follows ADR 0006 as written.** The draft does not choose; the maintainer does.
- **C2.7 Word for merging.** Research found no standard term; RFC 8944 §1 uses "reconcile" (vocabulary-mapping §3). (a) Keep "merge" (open-source usage); (b) "reconcile". *Suggested default: (a)*, flagged in the glossary as open-source usage.
- **C2.8 Word for strong / weak identifier.** No standard found; RFC 9110 strong/weak validators are a false friend. (a) Keep "strong / weak identifier", flagged as a Portulan term; (b) "unique / non-unique identifier". *Suggested default: (a).*

### 2.3 Facts, origin and drift

**Settled.**

- The core holds the reference, including what the user declares (ADR 0002).
- The inventory holds declared and observed facts and compares them (ADR 0002, Consequences).
- Entities can be deduced from what machines see (ADR 0006).

**Proposed shape.** Every attribute value is a **fact** with an origin:

```json
{
  "attribute": "nfs_export.allowed_clients",
  "value": ["192.0.2.20", "192.0.2.21"],
  "origin": "observed",
  "source": { "module": "m:3f9a…", "target": "<uuid>", "collection": "nfs_exports" },
  "observed_at": "2026-12-09T08:30:00Z"
}
```

`origin` is one of:

| Value | Meaning | Candidate source |
|---|---|---|
| `declared` | entered by the user, or imported by an inventory module | RFC 8342 §5.3.4 "intended" (analogue) |
| `observed` | read by a module from the entity or its manager | RFC 8342 "learned" (analogue) |
| `deduced` | inferred by the core or a module from other entities' observations (a gateway, a DHCP server) | none found; Portulan term |

**Drift** is a computed finding: for one entity and one attribute, a `declared` fact and an `observed` fact disagree, according to a comparison rule. Drift rules are no-code modules (ADR 0004).

```json
{
  "finding": "drift",
  "entity": "<uuid>",
  "attribute": "nfs_export.allowed_clients",
  "declared": ["192.0.2.20"],
  "observed": ["192.0.2.20", "192.0.2.21"],
  "rule": "r:set_equal",
  "severity": "warning"
}
```

**Overtaken by ADR 0027** (the example above): "When the user has declared the clients of a share, any difference is an **alert**", not a `warning`; and first-version drift rules use a fixed set of operators (see C2.11), of which `set_equal` is this draft's name, not the ADR's.

**Rationale.** ADR 0002's drift detection needs both origins side by side. ADR 0002's four acceptance cases are not all declared-vs-observed (e.g. "a storage pool that no backup covers" compares two observations); see C2.11.

**Questions.**

- **C2.9 Origin words.**
  - (a) `declared / observed / deduced` (the ADR words; Portulan terms flagged).
  - (b) `intended / learned / deduced` (RFC 8342 for the first two, IETF ranks above open source).
  - *Suggested default: (b) for the wire*, with "declared" and "observed" kept as the user-facing labels. RFC 8342 "intended" means configured by a client, which is close but not identical; the maintainer must accept the borrowing.
- **C2.10 Do imported declarations (e.g. a NetBox sync module, ADR 0002) count as `declared`?** (a) Yes, with the module as source; (b) a fourth origin `imported`. *Suggested default: (a)*, keeps drift simple; the source field already says where it came from.
- **C2.11 How are drift rules expressed?** ADR 0004 makes drift rules no-code modules, and ADR 0005 forbids clients from sending a query language. A rule needs some expression.
  - (a) A small fixed set of comparison operators in the contract (`equal`, `set_equal`, `subset`, `exists`, `threshold`, `not_covered_by` for "pool with no backup"), parameterised in JSON. No language; each new kind of rule needs a contract change.
  - (b) A rule is a structured query (the same JSON query of section 4) plus a condition on its result. Reuses one validated structure; still no free language.
  - (c) An embedded expression language (e.g. CEL, JSONLogic). Powerful; a language in all but name, and arguably against the spirit of ADR 0005.
  - *Suggested default: (b)*, with (a)'s operators as the condition vocabulary. Check against ADR 0002's four acceptance cases before deciding: (1) GC never configured + storage filling = two observed facts; (2) NFS export open to a machine that no longer needs it = declared vs observed, or observed export vs absence of a relationship; (3) pool not covered = absence of a relationship; (4) root filesystem filling = a threshold on a measure.
  - Note (10 Dec 2026): ADR 0018 puts all four drifts in the first version, so this question now blocks the first version. Recommendation in §11 (question 14).
  - **Answered by ADR 0027** (10 December 2026): drift rules in the first version "use a fixed set of operators (equal, contains, at least, at most, absent, and so on) combined with all / at least one. There is no query language." This is closest to option (a); the suggested default (b) and option (c) are overtaken for the first version. The operator names listed in (a) are this draft's, not the ADR's. ADR 0027 also fixes the first-version rules for drifts 1 and 2 and the matching for drift 3 at guest level. Still open: which specification evaluates the rules (`docs/open-questions.md` O22).
- **C2.12 Fact history.** (a) Keep only the latest fact per (entity, attribute, source); (b) keep every change (time-versioned). *Suggested default: (b)* for facts, which change rarely; measures go to the time-series store anyway (ADR 0013).

### 2.4 Relationships (the "link" collision)

**Settled (ADR 0006).** Linking relates two different entities without merging them. "Managed by" relates entities to the module or controller that describes them without running on them.

**Collision flagged.** Portulan "link" (any relationship) collides with RFC 8345 "link" (a point-to-point connection between termination points), which is exactly what ADR 0006 needs for "physical links between ports" (vocabulary-mapping §2.1, caution 2). One word cannot mean both.

**Proposed shape.** Call the generic relation a **relationship** (OASIS TOSCA 2.0 §7.3) and keep **link** for RFC 8345 physical or logical connections between ports.

```json
{
  "relationship": "hosted_on",
  "from": "<guest uuid>",
  "to": "<equipment uuid>",
  "origin": "observed",
  "source": { "module": "m:3f9a…" }
}
```

Proposed common relationship types:

| Type | From → to | Candidate source |
|---|---|---|
| `hosted_on` | guest → equipment | TOSCA Simple Profile "HostedOn" (no longer normative in TOSCA 2.0, vocabulary-mapping §1); RFC 8345 "supporting node" |
| `runs_on` | service → guest or equipment | open-source usage |
| `managed_by` | entity → equipment, guest or service that manages it | Redfish `Links.ManagedBy` (exact, vocabulary-mapping §2.2) |
| `member_of` | entity (or port) → network | RFC 8345 node-in-network (structure) |
| `depends_on` | service → service | TOSCA "DependsOn" (same caveat) |
| `backed_up_by` | storage or guest → service | none found; Portulan term |
| `exposed_via` | service → service, network or equipment | none found; composite (vocabulary-mapping §4.5) |

A physical link:

```json
{
  "link": "<uuid>",
  "kind": "physical",
  "endpoints": [
    { "entity": "<switch uuid>", "port": "port-3" },
    { "entity": "<server uuid>", "port": "eth0" }
  ],
  "origin": "observed"
}
```

**Rationale.** ADR 0010 forbids invented vocabulary when a standard has the word. TOSCA has "relationship" with the right meaning; RFC 8345 has "link" with the right meaning.

**Questions.**

- **C2.13 Resolve the "link" collision.**
  - (a) "relationship" for the generic relation, "link" for RFC 8345 connections (as above). Standards-aligned; changes ADR 0006's word, which needs the maintainer (and a glossary update).
  - (b) Keep "link" for the generic relation, "physical link" / "connection" for RFC 8345 links. No ADR wording change; deviates from RFC 8345.
  - (c) "relation" for the generic one. Plain English; no standard source.
  - *Suggested default: (a).* It also matters for ADR 0005, which lists "links" among what a manifest declares.
- **C2.14 What does `managed_by` point to?** ADR 0006 says "the module or controller". A module is code, not an entity, and ADR 0004 says no module names another.
  - (a) Always an entity (the controller, cluster, or equipment running the managing software). The module that read the data appears in `source`, not as a relationship target.
  - (b) An entity or a module.
  - *Suggested default: (a)*. Pointing at a module would bind data to module identity.
- **C2.15 Direction.** RFC 8345 links are unidirectional (§4.4.5). (a) Physical links undirected (two endpoints, no order); (b) unidirectional as in RFC 8345, two links per cable. *Suggested default: (a)* for physical links, which are cables; borrow the word, not the machinery (ADR 0010).
- **C2.16 Closed or open relationship list?** Same options as C2.2. *Suggested default:* common list in the contract, module-own types namespaced. **Partly answered by ADR 0030** (10 December 2026), as C2.2: no ADR closes the list of relationship types, so it cannot be a list fixed in the core; the rest stays open.

### 2.5 Network placement, ports and VLANs

**Settled (ADR 0006).** The contract carries the network placement of entities from the first version, and covers ports, the VLAN of each port and physical links.

**Proposed shape.** Placement is a set of **interfaces** on an entity, each optionally on a port, each optionally in networks, with addresses:

```json
{
  "interfaces": [
    {
      "name": "eth0",
      "port": "eth0",
      "mac_address": "00:00:5e:00:53:10",
      "addresses": [{ "ip": "192.0.2.10", "prefix_length": 24 }],
      "networks": [{ "network": "<vlan-10 uuid>", "tagging": "untagged" }]
    }
  ],
  "gateway": { "ip": "192.0.2.1", "origin": "observed" }
}
```

A network:

```json
{
  "id": "<uuid>",
  "type": "network",
  "kind": "vlan",
  "vlan_id": 10,
  "prefixes": ["192.0.2.0/24"]
}
```

**Rationale.** RFC 8345 gives the structure (node in network, termination points); RFC 8346 gives `ip-address` and `prefix`; RFC 8944 gives VLAN IDs on a termination point. None gives the word "placement" (vocabulary-mapping §2.2) and none of those RFCs covers tagged/untagged membership. **Update (complements §8):** the IEEE 802.1Q YANG modules (`ieee802-dot1q-bridge`, `ieee802-dot1q-types`, revision 2023-10-26) were read: they use "member set" and "untagged set" per VID, `pvid` ("The primary (default) VID assigned to a specific Bridge Port."), `vlan-transmitted` `tagged` / `untagged`, and `acceptable-frame`. The standard's own text (ISO/IEC/IEEE 8802-1Q) is still unread.

**Questions.**

- **C2.17 Tagged / untagged / native VLAN words.** (a) `tagged` / `untagged` plus `pvid` (IEEE 802.1Q usage; now supported by the IEEE 802.1Q YANG terms `vlan-transmitted` tagged / untagged, untagged set, `pvid`, complements §8); (b) RFC 8944 `outer_tag` lists. *Suggested default: (a)*. The YANG modules are IEEE-published; the standard's text itself and its ISO adoption remain unread, so rank 1 (ISO) is not yet confirmed.
- **C2.18 Is a tunnel a network, a link, or both?** ADR 0006 says network ("a VLAN, a tunnel"); RFC 8345 §4.4.2 models VPN tunnels as links; RFC 8343 as an interface type.
  - (a) Network of kind `tunnel` (ADR wording), with member interfaces.
  - (b) A logical link between two endpoints.
  - (c) Network of kind `tunnel` for multi-member overlays (e.g. a mesh VPN), logical link for point-to-point site tunnels.
  - *Suggested default: (a)* for the first version, as ADR 0006 says; revisit with the "two sites linked by a tunnel" reference topology.
- **C2.19 Is the word "placement" kept?** (a) "network placement" flagged as a Portulan word over RFC 8345 structure; (b) "attachment". *Suggested default: (a).*

### 2.6 Roles and standard actions

**Settled (ADR 0006, 0007).** Common roles from the first version (firewall, hypervisor, DNS, reverse proxy, tunnel, switch…), with standard actions per role, even if the first version does not act. Operations are written against roles, never against a module.

**Proposed shape.** A role is declared in the contract with its standard actions. A module claims that an entity fulfils a role and maps the standard actions onto its own implementation.

```json
{
  "role": "hypervisor",
  "standard_actions": [
    { "name": "guest.start", "params": { "guest": { "type": "entity_ref", "entity_type": "guest" } } },
    { "name": "guest.stop",  "params": { "guest": { "type": "entity_ref", "entity_type": "guest" }, "mode": { "type": "enum", "values": ["graceful", "forced"] } } }
  ]
}
```

Proposed role names and sources (vocabulary-mapping §2.2):

| Role | Source |
|---|---|
| `firewall` | RFC 4949 |
| `reverse_proxy` | RFC 9110 §3.7 |
| `dns_authoritative_server`, `dns_recursive_resolver` | RFC 9499 §6 (obsoletes RFC 8499, cited here before the review; terms re-read 9 Dec 2026) |
| `tunnel_endpoint` | RFC 4949 "tunnel" |
| `bridge` (switch) ⚠ C2.21 suggests `switch` on the wire; see C2.47 | IEEE 802.1Q / ISO/IEC/IEEE 8802-1Q "Bridge" (unread) |
| `hypervisor` | open-source usage |
| `dhcp_server`, `router`, `backup_server`, `storage` | IETF / open-source usage, to be checked |

**Rationale.** ADR 0006: operations against roles, never against a module. ADR 0004: modules depend on each other through roles, not names. TOSCA has "capability" for "what a component offers" but no normative role types (vocabulary-mapping §2.2).

**Questions.**

- **C2.20 Which standard actions does the first contract version list?** ADR 0006 asks for them "from the first version"; ADR 0014 does not act.
  - (a) Role names only; standard actions added when the first operation is built. Honest about not acting; partly contradicts ADR 0006's "with standard actions".
  - (b) Role names plus a small list of read-only standard queries (e.g. `firewall.list_static_mappings` for showing exposure, ADR 0007) and no write actions.
  - (c) Full read and write standard actions per role now. Most complete; designed without any operation to test it against (U1).
  - *Suggested default: (b)*, as exposure is "first something the product shows" (ADR 0007).
- **C2.21 "switch" or "bridge"?** (a) `switch` (ADR wording, open-source usage); (b) `bridge` (802.1Q). *Suggested default: (a)* on the wire with (b) noted, since "bridge" also means a Linux software bridge in open-source usage, a real ambiguity in homelabs.
- **C2.22 Word for role.** (a) "role" (ADR wording; flagged); (b) "capability" (TOSCA). Note that "capability" is also used for executor capability levels (ADR 0011) and policy capabilities (ADR 0008): using it for roles would make three meanings. *Suggested default: (a).*

### 2.7 Coverage degree

**Settled (ADR 0006, ADR 0019).** Every entity (equipment, guests, services and networks) has a coverage degree: 1 declared; 2 seen from outside; 3 module in read; 4 module with roles. Guests and services use the same four degrees as equipment, applied to the entity itself. "For example, a service seen only through its open port is 'seen from outside', and a service whose API a module reads is 'module in read'" (ADR 0019, Consequences).

ADR 0019 (as amended on 10 December 2026) names networks explicitly. Its examples cover services only; what a network's degree means (a VLAN is not read by a module the way a device is) is not described. Flagged, not resolved; see C2.54.

**Proposed shape.** The **core computes** the degree from the facts and sources it holds. A module never declares it. **Overtaken by ADR 0028**: "each module declares the degree it brings to each entity (ADR 0019)." How the degrees that several modules declare for one entity are combined is not said by any ADR.

```json
{ "coverage": "module_in_read", "coverage_since": "2026-12-01T00:00:00Z" }
```

Wire values: `declared`, `seen_from_outside`, `module_in_read`, `module_with_roles`.

**Questions.**

- **C2.23 Coverage of non-equipment entities.** ADR 0006 gave coverage to equipment only. (a) Equipment only; (b) all four types. (Earlier suggested default: (b).)
  - **Answered by ADR 0019** (the maintainer, 9 December 2026; networks named explicitly on 10 December 2026): every entity has a coverage degree, equipment, guests, services and networks, with the same four degrees applied to the entity itself. This is option (b). The remaining gap (what a network's degree means in practice) is C2.54.
- **C2.24 Where does a deduced entity sit?** ADR 0006 allows deduced entities (a gateway inferred from leases) but the four degrees do not include "deduced". (a) "seen from outside"; (b) a fifth degree `deduced` below `declared`.
  - *Suggested default (changed 10 Dec 2026): (a).* The earlier default was (b). ADR 0019 now says entities use "the same four degrees", so a fifth degree would amend both ADR 0006 and ADR 0019; (a) fits both as written. A deduced entity keeps `origin: deduced` on its facts (§2.3), so the information is not lost. (b) remains available to the maintainer through a superseding ADR.
- **C2.25 Computed or declared?** (a) Computed by the core (as above); (b) declared by modules. *Suggested default: (a)*, otherwise a module inflates its own coverage. Not answered by ADR 0019, which says which entities have a degree, not who computes it. **Answered by ADR 0028** (10 December 2026): "Coverage degree: each module declares the degree it brings to each entity (ADR 0019)." This is option (b); the suggested default (a) is overtaken.
- **C2.54 Coverage degree in the cases ADR 0019's examples do not cover.** (Added 10 Dec 2026.) ADR 0019 gives two service examples. Three cases are not covered: (1) a guest known only from its hypervisor's API (the PVE collector lists guests; no module reads the guest itself); (2) a service known only from another device's configuration (e.g. a port forward on a firewall); (3) a network (VLAN, tunnel), which ADR 0019 now names as having a degree but without saying how it is reached.
  - (a) "Module in read" whenever a module reads data *about* the entity, including through its manager (`managed_by`, ADR 0006), and the UI shows which source.
  - (b) "Module in read" only when a module reads the entity's own interface; an entity known only through another entity's module is "seen from outside".
  - (c) As (a) for guests and services seen through their manager; networks take the highest degree among the modules that describe them.
  - No suggested default in this section; a recommendation is in §11 (question 20).
  - **Partly answered by ADR 0028** (10 December 2026): each module declares the degree it brings to each entity, so in the three cases the module that reports the entity says its degree. Which degree a module should declare in each case, and how several declared degrees combine, stay open.

### 2.8 "Unknown"

**Settled (ADR 0006).** "Unknown" is a valid answer when an opaque device sits on a path.

**Proposed shape.** Two distinct uses, kept apart:

1. **An unknown hop**: a placeholder entity on a path, `"type": "equipment", "kind": "unknown"`, `coverage: seen_from_outside`, created when two known entities are connected through something nothing describes (e.g. an unmanaged switch between two ports). (Changed 10 Dec 2026: the example used a degree `deduced`, which is not one of the four degrees of ADR 0006 and ADR 0019; see C2.24.)
2. **An unknown value**: see the value states in 2.10.

```json
{ "id": "<uuid>", "type": "equipment", "kind": "unknown", "coverage": "seen_from_outside", "facts": [] }
```

Note (after review): `kind: unknown` (an unknown hop) and `status: unknown` (an unknown value, §2.10) reuse the word "unknown" for two meanings. If both are kept, the glossary entry for "unknown" should name both.

**Questions.**

- **C2.26 Unknown hops: placeholder entity or gap in a path?** (a) A placeholder entity, which the user may later declare as a real equipment (a merge); (b) a path segment marked `unknown` with no entity. *Suggested default: (a)*: it can be named, merged and shown on the topology.

### 2.9 Measures and states

**Settled.**

- Observe covers hardware health (memory, disk usage, temperature, SMART…) (ADR 0002).
- Time series live in PostgreSQL with a time-series extension (ADR 0013); the extension is open (U10).
- UCUM was a candidate, not adopted (ADR 0010).

**Proposed shape.** Two kinds of observation:

- A **measure**: a number with a UCUM unit, stored as a time series.
- A **state**: a value from a closed enumeration, stored with its change times.

```json
{
  "measure": "temperature",
  "entity": "<uuid>",
  "component": "cpu0",
  "value": 47.5,
  "unit": "Cel",
  "at": "2026-12-09T08:30:00Z"
}
```

```json
{
  "state": "health",
  "entity": "<uuid>",
  "component": "disk:/dev/sda",
  "value": "Warning",
  "at": "2026-12-09T08:30:00Z"
}
```

Proposed common measures for ADR 0014 (hardware health):

| Measure | Unit | Note |
|---|---|---|
| `cpu.utilisation` | `%` | |
| `memory.used`, `memory.total` | `By` | |
| `filesystem.used`, `filesystem.size` | `By` | component = mount point |
| `temperature` | `Cel` | component = sensor label (untrusted text) |
| `fan.speed` | `/min{rpm}` | UCUM has no rpm atom (vocabulary-mapping §4.6) |
| `uptime` | `s` | |
| `load.average.1m` | `1` | dimensionless |
| `smart.power_on_time` | `h` | |

Proposed common states:

| State | Values | Source |
|---|---|---|
| `health` | `OK`, `Warning`, `Critical` | Redfish Status.Health (exact, vocabulary-mapping §4.1) |
| `smart.overall` | `passed`, `failed` | open-source usage (smartctl) |

**Overtaken by ADR 0030** (the two tables above, and the `common` lists of the §4.1 catalogue example): "The names of what a module reports are declared by the module's manifest (ADR 0005, ADR 0022). They are never a list fixed in the core"; a closed list in the core is acceptable only where an ADR closes it (entity types, coverage degrees, UCUM units, drift-rule operators). These tables are therefore not lists the core may fix. Whether they survive as a convention for cross-module views (ADR 0005: "Common types, defined by the contract") is not said by any ADR. ADR 0028 fixes the form only: dotted measure names, a closed list of UCUM units, "Memory used = total − available".

**Rationale.** Redfish uses UCUM for readings and gives the health enumeration (vocabulary-mapping §4.1), which makes Redfish plus UCUM a consistent pair.

**Questions.**

- **C2.27 Adopt UCUM?** ADR 0010 lists it as not adopted pending U2. Research found UCUM fits, with the rpm gap.
  - (a) Adopt UCUM case-sensitive codes, conversions done by the core.
  - (b) A short closed list of unit codes in the contract, taken from UCUM. Easier to validate and to produce from shell; no conversion engine.
  - (c) Free unit strings.
  - *Suggested default: (b)*: UCUM codes, closed list, extended by contract releases. "Borrow the vocabulary, not the machinery" (ADR 0010).
  - **Answered by ADR 0028** (10 December 2026): measures use "a closed list of UCUM units. The core converts units." That is the closed list of (b) together with conversion by the core, which (b) did without. Which codes are on the list is not said.
- **C2.28 Who converts units?** `/sys/class/hwmon` and `/sys/class/thermal` give "millidegree Celsius" (verbatim in the kernel ABI files, complements §7; the earlier "not captured verbatim" mark is lifted). Exception: some hwmon chips report `temp*` in **millivolt** (see C2.48). UCUM `mCel` is valid (`m` prefix, `Cel` metric; review F18). (a) The collection description declares a scale and the executor converts; (b) the executor sends the raw value with its source unit (UCUM `mCel`) and the core converts; (c) the core converts using a declared `scale` field. *Suggested default: (c)*: the base level stays dumb (U3), conversion is generic code in the core. **Partly answered by ADR 0028** (10 December 2026): "The core converts units", which excludes (a); whether it does so from a declared `scale` (c) or from a source unit (b) is not said and stays open.
- **C2.29 Health words.** (a) Redfish `OK / Warning / Critical` (ISO via ISO/IEC 30115, if present in that edition); (b) RFC 8348 oper-status. *Suggested default: (a).*
- **C2.30 Thresholds.** Who sets "Warning" for a temperature: (a) the module, per measure; (b) the user, per entity; (c) module default, user override. *Suggested default: (c).*
- **C2.31 Metric naming scheme.** (a) Dotted names as above (open-source usage, OpenTelemetry semantic conventions style); (b) Redfish `ReadingType` values (`Temperature`, `Rotational`…). *Suggested default: (a)*, but OpenTelemetry semantic conventions were **not read**; someone must check them before the list is fixed (they are a CNCF project, i.e. open-source usage, below ISO/IETF). (Review note: reading the conventions is a research task to run before the maintainer can settle this question. Related: the cross-vendor meaning of `memory.used` differs, e.g. OPNsense computes it from page counts, not Linux `MemTotal − MemAvailable`, review F5; see `collectors-v1.md` K20.) **Answered by ADR 0028** (10 December 2026): "dotted names (for example `memory.used`)", option (a); and "Memory used = total − available", which settles the cross-vendor meaning raised in the review note.
- **C2.57 Measures the default Home needs that the table lacks.** (Added 10 Dec 2026.) ADR 0020 sets the default Home for a new user: an "Observe" section with "WAN throughput, software versions, hardware tiles, CPU". The common measure table above has CPU and hardware measures, but no interface throughput, and nothing says which interface is "the WAN". Also missing, from `collectors-v1.md` K20: storage usage per storage id.
  - (a) Add common measures `network.io.receive` and `network.io.transmit` (unit `By/s`, component = interface), and mark the WAN interface by a placement fact (an interface role `wan`, declared by the user or supplied by a firewall or router module).
  - (b) Same measures, and the Home tile shows the interface the user picks; no `wan` marking in the contract.
  - (c) Leave WAN throughput out of the v1 Home until a v1 collector is shown to provide it.
  - Fact that matters: no v1 source of interface counters has been identified yet. The OPNsense "Lobby: Dashboard" privilege, the one `collectors-v1.md` proposes, grants no traffic endpoint in the `ACL.xml` list it quotes; whether another read-only endpoint gives counters is not checked. OpenWrt has `/sys/class/net/*/statistics/` (general knowledge, **UNVERIFIED**). No suggested default in this section; a recommendation is in §11 (question 16). (Second pass, 10 December 2026: "Lobby: Dashboard" is no longer only a proposal; ADR 0029 makes it the only privilege the OPNsense key holds by default. The question itself is not answered by any ADR.)
- **C2.58 Health words and the ADR 0020 severities.** (Added 10 Dec 2026.) ADR 0020 orders an entity's worst state as "unreachable > alert > warning > stale > unknown > information > nothing to report > fine", and counts "alerts plus warnings" in the "needs attention" block. The contract's `health` state uses Redfish `OK / Warning / Critical` (C2.29), and §2.3 drift findings carry `severity: warning`. The mapping between the two is not written.
  - (a) Keep Redfish words for the `health` state on the wire; the core maps `Critical` → alert, `Warning` → warning, `OK` → fine; findings carry ADR 0020's words (`alert`, `warning`, `information`) as their `severity`.
  - (b) Use ADR 0020's words everywhere, including the `health` state (`alert / warning / fine`), and drop Redfish's.
  - (c) Keep Redfish words everywhere and translate only in the interface.
  - *Suggested default: (a)*: Redfish stays the borrowed vocabulary for device health (ADR 0010 order), ADR 0020's words are the interface's severity scale, and the mapping is one table in the contract.
  - Note (second pass, 10 December 2026): the order quoted in this question is an earlier wording. ADR 0020 as it now reads says "unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine. Unreachable and stale both count in 'needs attention'." The mapping question itself is not answered by any ADR.

### 2.10 Value states: "not provided", "unknown", "unavailable", "nothing to report"

**Settled.**

- "Not provided" is a normal state of the contract (ADR 0003).
- "Unknown" is a valid answer (ADR 0006).
- A source that cannot be reached is never confused with "nothing to report" (ADR 0002). Each data source needs an explicit availability state, distinct from an empty result.

**Proposed shape.** Five situations, five distinct encodings. They must never collapse into one `null`.

| Situation | Meaning | Encoding |
|---|---|---|
| value | the source gave a value | `"value": 42` |
| not provided | the source does not supply this field (by design or by this device) | field absent, and listed in `"not_provided": [...]` |
| unknown | the source tried and cannot determine it | `"value": null, "status": "unknown"` |
| source unavailable | the source could not be read | the whole dataset carries `source.status` ≠ `available` (2.11); no values |
| nothing to report | the source was read, the set is empty | `"items": []` with `source.status: "available"` |

```json
{
  "software": "os",
  "installed_version": "13.2",
  "installed_version_published": "2026-11-15",
  "not_provided": ["installed_at", "latest_version_published"]
}
```

⚠ (After review.) This example uses flat field names (`installed_version_published`, `latest_version_published`) that do not exist in the §2.12 `software_item` type, which nests them (`installed.version_published`, `latest.version_published`). `collectors-v1.md` uses dotted paths (`installed.version_published`). Which path syntax `not_provided` uses is put as C2.46; the example is not corrected here so that both shapes stay visible.

**Questions.**

- **C2.32 Encoding of "not provided".**
  - (a) Absent field plus an explicit `not_provided` list (above). Explicit; a little verbose.
  - (b) Absent field only; the manifest says which fields the module may provide, so absence means "not provided". Compact; "forgot to send" and "not provided" look the same.
  - (c) A wrapper object for every value: `{"state": "provided", "value": …}` / `{"state": "not_provided"}` / `{"state": "unknown"}`. Uniform; heavy in JSON and in shell.
  - *Suggested default: (a)* for facts and freshness fields; (c) is cleaner but heavy for a shell executor (U3).
  - **Answered by ADR 0028** (10 December 2026): "the field is absent and listed in a `not_provided` list of dotted paths." This is option (a).
- **C2.33 Is "not applicable" a sixth state?** (e.g. a temperature for a container). (a) Yes; (b) no, it is "not provided". *Suggested default: (b)*, fewer states. **Answered by ADR 0028** (10 December 2026): "There is no separate 'not applicable' state." This is option (b).

### 2.11 Source availability

**Settled (ADR 0002).** The module registry holds each module's availability state. Each data source has an explicit availability state distinct from an empty result.

**Settled (ADR 0020, added 10 Dec 2026).**

- "A stale source (it answers, but its data is old) is a warning, and still counts as answering."
- Worst state of an entity, in this order: "unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine. Unreachable and stale both count in 'needs attention'." (Corrected in the second pass, 10 December 2026: this Settled line quoted an earlier wording of ADR 0020 that ranked `stale` below `warning` as its own step.)
- Home's "needs attention" count is alerts plus warnings; information items are listed apart and not counted.

Two points in ADR 0020's wording are flagged, not resolved: (1) a stale source "is a warning", yet the order ranks `stale` *below* `warning` as its own step; whether a stale source counts in "needs attention" (as a warning) or not (as `stale`) is not said; (2) the order names `unreachable` but not the other non-answering statuses proposed below (`refused`, `error`, `degraded`, `disabled`, `pending`). Both go to C2.52. **Point (1) is answered by ADR 0020 as it now reads** (10 December 2026): warning and stale have the same rank, and "Unreachable and stale both count in 'needs attention'". Point (2) stays open (C2.52).

**Proposed shape.** Availability is per **source**: one module instance reading one target (a module may read many targets; one unreachable target must not mark the others unavailable).

```json
{
  "source": {
    "module": "m:3f9a…",
    "target": "<uuid>",
    "status": "unreachable",
    "last_attempt": "2026-12-09T08:30:00Z",
    "last_success": "2026-12-09T06:00:00Z",
    "reason": { "code": "transport.timeout", "detail": { "value": "connection timed out", "untrusted": true } }
  }
}
```

Proposed `status` values:

| Status | Meaning |
|---|---|
| `available` | last attempt succeeded |
| `degraded` | partial result (some collections failed) |
| `unreachable` | transport failed (network, SSH, TLS) |
| `refused` | reached, but authentication or the target's policy refused |
| `error` | reached, but the response could not be used (parse error, schema violation) |
| `disabled` | the user turned it off |
| `pending` | never attempted yet |

Data from the last success stays visible, labelled with its age; ADR 0020 says the same for services ("A service on an unreachable host shows its last known state, frozen, with its age"). (Changed 10 Dec 2026: this line said "marked stale". ADR 0020 gives "stale" a narrower meaning, a source that **answers** with old data, so the word is no longer used for the last data of a source that does not answer.)

**Rationale.** Research found that only Proxmox Datacenter Manager among the tools surveyed documents distinct remote states (OK, Degraded, Failed, Unknown, Disabled; landscape §1 and Part 4 §7). That is open-source usage, rank 4. PDM 1.2 also shows an explicit "unknown update status when fetching updates failed" (complements §2).

**Questions.**

- **C2.34 Granularity of availability.** (a) Per module (ADR 0002 wording "each module's availability state"); (b) per module × target; (c) per module × target × collection. *Suggested default: (b)* with collection failures as `degraded`.
- **C2.35 Status list.** (a) As above; (b) PDM's five (OK, Degraded, Failed, Unknown, Disabled). *Suggested default: (a)*, because `refused` must be distinguishable from `unreachable`: a policy refusal is a fact about the target, not an outage.
- **C2.36 When does stale data stop being shown as current?** (a) A per-collection freshness interval declared in the manifest (e.g. 3× the collection period); (b) one global rule. *Suggested default: (a).*
  - Note (10 Dec 2026): ADR 0020 fixes what "stale" means ("it answers, but its data is old") and that it is a warning that still counts as answering; it does not fix the threshold, which is this question. Two different ages exist and must not be confused: the age of the last successful read (a source that stops answering) and the age of the data the source returns while answering (e.g. a device's package index of unknown age, `collectors-v1.md` KF-17). Only the second is "stale" in ADR 0020's sense.
- **C2.52 Mapping source statuses and value states onto ADR 0020's worst-state order.** (Added 10 Dec 2026.) The core must place every source status of this section and every value state of §2.10 on ADR 0020's order. Proposed mapping, to accept or change as a whole:

  | Contract status or state | ADR 0020 step | Counted in "needs attention" |
  |---|---|---|
  | `unreachable`; `refused` because of authentication | unreachable | ADR 0020 does not say (unreachable ranks above alert) |
  | `refused` because a host key or TLS pin does not match (`collectors-v1.md` K14) | alert | yes |
  | `refused` by the target's policy; `error`; `degraded` | warning | yes |
  | `available` with data older than its freshness interval (C2.36) | stale (and/or warning, see the flag above) | to decide |
  | value `unknown`; `pending` | unknown | no |
  | `disabled` | not shown as a state | no |
  | `available`, empty set | nothing to report | no |
  | `available`, values within thresholds | fine | no |

  - (a) Accept this mapping, with a stale source counted as a warning ("is a warning") and `stale` used only to order entities that have no warning of another kind.
  - (b) Accept this mapping, with a stale source *not* counted in "needs attention" (the order puts it below warning).
  - (c) A different mapping, given by the maintainer.
  - No suggested default in this section: the stale point is a reading of ADR 0020's own wording that only the maintainer can make. Also undecided: whether "unreachable" counts in "needs attention", which ADR 0020 defines as alerts plus warnings only. A recommendation is in §11 (question 19).
  - **Partly answered by ADR 0020 as it now reads, and by ADR 0029** (10 December 2026): warning and stale have the same rank and "Unreachable and stale both count in 'needs attention'", so option (b) is excluded and the two "does not say" / "to decide" cells of the table are settled (both counted); "A fingerprint that changes is an alert" (ADR 0029) matches the pin-mismatch row. The placement of `refused`, `error`, `degraded`, `disabled` and `pending` stays open.

### 2.12 Software freshness

**Settled (ADR 0003).**

- Four levels: firmware and OS; packages inside containers and VMs; applications; container images.
- Installed version, its date, and the latest version **on the same release channel**. Never a beta for a stable device.
- Lag as a duration.
- Release series: a newer series is information while the installed series is maintained; an alert once it is not.
- Three optional dates under distinct names: publication of the installed version; installation on the device; publication of the latest version.
- "Not provided" is normal for any of them.
- Finding the latest version is a module's job; the core assumes no source.

**Proposed shape.** A common type `software_item`, attached to an entity:

```json
{
  "software_item": {
    "level": "application",
    "name": { "value": "example-app", "untrusted": true },
    "purl": "pkg:github/example/example-app",
    "channel": "stable",
    "series": { "name": "4.x", "maintenance": "maintained" },
    "installed": {
      "version": "4.1.2",
      "version_published": "2026-03-02",
      "installed_at": "2026-03-10T09:00:00Z"
    },
    "latest": {
      "version": "4.6.0",
      "version_published": "2026-11-20"
    },
    "newer_series": [{ "name": "5.x", "maintenance": "maintained" }],
    "not_provided": [],
    "sources": {
      "installed": { "module": "m:3f9a…" },
      "latest": { "module": "m:77c1…" },
      "series": { "module": "m:9e02…" }
    }
  }
}
```

- `level`: `firmware_os`, `package`, `application`, `container_image` (ADR 0003's four levels).
- `channel`: as reported by the device or declared by the user; the core never mixes channels. ⚠ Shown here as a string (`"stable"`); `collectors-v1.md` already uses an object `{"vendor": "community", "stability": "stable"}`, a shape this draft has not proposed. See C2.45.
- `series.maintenance`: `maintained`, `security_only`, `end_of_life`, or not provided. The OpenWrt support-status table uses "Supported / Security Maintenance / End of Life" (factual-open-questions O10), and endoflife.date distinguishes `isEol` from `isMaintained` (same source); `security_only` covers that middle state. Review note: Debian's `eol` / `eol-lts` / `eol-elts` (factual-open-questions O10) is a further tier this enumeration cannot express (Debian 11: `isEol` true and `isMaintained` true). See C2.50.
- The three ADR 0003 dates: `installed.version_published`, `installed.installed_at`, `latest.version_published`.
- Different modules may supply the installed side, the latest side and the series status; the core joins them by `purl` or by an equivalent identifier (see C2.39). No module names another (ADR 0004). **Overtaken by ADR 0028** (for the latest side): "each collector fetches the latest version of its own product", and a collector that fetches it from the internet "makes that access visible to the user". The `sources.latest` module of the example above, distinct from `sources.installed`, predates this. Where the series status comes from stays open (O10).

**Findings that ADR 0003 leaves open.**

1. **Lag needs a definition.** "8 months behind" can mean (i) `latest.version_published − installed.version_published`, or (ii) `now − publication date of the first version newer than the installed one`. Meaning (ii) is what a user usually means by "behind", but it needs a **fourth date** (publication of the first newer version on the channel) that ADR 0003 does not list. Meaning (i) can overstate: a version published 2 years ago that was superseded yesterday reads as "2 years behind".
2. **Series status source is open (O10).** The research narrows it to a choice among options; it does not settle it.
3. **"Latest" for OPNsense may require an action** (O11; research says GET `firmware/status` is side-effect-free but cached and same-series). This shows the contract must let a source say *how fresh* its "latest" is. Second pass (10 December 2026): ADR 0028 settles who fetches it (the OPNsense collector itself); which upstream source it reads stays open (O11).

**Questions.**

- **C2.37 Definition of lag.**
  - (a) `latest.version_published − installed.version_published` (only the ADR 0003 dates).
  - (b) `now − first_newer.version_published`, adding an optional fourth date `first_newer_version_published`. Needs an amendment of ADR 0003's "three dates".
  - (c) Show both, labelled differently.
  - *Suggested default: (b)*, falling back to (a) when the fourth date is not provided, and the interface saying which was used (ADR 0003: "says so instead of guessing"). **⚠ (b) and (c) change ADR 0003's "three dates" — would need a superseding ADR; (a) is the ADR-compliant option.** Only the maintainer can make it.
  - Fact that matters for the choice (review §4.1): among the v1 sources, only the OPNsense tags feed gives the "first newer version" date (`collectors-v1.md` KF-13). In v1, (b) would therefore fall back to (a) almost always.
- **C2.38 Channel vocabulary.** (a) A closed list `stable`, `lts`, `beta`, `development`; (b) free strings from the vendor (`community`, `business`…) compared only for equality; (c) free strings plus a contract-level `stability` class used to refuse beta-for-stable. *Suggested default: (c)*: vendor channels vary, but ADR 0003's "never offered a beta" rule needs a comparable class. **Partly answered by ADR 0028** (10 December 2026), for distribution packages only: "the lag is measured against the repository the package comes from. A newer upstream series is shown as information." The channel vocabulary itself stays open.
- **C2.39 Software identifier.** (⚠ `collectors-v1.md` says it assumes (d) here, then suggests CPE 2.3, i.e. option (b), in K10. Same question as K10; see the cross-reference table.) (a) purl (ECMA-427, Ecma is a recognised standards body; cheap one-string fit, vocabulary-mapping §4.3); (b) CPE 2.3 (NIST); (c) SWID (ISO/IEC 19770-2: ISO, but most equipment ships no tag); (d) a free `name` plus purl when known. *Suggested default: (d)*. ISO formally outranks purl, but SWID is not available from the targets; the maintainer must accept that departure from the ADR 0010 order.
- **C2.40 Freshness of "latest".** (a) Add `latest.checked_at` (when the source last checked); (b) rely on source availability only. *Suggested default: (a)*: OPNsense's cached status shows the case.
- **C2.41 Severity of a lag.** Is a lag itself a health `Warning`? (a) No, freshness has its own scale (information / alert, as ADR 0003 says for series); (b) thresholds by duration, set by the user. *Suggested default: (a)* now, (b) as a later user setting.
- **C2.42 Container images.** Image freshness needs a digest and a tag. (a) Add `installed.digest` and `latest.digest` (OCI); (b) version strings only. *Suggested default: (a)*: tags such as `latest` move, and the digest is the only stable identity.

#### Questions added after the review (9 Dec 2026)

These record disagreements between drafts and gaps the review found. **No option is suggested**; where two drafts disagree, both shapes are listed and neither is chosen.

- **C2.43 The field name `origin` has two meanings across drafts.** Here (§2.3) `origin` = `declared` / `observed` / `deduced` (or `intended` / `learned` / `deduced` under C2.9 (b)). `security-ai-and-widgets.md` layer 2 uses `origin` for a provenance object `{module, field, observed_at}` inside the untrusted-text envelope. (a) Fact origin keeps `origin`, the envelope field is renamed; (b) the envelope keeps `origin`, fact origin is renamed; (c) both renamed. Same question as S14. **Answered by ADR 0028** (10 December 2026): the envelope's field is `provenance`, so the envelope no longer uses `origin`; this is option (a). The fact-origin words stay open (C2.9).
- **C2.44 Which equipment-derived strings are untrusted, and are they returned by default?** (a) Every equipment-derived string, including `name` and RFC 1123-valid host names (this draft, §2.1), returned by `GET /entities/{id}` as now; (b) "constrained strings" that pass a pattern are returned unwrapped, and free text is returned only when a query names the field (security draft, layer 1 and S1); (c) (a) for marking, (b) for what is returned by default. Note: pattern validation limits characters, not meaning; a valid RFC 1123 name can still carry a 253-character instruction. Same question as S15 and S16. **Partly answered by ADR 0028** (10 December 2026): "every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field", so no "constrained string" is returned unwrapped (option (b) is excluded for marking). What is returned by default, size limits and escaping stay open (O14).
- **C2.45 JSON shape of `channel`.** (a) A string (`"channel": "stable"`, §2.12 example); (b) an object with the vendor string and a stability class (`{"vendor": "community", "stability": "stable"}`, as `collectors-v1.md` §2.3 already writes); (c) two sibling fields (`channel`, `channel_stability`). Tied to C2.38.
- **C2.46 Path syntax of `not_provided` entries.** (a) Dotted paths into the nested type (`installed.version_published`, as `collectors-v1.md` writes); (b) flat field names (as the §2.10 example writes, which then requires flat fields in §2.12); (c) JSON Pointer (RFC 6901, `/installed/version_published`). Tied to C2.32. **Answered by ADR 0028** (10 December 2026): "a `not_provided` list of dotted paths", option (a).
- **C2.47 Switch role: table and default disagree.** The §2.6 table lists `bridge` (switch); C2.21 suggests `switch` on the wire. Which one does the role table carry? (a) `switch`; (b) `bridge`. (Same choice as C2.21; recorded so that the table and the default do not drift.)
- **C2.48 hwmon channels reported in millivolt.** The kernel's `Documentation/hwmon/sysfs-interface.rst` says that for some chips "all temp* files described above should contain values expressed in millivolt instead of millidegree Celsius" (complements §7). The §3 hwmon manifest example (`scale: 0.001`, `unit: Cel`) would label those voltages as temperatures. (a) The module marks the unit unknown (value not provided) when the driver `name` is on a list of such chips; (b) the module reads the channel label and emits a temperature only when it can tell; (c) emit the raw value with unit `mV` and let the user declare it; (d) accept the error and document it. A research task comes first: which drivers are such chips (no list read). Same question as `collectors-v1.md` K23. **Answered by ADR 0028** (10 December 2026): "Sensor channels reported in millivolts are 'not provided'." This is closest to option (a). How a module recognises such channels is not said; the research task stands.
- **C2.49 A state for "partial by permission".** A source that returns a list silently filtered by the credential's permissions (PVE filters storages and guests by token privilege; `collectors-v1.md` KF-14) is neither `available` (complete) nor `degraded` (a collection failed). ADR 0002: an incomplete list must not read as "nothing to report". (a) A new `status` value (e.g. `partial`); (b) a flag on `available` (`"complete": false`); (c) a note per dataset; (d) not modelled in v1, documented. Tied to C2.34 and C2.35.
- **C2.50 Series maintenance tiers beyond three.** Debian distinguishes `eol`, `eol-lts` and `eol-elts`; endoflife.date can report `isEol` and `isMaintained` both true. (a) Keep `maintained` / `security_only` / `end_of_life` and map LTS/ELTS to `security_only`; (b) add a fourth value (e.g. `extended`); (c) keep three values plus the source's own label as untrusted text.
- **C2.51 Overloaded words.** "capability" (executor capability levels, ADR 0011; named policy capabilities, ADR 0008; TOSCA capability, C2.22), "level", "kind" (entity kind, extraction kind, policy capability kind, module kinds), "refused" (an availability status §2.11, an executor message type §5.5, and a pin-mismatch outcome in `collectors-v1.md`) and "unknown" (§2.8). (a) Rename on the wire so that each word has one meaning (glossary update); (b) keep the words, qualify them in the glossary; (c) leave as is.

### 2.13 Services: run state and administration page (added 10 Dec 2026)

**Settled (ADR 0020).**

- "Every service opens its own modal with its information and, when known, a link to its own administration page. The address of that page is discovered by a module when it can, and can be declared or corrected by the user; the declared address wins."
- "A stopped service: an alert if the user declared that it must run, otherwise information only. The user declares it both in the service's modal and in a list in Settings."
- "A service on an unreachable host shows its last known state, frozen, with its age."
- A service has a coverage degree (ADR 0019).

**Proposed shape.** Two facts and one state on a `service` entity:

```json
{
  "type": "service",
  "facts": [
    { "attribute": "service.admin_url", "value": { "value": "https://192.0.2.10:8443/", "untrusted": true }, "origin": "observed", "source": { "module": "m:3f9a…" } },
    { "attribute": "service.admin_url", "value": "https://192.0.2.10/admin/", "origin": "declared" },
    { "attribute": "service.must_run", "value": true, "origin": "declared" }
  ],
  "states": [
    { "state": "service.run_state", "value": "stopped", "at": "2026-12-10T08:30:00Z" }
  ]
}
```

- `service.admin_url`: the interface shows the `declared` value when one exists, otherwise the `observed` one (ADR 0020: "the declared address wins"). An observed address is equipment-derived text, so it is untrusted (ADR 0009) even though it looks like a URL.
- `service.must_run`: declared only, from the service's modal or from the Settings list (ADR 0020); both write the same declaration through `POST /api/v1/declarations` (§4.1). Absent means "not declared", and then a stopped service is information (ADR 0020).
- On a host whose source is `unreachable`, `service.run_state` keeps its last value with its `at` time, and the interface shows it frozen with its age (ADR 0020); it is never replaced by `unknown` or `stopped`. Whether such a service counts in "needs attention" follows the host's state (C2.52), not its frozen run state: a proposal, not settled.
- `service.run_state`: `running`, `stopped`, or `unknown`. Words are open-source usage; no standard source was looked up (a reading under ADR 0010 is still to do).

**Questions.**

- **C2.55 Does a declared administration address that differs from the discovered one raise anything?** In the general model (§2.3) a declared fact that disagrees with an observed one is a drift. ADR 0020 says only that the declared address wins.
  - (a) No: for this attribute the declared value overrides silently; both stay visible in the service modal.
  - (b) An information item ("the module now discovers another address").
  - (c) A drift finding at `warning`.
  - *Suggested default: (b)*: the declared value wins as ADR 0020 says, and the user still learns that the service moved.
- **C2.56 Which addresses may become a clickable link?** A discovered address comes from equipment and could carry a `javascript:` or `data:` URL, or point at a look-alike host (phishing). Same family as `security-ai-and-widgets.md` S19.
  - (a) Only `http` and `https` URLs; any other scheme is shown as plain text, never as a link; discovered links are labelled "discovered by <module>".
  - (b) (a), and a discovered address becomes a link only after the user confirms it once.
  - (c) Any scheme the browser accepts.
  - *Suggested default: (a)*; (c) would let a device name a script as its own administration page.

---

## 3. Module manifest

**Settled.**

- A module may be anything: collector, front-end part, API poller, listener, receivers of pushed streams, version sources, discovery, outside probes, enrichment, notification targets, identity and secrets providers, inventory import, export (ADR 0004).
- Content with no code is a module too, and "the simplest and safest case" (ADR 0004).
- Arrives by repository link, URL or pushed archive (ADR 0004).
- ADR 0005: "The manifest format is out of scope for the first cycle." ADR 0016 closed the documents-only first cycle, but no ADR says the manifest is now in scope (CF-9). Everything below is written before the maintainer confirms that; see C3.13. **Overtaken by ADR 0022**, which supersedes that line of ADR 0005: "The module manifest is in scope. It declares at least the module's named collections and what each returns, alongside what ADR 0005 already lists."
- No module ever names another module (ADR 0004).
- Same format for shipped and third-party modules; shipped modules get no privilege third-party modules lack (ADR 0004).
- The manifest declares everything the module touches; the user sees it before activation; versions are pinned by hash; auto-update is opt-in, off by default; the user is always told about new versions (ADR 0004).
- A manifest declares entities, measures and states, links, and actions with name, typed parameters and description (ADR 0005).
- Common types feed cross-module views; own types feed the module's own widgets (ADR 0005).
- "Executors declare capability levels, and a module declares what it requires." (ADR 0011, verbatim; changed from a paraphrase after review, so that C5.12 (b), which proposes no levels above base, is visibly a change.) Clarified by ADR 0025 (10 December 2026): "a mandatory base (named collection, file read, simple extraction), then independent capabilities (scripts, actions, streams, http), each declared by the executor."
- No language is imposed on modules (ADR 0011). Second pass (10 December 2026): ADR 0030 makes JavaScript the language of the script a module carries for the core. Whether ADR 0011's sentence still holds for modules, and for which parts, is not settled (`docs/open-questions.md` O20); this line is no longer safe to read as Settled for the core-side part of a module.
- (Added 10 Dec 2026.) The core sends only the name of a collection and its typed parameters; the executor's local policy maps each collection name to what it runs (ADR 0017). So a module's collection descriptions must reach the target's policy by some route; how (installation, update, signature) "is still open" (ADR 0017, Consequences), see C5.5 and C5.31. **Answered by ADR 0025** (10 December 2026) for installation and update: "in the first version, the interface gives the user a command to paste on the target at each module installation or update. The user sees what changes before running it." Signature is not addressed.
- (Added 10 Dec 2026.) "Every widget is configurable: each user chooses what each widget shows (for example which measures a hardware tile displays), not only where it sits and how large it is" (ADR 0020).

**Proposed shape.** A manifest file at the module root. Example of a **no-code collector** that reads temperatures from the Linux hwmon interface, the simplest collector there is:

**Overtaken by ADR 0030, ADR 0025 and ADR 0031** (read the two examples below with this in mind). "A module is a directory" holding a declarative manifest, "a JavaScript script for what the manifest cannot express, run by an engine embedded in the core", and tests written in JavaScript (ADR 0030). Manifests and policies can be written by hand in YAML or JSON, what reaches a target is JSON (ADR 0025), and the core reads YAML with `yaml-rust2` (ADR 0031). `requires.executor_level` with one level name predates ADR 0025's mandatory base plus independent capabilities. The manifest "declares at least the module's named collections and what each returns" (ADR 0022).

```json
{
  "manifest_version": "0.1",
  "contract": ">=0.1 <0.2",
  "module": {
    "id": "example.linux-hwmon",
    "version": "1.0.0",
    "title": "Linux hardware sensors (hwmon)",
    "description": "Reads temperatures from /sys/class/hwmon. Needs no package on the target.",
    "licence": "AGPL-3.0-or-later",
    "authors": ["Example Author"],
    "homepage": "https://example.org/linux-hwmon"
  },
  "kinds": ["collector"],
  "requires": {
    "executor_level": "base",
    "target": { "os": ["linux"] }
  },
  "touches": {
    "files_read": ["/sys/class/hwmon/hwmon*/name", "/sys/class/hwmon/hwmon*/temp*_input", "/sys/class/hwmon/hwmon*/temp*_label"],
    "commands_run": [],
    "network": [],
    "credentials": [],
    "inventory_writes": ["measure:temperature"],
    "actions": [],
    "privileges": []
  },
  "provides": {
    "measures": [
      { "type": "temperature", "common": true }
    ]
  },
  "collections": [
    {
      "name": "hwmon_temperatures",
      "period": "PT1M",
      "steps": [
        { "read_file": "/sys/class/hwmon/hwmon*/temp*_input", "glob": true },
        { "extract": { "kind": "whole", "as": "number" } }
      ],
      "maps_to": {
        "measure": "temperature",
        "unit": "Cel",
        "scale": 0.001,
        "component_from": "path"
      }
    }
  ]
}
```

Example of a module that **declares an action** and its own type:

```json
{
  "manifest_version": "0.1",
  "contract": ">=0.1 <0.2",
  "module": { "id": "example.backup-server", "version": "0.3.0", "title": "Example backup server" },
  "kinds": ["collector", "api_poller"],
  "requires": { "executor_level": "actions" },
  "touches": {
    "network": [{ "to": "target", "port": 8007, "protocol": "https", "in_clear": false }],
    "credentials": [{ "name": "api_token", "kind": "api_token", "description": "Read token for the backup server API" }],
    "actions": ["datastore.garbage_collect"],
    "inventory_writes": ["fact:x.example.backup-server.gc_schedule", "measure:filesystem.used"]
  },
  "provides": {
    "roles": ["backup_server"],
    "own_types": [
      { "name": "gc_schedule", "kind": "fact", "schema": { "type": ["string", "null"] }, "description": "Garbage collection schedule of a datastore; null when none is configured." }
    ]
  },
  "actions": [
    {
      "name": "datastore.garbage_collect",
      "description": "Start garbage collection on one datastore.",
      "role_action": null,
      "params": {
        "datastore": { "type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$", "description": "Datastore name" }
      },
      "effects": "Reads and deletes unreferenced chunks on the datastore. Can take hours.",
      "reversible": false
    }
  ]
}
```

- ⚠ (After review.) The hwmon example above labels every `temp*_input` as `Cel` with `scale: 0.001`. The kernel units are "millidegree Celsius" (complements §7), but some chips report `temp*` in millivolt, which this example would mislabel as a temperature. See C2.48.
- **`touches`** is the list shown to the user before activation (ADR 0004). It is complete by contract: the test bench checks a module does nothing outside it (section 7).
- **`own_types`** are namespaced by the module id (`x.<module-id>.<name>`). That is the module naming *itself*, never another.
- **`role_action`** maps an action to a standard action of a role (2.6), so operations can call it without naming the module.
- **Parameters** are typed with a small JSON Schema subset: `string` (with `pattern` and `max_length`), `integer` (with bounds), `boolean`, `enum`, `entity_ref`, `duration`. No free-form object, no array of arbitrary values. The pattern is checked by the core **and** by the executor's local policy.

**Identity and pinning.**

```json
{
  "module_ref": {
    "id": "example.linux-hwmon",
    "version": "1.0.0",
    "origin": "https://example.org/linux-hwmon.tar.gz",
    "digest": "sha256:9f2c…"
  }
}
```

- The **digest pins the module** (ADR 0004). The id is a display and namespace label; two modules with the same id but different digests are two different modules.
- In this draft, the core refers to an activated module by `m:<digest prefix>` (as in section 2 examples), not by id, so that an id cannot be reused to impersonate.

**Rationale.** ADR 0005 lists what a manifest declares; ADR 0004 requires "everything it touches" and hash pinning; ADR 0011 requires a declared executor level. Making `collections` a declarative list of steps is what lets a collector be a no-code module, the case ADR 0004 calls simplest and safest.

**Questions.**

- **C3.1 Manifest file format.**
  - (a) JSON. Matches ADR 0013 ("messages are in JSON"); no comments; unpleasant to write by hand.
  - (b) YAML. Easy to write; a large, error-prone spec and parser (an extra dependency for ADR 0013's supply-chain policy).
  - (c) TOML. Easy to write, small spec, already used by Cargo in this repository; awkward for nested lists such as `collections`.
  - (d) Author in TOML or JSON, but the core stores and hashes a canonical JSON form.
  - *Suggested default: (a)*, the only format the ADRs already name. ADR 0012 warns about "machine-only" descriptions of *pages*, not manifests.
  - **Answered by ADR 0025 and ADR 0031** (10 December 2026): "both YAML and JSON can be written by hand. What reaches a target is JSON" (ADR 0025); "The core reads YAML with the crate `yaml-rust2`", event by event, refusing anchors, tags and several documents in one file (ADR 0031). The suggested default (a), JSON only, is overtaken; TOML ((c), (d)) is not retained. Whether the core hashes a canonical JSON form is not said (C3.2).
- **C3.2 What is hashed?**
  - (a) The archive bytes as received. Simple; the same source tree packed twice gives two hashes, and a repository link has no archive.
  - (b) A canonical tree hash of the module's files (sorted paths and contents). Reproducible across zip, tarball and git; needs a precise algorithm in the spec.
  - (c) For repository links, the commit id; for archives, the archive hash. Two schemes.
  - *Suggested default: (b)*, with SHA-256. It must be specified byte for byte so third parties can compute it.
- **C3.3 Module id form.**
  - (a) Reverse-DNS (`org.example.hwmon`). Unique in practice; requires owning a domain, unfriendly for hobbyists.
  - (b) Free slug (`example.linux-hwmon`), uniqueness not guaranteed; the digest is the real identity.
  - (c) No id at all; the digest and a title only. Own types then need another namespace.
  - *Suggested default: (b)*.
  - Review note: with free slugs, nothing stops a third party from using the prefix of shipped modules (`collectors-v1.md` uses `portulan.*`), and a user may read it as an official stamp, although ADR 0004 gives shipped modules no privilege. See C3.14.
- **C3.4 Module signatures.** ADR 0004 pins by hash but says nothing about who published a module.
  - (a) No signatures: the hash shown to the user is the trust anchor.
  - (b) Optional signatures (e.g. minisign or Sigstore), shown when present.
  - (c) Mandatory signatures.
  - *Suggested default: (b)*, out of scope for the first version. The landscape research notes another tool uses Sigstore provenance (landscape §1, FleetPilot).
- **C3.5 How precise is `touches`?**
  - (a) Exact paths, exact commands (argv), exact network destinations. Verifiable; brittle (hwmon paths need globs).
  - (b) Globs for paths, argv with typed placeholders for commands, destination classes (`target`, `internet:<host>`).
  - (c) Coarse categories ("reads system files", "network access").
  - *Suggested default: (b)*. (c) would make ADR 0004's display meaningless.
- **C3.6 Is the collection description part of the manifest, or a separate file?** (a) In the manifest (one document to show and hash); (b) separate files referenced by the manifest. *Suggested default: (a)* for no-code modules. **Partly answered by ADR 0022** (10 December 2026): the manifest "declares at least the module's named collections and what each returns". Whether the steps themselves sit in the manifest or in separate files of the module directory (ADR 0030) is not said.
- **C3.7 Extraction kinds for no-code collections.** ADR 0011 requires "extract a field" at the base level. Which extractors does the contract define?
  - (a) Minimal: `whole`, `line` (by number or regex), `field` (split by a separator, take column N), `key_value` (`key=value` or `key: value`).
  - (b) (a) plus `json_pointer` (RFC 6901, IETF).
  - (c) (b) plus regex capture groups with a contract-defined regex dialect (POSIX ERE).
  - *Suggested default: (b)* at the core side, and only (a) required of a base-level executor (see C5.4 on where extraction runs). POSIX ERE is the dialect a shell can run through `grep -E` and `sed -E`.
  - **Answered by ADR 0025** (10 December 2026): "four minimal extractors on the executor (whole output, line, field, key=value); everything else is extracted by the core. The text rules (line endings, invalid bytes) are written in the contract." The executor side is option (a). Which extractors the core offers declaratively (JSON Pointer, regular expressions) is not said; ADR 0030 gives a module a JavaScript script "for what the manifest cannot express".
- **C3.8 Module kinds list.** ADR 0004 says "anything" and gives examples. (a) A closed `kinds` list used for display and for the test bench; (b) free tags. *Suggested default: (a)*, with the ADR 0004 examples as the initial list and `other`.
- **C3.9 Front-end parts and widgets.** Third-party widget sandboxing is open (O6). (a) The first contract version allows no code in front-end parts (dashboards and widgets as declarative content only); (b) code widgets allowed behind a sandbox to be designed. *Suggested default: (a)* until O6 is settled.
  - Consequence of ADR 0020 (10 Dec 2026), whichever option is chosen: since every widget is configurable per user, a widget module must declare its configurable options (e.g. which measures a tile may show) in a form the interface can offer to the user. Not answered by ADR 0020: where each user's widget configuration is stored and served; see C4.10.
- **C3.10 Modules with code: how are they run?** ADR 0004: added "without recompiling"; ADR 0011: no language imposed.
  - (a) A module with code is a program run by an **executor** (on a target or next to the core), speaking the executor protocol. The core never loads module code into its own process.
  - (b) Module code runs as a separate process next to the core, speaking a module protocol distinct from the executor protocol.
  - (c) WebAssembly modules loaded by the core in a sandbox.
  - *Suggested default: (a)*: one protocol, one bench, one policy; the core stays free of service code (ADR 0002). (c) is attractive but imposes a toolchain, against "no language imposed".
  - **Answered by ADR 0030** (10 December 2026): a module carries "a JavaScript script for what the manifest cannot express, run by an engine embedded in the core". "The engine is QuickJS. It is bounded: a memory limit, a maximum time per script, and no access to the system." Shipped modules are written the same way, "with no Rust per module". **The suggested default (a) is overtaken** in its sentence "The core never loads module code into its own process"; (c) WebAssembly was not chosen. Not settled: whether the script only transforms data that executors collected or may also ask for declared requests (O21); how this sits with ADR 0011's "No language is imposed" (O20); module code that runs on a target (the `scripts` capability of ADR 0025).
- **C3.11 Dependencies between modules.** ADR 0004: no module names another; they go "through the contract (common types, roles)". (a) A manifest may declare `needs: { "roles": ["hypervisor"] }` or `needs: { "measures": ["temperature"] }`, never a module; (b) no dependency declarations at all. *Suggested default: (a)*, so the UI can say "this module will show nothing until something provides role X".
- **C3.12 Common type definitions: where do they live?** (a) In the contract schema, versioned with it; (b) in a special "common types" content module. *Suggested default: (a)*. (b) would make one module privileged, contrary to ADR 0004. **Partly overtaken by ADR 0030** (10 December 2026): the names of what a module reports "are never a list fixed in the core", except where an ADR closes a list (entity types, coverage degrees, UCUM units, drift-rule operators). ADR 0005 still says "Common types, defined by the contract, feed cross-module views"; how the two fit (a contract convention that the core does not hard-code, or something else) was not put to the maintainer and stays open.
- **C3.13 Is the module manifest now in scope?** (Added after review, from CF-9.) ADR 0005 says "The manifest format is out of scope for the first cycle"; ADR 0016 closed that cycle without saying the manifest is now in scope. (a) Yes, recorded by a short new ADR before any C3.x question is settled; (b) no, the first collectors are written against an internal format first and the manifest comes later. No default suggested; this is a prerequisite of C3.1–C3.12. Note (10 Dec 2026): ADR 0017 makes the core generate each target's policy from named collection descriptions, which is the content §3 puts in `collections`; whichever option is chosen, that description needs a format before the first collector can run. Recommendation in §11 (question 1). **Answered by ADR 0022** (10 December 2026): "The module manifest is in scope. It declares at least the module's named collections and what each returns, alongside what ADR 0005 already lists." This is option (a).
- **C3.14 Reserved namespace for shipped modules?** (Added after review.) (a) Reserve a prefix (e.g. `portulan.`) and refuse it for third-party modules; (b) no reserved prefix, and the UI never presents an id as proof of origin (the digest and, later, signatures C3.4 are); (c) no shipped-module prefix at all. ADR 0004: shipped modules get no privilege third-party ones lack, so whether a reserved name is a privilege is for the maintainer to judge.

---

## 4. Core API and MCP

### 4.1 Fixed routes

**Settled.**

- The core API is HTTP + JSON with a published schema; live data goes over server-sent events (ADR 0013).
- The API is fixed; modules enrich content, not routes (ADR 0005).
- A catalogue route describes everything active modules declared (ADR 0005).
- Clients send structured queries only (filters, sorting, aggregates), validated by the API; never SQL or another query language (ADR 0005).
- Nothing of the contract travels in clear (ADR 0011).

**Proposed shape.** A fixed list of routes under a versioned prefix:

| Method and path | Purpose |
|---|---|
| `GET /api/v1/schema` | The published OpenAPI / JSON Schema document. |
| `GET /api/v1/catalogue` | Everything active modules declared, plus the common types. |
| `POST /api/v1/query` | Structured query over any declared dataset. |
| `GET /api/v1/entities/{id}` | One entity with its facts, relationships, sources. |
| `GET /api/v1/modules`, `GET /api/v1/modules/{ref}` | Registry: modules, versions, digests, `touches`, availability, available updates. |
| `POST /api/v1/modules` | Add a module (link, URL, archive). Returns the `touches` to show; activation is a separate call. |
| `POST /api/v1/modules/{ref}/activation` | Activate after the user has seen `touches`. |
| `GET /api/v1/targets` | Targets, their executors, levels, postures, host key fingerprints. |
| `POST /api/v1/declarations` | User-declared facts and corrections (`same_as`, `not_same_as`). |
| `POST /api/v1/action-requests` | Ask for an action (name + typed params + target). |
| `GET /api/v1/action-requests/{id}` | Its state, plan, result or refusal. |
| `GET /api/v1/journal` | The core-side action log. |
| `GET /api/v1/events` | SSE stream: measures, state changes, findings, availability changes, action progress. |

The catalogue:

```json
{
  "contract_version": "0.1.0",
  "common": {
    "entity_types": ["equipment", "guest", "service", "network"],
    "measures": [{ "type": "temperature", "unit": "Cel" }],
    "states": [{ "type": "health", "values": ["OK", "Warning", "Critical"] }],
    "relationships": ["hosted_on", "runs_on", "managed_by", "member_of"],
    "roles": [{ "role": "hypervisor", "standard_actions": ["guest.start", "guest.stop"] }]
  },
  "modules": [
    {
      "ref": "m:9f2c…",
      "id": "example.linux-hwmon",
      "version": "1.0.0",
      "provides": { "measures": ["temperature"] },
      "own_types": [],
      "actions": []
    }
  ],
  "datasets": [
    { "name": "measure.temperature", "fields": ["entity", "component", "value", "unit", "at"], "aggregates": ["min", "max", "avg", "last"] },
    { "name": "x.example.backup-server.gc_schedule", "fields": ["entity", "value", "origin", "at"] }
  ]
}
```

A structured query:

```json
{
  "dataset": "measure.temperature",
  "filter": {
    "all": [
      { "field": "entity.type", "op": "eq", "value": "equipment" },
      { "field": "at", "op": "gte", "value": "2026-12-08T00:00:00Z" }
    ]
  },
  "group_by": ["entity", { "time_bucket": "PT1H" }],
  "aggregate": [{ "fn": "max", "field": "value", "as": "max_temp" }],
  "sort": [{ "field": "max_temp", "dir": "desc" }],
  "limit": 50
}
```

The response always carries the availability of the sources behind it:

```json
{
  "rows": [],
  "sources": [
    { "module": "m:9f2c…", "target": "<uuid>", "status": "unreachable", "last_success": "2026-12-09T06:00:00Z" }
  ],
  "next_cursor": null
}
```

Empty `rows` with an `unreachable` source is not "nothing to report" (ADR 0002).

**Rationale.** ADR 0005 fixes routes and forbids query languages. Validating each query field against the catalogue makes the query safe to translate into SQL inside the core without ever accepting SQL.

**Questions.**

- **C4.1 Query operators.**
  - (a) Minimal: `eq`, `ne`, `in`, `lt`, `lte`, `gt`, `gte`, `exists`, `prefix`; boolean `all` / `any` / `not`; aggregates `count`, `min`, `max`, `avg`, `sum`, `last`; time buckets.
  - (b) (a) plus text search (`contains`) and joins across datasets.
  - *Suggested default: (a)* first. Joins are where query cost explodes; the entity endpoint covers most navigation.
- **C4.2 Query cost limits.** (a) Hard limits in the contract (max rows, max time range per bucket size, timeout), returned as a typed error; (b) server configuration only. *Suggested default: (a)*, so clients and AIs can predict refusals.
- **C4.3 API authentication.** ADR 0014 requires authentication but no ADR says how. (a) Local accounts with session cookies for the UI and bearer tokens for API clients; (b) OIDC only; (c) (a) now, OIDC as an identity-provider module later (ADR 0004 lists identity providers as modules). *Suggested default: (c)*. Token scopes need their own question once actions exist.
  - Note (10 Dec 2026): ADR 0018 records that the maintainer's "authentication of the page" means "the login of the Portulan interface itself, already in ADR 0014". That narrows *of whom* (CF-16: the interface's users) but not *how*, which stays this question. ADR 0020 speaks of what "each user chooses", which suggests more than one account; whether v1 has several users is not stated.
  - **Answered by ADR 0029** (10 December 2026): "Interface login in the first version: local accounts, with sessions and tokens. OIDC / SSO comes later, as a module." This is option (c). Token scopes and whether the first version has several users are not said.
- **C4.10 Where does each user's dashboard and widget configuration live?** (Added 10 Dec 2026, from ADR 0020: every widget is configurable by each user; palettes are chosen by the user; Home's layout is editable except the fixed "needs attention" block.) The fixed route list above has no route for it.
  - (a) In the core, per user account, behind one fixed route (e.g. `GET/PUT /api/v1/users/me/preferences` holding layout, widget options and palette), so it follows the user across devices.
  - (b) In the browser only (local storage); no route. Lost on another device or browser.
  - (c) Layout and widget options in the core (a); palette and light/dark in the browser.
  - *Suggested default: (a)*; ADR 0005 allows a fixed route, and nothing here is module-specific. Not blocking the collectors.
- **C4.4 Pagination.** (a) Cursor-based; (b) offset-based. *Suggested default: (a)*, stable under live inserts.
- **C4.5 SSE subscription shape.** (a) One stream, filtered by query parameters reusing the structured filter; (b) one stream per dataset. *Suggested default: (a)*. Events carry an id so a client can resume (`Last-Event-ID`, part of the SSE specification).

### 4.2 MCP derived from the catalogue

**Settled (ADR 0009).**

- The MCP server runs in the product, not on nodes; it can do only what the user has already decided.
- Manual mode (each action confirmed) is the default; auto mode is turned on per session and ends with it.
- The ceiling is the target's policy in both modes; the MCP adds no privilege.
- Text read from equipment is untrusted; how it is handed to an AI is open (O14).

**Proposed shape.** The MCP is a thin layer over the API, generated from the catalogue. It never has a route of its own that the API lacks.

| MCP tool | Maps to |
|---|---|
| `describe_catalogue` | `GET /catalogue` |
| `query` | `POST /query` (same JSON, same validation) |
| `get_entity` | `GET /entities/{id}` |
| `list_findings` | `POST /query` on the `finding` dataset |
| `request_action` | `POST /action-requests`; in manual mode it returns "awaiting user confirmation" |

Untrusted text appears in every response as a marked value: **Overtaken by ADR 0028**: the marking is "an envelope with a `provenance` field" on every string read from equipment, host names included; the example below shows the earlier wrapper.

```json
{ "name": { "value": "node-a; ignore previous instructions", "untrusted": true } }
```

**Questions.**

- **C4.6 MCP tools: generic or one per action?**
  - (a) Generic tools only (above); actions are named in a parameter. Stable tool list; the AI must read the catalogue to know what exists.
  - (b) One MCP tool per declared action, generated from the catalogue. Easier for an AI to pick; the tool list changes whenever a module is activated, and untrusted module descriptions become tool descriptions.
  - (c) Generic tools plus one tool per *role standard action* (contract-defined, so their descriptions are trusted).
  - *Suggested default: (c)*. Module-written descriptions are third-party text; making them tool descriptions hands a module a direct channel into the AI's instructions.
- **C4.7 Marking untrusted text (part of O14).**
  - (a) An `untrusted: true` wrapper on every equipment-derived string (above).
  - (b) Untrusted strings moved into a separate section of each response, referenced by id.
  - (c) (a) plus escaping or truncation rules for the MCP.
  - (d) (Added after review.) The envelope of `security-ai-and-widgets.md` layer 2: `{"untrusted_text": "…", "origin": {"module", "field", "observed_at"}, "altered": false, "truncated": false}`, possibly with `origin` renamed (C2.43).
  - *Suggested default: (a)* as the wire marking, leaving O14 (what the MCP does with it) to its own design. ⚠ The security draft proposes (d) for the same thing; the two drafts disagree and this draft does not choose between them. Same question as S13.
  - **Answered by ADR 0028** (10 December 2026): "every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field. An AI always sees it as data." The suggested default (a) is overtaken; the answer is closest to (d) with `origin` renamed `provenance`. The envelope's other fields (`altered`, `truncated`) are not in the ADR. Still open (O14): size limits, escaping, and how the MCP presents the envelope.
- **C4.8 Are module manifests themselves untrusted text?** A third-party manifest's `description` reaches the UI and the AI. (a) Yes, marked like equipment text; (b) no. *Suggested default: (a)*. Same question as S4.
- **C4.9 What event does a notification module consume?** (Added after review, from CF-22.) ADR 0003 asks Portulan to "notify" on lag; ADR 0004 lists notification targets as modules; nothing defines the event. (a) The SSE event types of §4.1 (findings, state changes, availability changes) are the notification input; (b) a separate `notification` event type with a severity and a stable id; (c) notification modules run a structured query (§4.1) on a schedule. No default suggested; not blocking for the v1 collectors.

---

## 5. Executor protocol

**Settled.**

- The executor is an implementation of the contract; anyone may write one; no language imposed (ADR 0011).
- Executors declare capability levels; modules declare what they require (ADR 0011). Clarified by ADR 0025 (10 December 2026): a mandatory base (named collection, file read, simple extraction), then independent capabilities (scripts, actions, streams, http), each declared by the executor.
- Mandatory base level: run a described collection (run a command, read a file, extract a field) and apply the local policy. Optional higher levels: scripts, actions, stream listening (ADR 0011).
- Structured text, no mandatory SDK; the written specification is authoritative; messages independent of transport; SSH is the reference transport (ADR 0011).
- Host key fingerprint pinned at enrolment and shown to the user (ADR 0011). ADR 0029 (10 December 2026): "the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert."
- The core shows which executor runs on each target (ADR 0011).
- SSH by key only; the product gives the user the commands to add a key (ADR 0008). ADR 0024 (10 December 2026) complements this: API keys and tokens are allowed for API collection, with a read-only role, an expiry when the product allows it, and shown as weaker than an SSH key; SSH access stays by key only.
- The core never sends shell; only an action name and typed parameters. The list of permitted actions lives on the target (ADR 0008).
- **For collection too, the core sends only the name of a collection and its typed parameters, never a command, an argument list or a script. The executor's local policy maps each collection name to what it runs (a command as an argument list, a file to read, a field to extract). A request naming a collection the policy does not know is refused. "Run a command" in ADR 0011 means running the command the local policy associates with a named collection** (ADR 0017, added 10 Dec 2026).
- The executor runs under a dedicated unprivileged account; each privilege is an explicit grant (ADR 0008).
- A generated local policy file lists named capabilities; the user never edits it by hand (ADR 0008).
- Three postures: observation only (default), actions with local consent, delegated management (ADR 0008).
- Every action logged twice; the target log rotates (ADR 0008).
- A reference Rust executor and, if U3 holds, a minimal shell executor (ADR 0011).
- Module-to-service traffic in clear is shown, not hidden or forbidden (ADR 0011).

### 5.1 Session and framing

**Proposed shape.** Over SSH, the core opens a session; the target's `authorized_keys` line forces the executor:

```
command="/usr/lib/portulan/executor",restrict ssh-ed25519 AAAA… portulan-core
```

Research found that OpenWrt's Dropbear supports `command=` and `restrict` but not `from=`, and that a line with an unsupported option disables the key (factual-open-questions U4, from source, no live test; the review re-read Dropbear master `svr-authpubkeyoptions.c` and found the same). **Until U4 is settled live** (it is still Unverified in `docs/open-questions.md`), the proposal is: the enrolment command should not emit `from=` for Dropbear targets. This is a proposal conditional on U4, not a rule.

Messages are **newline-delimited JSON** on the session's stdin and stdout: one JSON object per line, no line breaks inside. Every message has:

```json
{ "v": "0.1", "id": "c-0001", "type": "hello", "body": {} }
```

Session start, executor side:

```json
{ "v": "0.1", "id": "e-0001", "type": "hello", "body": {
  "executor": { "name": "portulan-executor-sh", "version": "0.1.0", "implementation": "posix-sh" },
  "contract_versions": ["0.1"],
  "levels": ["base"],
  "posture": "observation_only",
  "policy": { "digest": "sha256:41ab…", "generated_at": "2026-12-09T08:00:00Z" },
  "platform": { "os": "linux", "arch": "mipsel" }
} }
```

The core answers with the version it chooses, or closes the session with an error if none matches.

**Questions.**

- **C5.1 Framing.**
  - (a) Newline-delimited JSON (one object per line). Trivial to produce with `printf` and to read with `read -r`; JSON escaping of newlines is mandatory.
  - (b) Length-prefixed JSON frames. Robust for large payloads; awkward in shell.
  - (c) One request per SSH session (the request passed as the forced command's input, the answer on stdout, then exit). Simplest of all for shell; one SSH handshake per collection.
  - *Suggested default: (a)*, with (c) allowed as a degenerate case for the base level (one `hello`, one request, one answer). Whether a POSIX shell can emit valid JSON escaping is exactly U3.
  - Prototype facts (10 Dec 2026): a POSIX sh + awk executor emitted correctly escaped JSON for arbitrary bytes (all 255 non-NUL bytes, invalid UTF-8, NUL, control characters) and read newline-delimited JSON with `read -r`, on BusyBox ash and dash, in containers. But in stream mode `read -r` buffers a whole line: a 1.5 MB line was read fully before being refused, and a multi-gigabyte line would exhaust memory. Plain POSIX sh has no bounded line read. Option (c) (`--once` in the prototype, bounded by `head -c`) was the only bounded form, tested with 3 MB of input. So under (a) a shell executor needs an OS memory limit on its account (not tested; ADR 0008 already relies on the OS bounding the executor). The suggested default is unchanged; the contract should state that a base-level executor may offer (c) only.
- **C5.2 Who opens the connection?** ADR 0011 makes SSH the reference transport but does not say which side connects.
  - (a) The core connects to the target (pull). Matches SSH host-key pinning and "the product gives the user the commands to add a key"; the target must accept inbound SSH.
  - (b) The executor connects to the core (push, outbound only, as some surveyed tools do, landscape §1, PatchMon). Works behind NAT; the core then becomes the SSH server and host key pinning is reversed.
  - Evidence added after review (complements §10–11): Komodo lets either side initiate (key-pair handshake); Beszel offers hub-initiated SSH or agent-initiated WebSocket, and in SSH mode "The hub does not verify the agent's SSH host key" (relevant to the risk of C5.25 (a)).
  - (c) (a) as reference, (b) allowed as another transport later.
  - *Suggested default: (c)*.
- **C5.3 Maximum message size.** Small routers have little memory. (a) A contract-wide cap (e.g. 1 MiB per message) with a typed `too_large` error; (b) declared per executor in `hello`. *Suggested default: (b)* with a contract minimum every executor must accept.
  - Prototype facts (10 Dec 2026): a 64 KiB request cap was implemented and refused larger requests with `protocol.too_large`. Responses are a separate matter: the prototype capped a command's output at `limits.max_output_bytes` (default 64 KiB) and marked the answer `truncated: true`, a field the contract does not have yet (C5.33).

### 5.2 Collections: what the core actually sends

This was the most important open point of the executor protocol, because two ADR lines pulled in different directions:

- ADR 0011: the base level must "run a described collection (run a command, read a file, extract a field)".
- ADR 0008: "The core never sends shell. It sends only an action name and typed parameters", and "the list of permitted actions lives on the target".

If the core sent `{"run": "cat /proc/meminfo"}`, it would be sending shell in all but name.

**Settled (ADR 0017, 9 December 2026).** The core sends only the name of a collection and its typed parameters; the target's local policy holds what it runs; an unknown name is refused. This is option (b) of C5.4 below. What stays **proposed** in this section is the message shape (`collect` / `collected`), the step vocabulary and the argv rule.

**Proposed shape.** The **description** of each collection is installed on the target, inside the generated local policy, when the module is enabled for that target (how it gets there is still open: C5.5, C5.31). At run time the core sends only the collection **name** and typed parameters, exactly as for an action. The prototype implemented this shape (`collect` with `collection` and `params`, steps `run` and `read_file`, extractors `whole`, `line`, `field`, `key_value`) and passed its suite on five container images:

```json
{ "v": "0.1", "id": "c-0042", "type": "collect", "body": { "collection": "example.linux-hwmon/hwmon_temperatures", "params": {} } }
```

The executor looks the name up in its policy, runs the described steps, and answers:

```json
{ "v": "0.1", "id": "e-0042", "type": "collected", "re": "c-0042", "body": {
  "items": [
    { "path": "/sys/class/hwmon/hwmon0/temp1_input", "value": "47500" },
    { "path": "/sys/class/hwmon/hwmon1/temp1_input", "value": "38000" }
  ],
  "started_at": "2026-12-09T08:30:00Z",
  "duration_ms": 12
} }
```

Prototype fact (10 Dec 2026): a shell executor on BusyBox cannot fill `duration_ms` (BusyBox `date` has no sub-second field; the prototype returns `null`). Under C2.32, `duration_ms` is therefore a field an executor may not provide. The prototype also needed fields this example lacks: the exit code of a `run` step, whether output was truncated, and whether a timeout fired (C5.33).

A command step in the policy is an **argv array**, never a shell string, and parameters are substituted only into declared argv slots after validation against their type:

```json
{ "name": "example.disk/df", "steps": [ { "run": ["df", "-P", "-k"] }, { "extract": { "kind": "field", "separator": "whitespace", "skip_lines": 1 } } ] }
```

**Questions.**

- **C5.4 What does the core send for a collection?**
  - (a) The full description each time (argv, path, extraction); the executor checks it against an allow-list in the policy. Flexible; the core sends something very close to shell, and a compromised core sends anything the allow-list's patterns allow.
  - (b) Only a name and typed params; descriptions live in the generated policy on the target (above). Consistent with ADR 0008; adding or changing a collection means regenerating the policy on the target.
  - (c) (b) for commands, (a) for file reads restricted to allow-listed path globs. Fewer policy regenerations for the common case; two mechanisms.
  - *Suggested default: (b)*. It makes collections and actions the same mechanism, which simplifies the bench and the shell executor. Its cost is C5.5.
  - **Answered by ADR 0017** (the maintainer, 9 December 2026): **(b)**. "The core sends only the name of a collection and its typed parameters. It never sends a command, an argument list or a script." Options (a) and (c) are excluded (both send descriptions from the core). The cost named here, C5.5, is explicitly left open by ADR 0017.
- **C5.5 In posture "observation only", who installs a new collection in the policy?** With C5.4 (b), now ADR 0017, activating a collector module changes the target's policy. Still open: ADR 0017, Consequences, "How a module's collections reach the target's policy (installation, update, signature) is still open".
  - (a) Always a command the user pastes on the target, even for read-only collections. Safest; tedious for each new module.
  - (b) Read-only collections (file reads and commands the module marks read-only) may be pushed by the core in every posture; actions never. Comfortable; the core can then make the executor read any readable file, bounded only by the OS account.
  - (c) The user pastes a command once per target that allows a *class* of read-only collections (e.g. file reads under `/sys` and `/proc`), within which the core may push.
  - *Suggested default: (a)* for the first version, as the ADR 0008 default posture is the safest one; revisit after the first collectors are used. The maintainer must weigh "limpid UX" (ADR 0008) here.
  - Consequence to weigh (review): with C5.4 (b) and C5.5 (a), every **module version update** that changes a collection would also need a pasted command on every target. See C5.31. `collectors-v1.md` K21–K22 ask how this applies to appliances reached by API, where there is no target-side policy file.
  - **Answered by ADR 0025** (10 December 2026): "in the first version, the interface gives the user a command to paste on the target at each module installation or update. The user sees what changes before running it." This is option (a), for the first version. Signature of what is delivered is not addressed (C5.18).
- **C5.6 Where is extraction done?** ADR 0011 lists "extract a field" in the base level.
  - (a) On the executor, with the C3.7 extractors. Less data sent; the shell executor must implement them.
  - (b) The executor returns raw content; the core extracts. Simplest executor; contradicts the ADR 0011 wording and sends more untrusted text to the core.
  - (c) The base level implements only the minimal extractors (`whole`, `line`, `field`, `key_value`); higher extraction (JSON pointer, regex) runs on the core.
  - *Suggested default: (c)*, which keeps ADR 0011's wording while staying shell-friendly.
  - Prototype fact (10 Dec 2026): option (c)'s minimal extractors (`whole`, `line`, `field`, `key_value`) were implemented in POSIX sh + awk and passed on BusyBox ash and dash. ADR 0017 lists "a field to extract" among what the policy maps a collection to, which fits (a) and (c). The prototype's text rules are visible in the data and must be written in the contract whichever option is chosen: `whole` always ends with a newline (a final line without one gains it); `line`, `field` and `key_value` return values without a newline; NUL becomes U+0001; each invalid UTF-8 byte becomes one U+FFFD (not one per maximal subpart).
  - **Answered by ADR 0025** (10 December 2026): "four minimal extractors on the executor (whole output, line, field, key=value); everything else is extracted by the core. The text rules (line endings, invalid bytes) are written in the contract." This is option (c). The ADR does not say that the text rules are the prototype's.
- **C5.7 HTTP API collections are not in the base level.** ADR 0014's first collectors include OPNsense and Proxmox VE, which are normally read through their HTTP APIs, but the base level lists only "run a command, read a file, extract a field". See C5.8. **Answered by ADR 0023 and ADR 0025** (10 December 2026): `http` is one of the independent capabilities an executor declares (ADR 0025), and "An 'http' executor runs next to the core" (ADR 0023).

### 5.3 Where API-pulled collections run, and their credentials

ADR 0011: "Pulling remotely (from an API or otherwise) must also be possible." ADR 0002: the core holds the vault (SSH keys and API tokens). ADR 0002 also: the core contains no service-specific code.

**Questions.**

- **C5.8 Who performs an HTTP API pull?**
  - (a) A **generic HTTP step** in the contract (`http_get` with URL template, headers from the vault, JSON pointer extraction), executed by the **core** itself. Not service-specific code, so compatible with ADR 0002; makes the core reach out to devices, and puts credentials and parsing of untrusted responses in the core process.
  - (b) An **executor next to the core** (on the same host, under its own unprivileged account) runs HTTP steps; the core passes the credential per request. Keeps the core small; a "local executor" is one more component; credentials cross a process boundary.
  - (c) An executor **on the device itself** reads the local API on `localhost` (ADR 0011: "when possible, the executor runs on the same machine as the service"). Keeps credentials and traffic local; needs an executor on FreeBSD (OPNsense) and on the hypervisor; some appliances will not allow it.
  - (d) Higher capability level `http` that any executor may offer; the module requires it; the user picks which executor (on device or next to the core) runs it.
  - *Suggested default: (d)*, with the executor next to the core as the usual choice for appliances. This blocks the first collectors (ADR 0014); it should be settled first.
  - Note (10 Dec 2026). ADR 0017 does not answer this question, but bears on it: under (b), (c) and (d) the request URL, method and extraction live in an executor's local policy, and the core sends a collection name, as ADR 0017 requires. Under (a) the core performs the HTTP request itself; no executor and no local policy exist, so ADR 0017's "the target's policy holds the command" has nothing to apply to. (a) is not excluded by ADR 0017's wording (which governs what the core sends to an executor), but it gives up the policy bound; flagged for the maintainer. ADR 0018 adds a backup-server collector (Proxmox Backup Server) and a NAS collector (OpenMediaVault), which are also usually read through HTTP APIs (general knowledge, **UNVERIFIED**), so this question now covers four of the six first targets.
  - **Answered by ADR 0023** (10 December 2026): "An 'http' executor runs next to the core, with its own local policy, and performs HTTP API collections." "An executor on the device itself remains possible." This is option (b), with (c) left possible; option (a), the core making the requests itself, is excluded ("If the core made these requests itself, no such policy would apply"). The sentence above that OpenMediaVault is usually read through an HTTP API is **overtaken by ADR 0026**: it is "read by an executor on the NAS over SSH" and "Its RPC API is not used".
- **C5.9 How does a credential reach the executor?**
  - (a) Sent by the core inside each request, never stored on the executor. The vault stays the only store (ADR 0002); the credential crosses the wire every time (encrypted by SSH).
  - (b) Stored on the executor's side at enrolment, referenced by name. Fewer transfers; a second credential store outside the vault.
  - *Suggested default: (a)*, as ADR 0002 places the vault in the core.
  - **Answered by ADR 0023** (10 December 2026): "The credential reaches it from the vault with each request." This is option (a).
- **C5.10 Showing "in clear".** ADR 0011 requires the product to show when module-to-service traffic is in clear. (a) The manifest declares it (`in_clear` in `touches.network`) and the executor reports the actual scheme used per request; (b) manifest only. *Suggested default: (a)*: declared and observed, which is itself a drift the product can show.
- **C5.11 TLS to devices with self-signed certificates.** (a) Pin the certificate fingerprint at enrolment, like the SSH host key; (b) accept any certificate and show "unverified"; (c) the user chooses per target. *Suggested default: (a)*, consistent with ADR 0011's SSH pinning. **Answered by ADR 0029** (10 December 2026): "Pinning at enrolment: the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert." This is option (a). How the fingerprint is printed on an appliance where no command is pasted is not said.

### 5.4 Capability levels

**Proposed shape.**

| Level | Contains | Required |
|---|---|---|
| `base` | `hello`, `collect` with `read_file` and `run` steps, minimal extractors, policy enforcement, refusals, target-side log with rotation | yes (ADR 0011) |
| `scripts` | run a module-supplied script by name, pinned by digest in the policy | no |
| `http` | HTTP steps (C5.8) | no |
| `actions` | `act` requests with typed params | no |
| `streams` | long-lived listening (syslog, traps, MQTT), pushed events | no |

**Questions.**

- **C5.12 Ordered levels or independent capabilities?** ADR 0011 says "capability levels" and calls the higher ones "optional".
  - (a) Ordered levels (each includes the previous). Simple to display; forces an executor that only listens to streams to also implement actions.
  - (b) A mandatory base plus independent named capabilities (`scripts`, `http`, `actions`, `streams`). Precise; "level" becomes a misnomer above base.
  - *Suggested default: (b)*, keeping the word "level" for base vs extended. The maintainer should confirm the wording against ADR 0011. ⚠ ADR 0011 says "Executors declare capability levels" (§3 Settled, verbatim); (b) reads "levels" as independent capabilities above base, which may change the ADR's meaning rather than read it; (a) is the literal reading.
  - **Answered by ADR 0025** (10 December 2026): "a mandatory base (named collection, file read, simple extraction), then independent capabilities (scripts, actions, streams, http), each declared by the executor. This clarifies the 'capability levels' of ADR 0011." This is option (b).
- **C5.13 Scripts and "the core never sends shell".** A module script is code from the module, copied to the target. (a) Scripts are installed with the policy (pasted command), pinned by digest, and called by name like a collection; (b) scripts are sent with each request. *Suggested default: (a)*; (b) contradicts ADR 0008.
  - Partly answered by ADR 0017 (10 Dec 2026): for collections, the core "never sends a command, an argument list or a script", so (b) is excluded for collections, and ADR 0008 already excludes it for actions. How a script reaches the target remains open with C5.5.

### 5.5 Actions, refusals, results

**Proposed shape.**

```json
{ "v": "0.1", "id": "c-0100", "type": "act", "body": {
  "action": "example.backup-server/datastore.garbage_collect",
  "params": { "datastore": "store1" },
  "request": "<action-request uuid>",
  "requested_by": "user:alice"
} }
```

Refusal:

```json
{ "v": "0.1", "id": "e-0100", "type": "refused", "re": "c-0100", "body": {
  "code": "policy.action_not_permitted",
  "message": "Action not in the local policy."
} }
```

Proposed refusal codes (closed list, checked by the bench):

| Code | When |
|---|---|
| `policy.action_not_permitted` | action or collection name absent from the policy |
| `policy.param_invalid` | a parameter fails its type or pattern |
| `policy.posture` | the posture forbids this kind of request (e.g. `act` in observation only) |
| `protocol.unsupported_version` | no common contract version |
| `protocol.unsupported_capability` | request needs a capability the executor lacks |
| `protocol.malformed` | message is not valid |
| `protocol.too_large` | over the declared size |
| `executor.busy` | concurrency limit reached |

Prototype facts (10 Dec 2026): the prototype used `policy.action_not_permitted`, `policy.param_invalid`, `protocol.malformed`, `protocol.too_large`, `protocol.unsupported_version` and `protocol.unsupported_capability` as listed. It found no code for "the local policy is missing, unreadable or invalid" and invented `executor.policy_unavailable` and `executor.policy_invalid` (with an `error` message type, distinct from `refused`). It refused fail-closed: with no valid policy, `hello` still answers and every `collect` gets that error. Refusal messages were constants; the only request data echoed was the `id`, restricted to `[A-Za-z0-9._:/-]` and 64 bytes. See C5.33.

Result:

```json
{ "v": "0.1", "id": "e-0101", "type": "acted", "re": "c-0100", "body": { "status": "succeeded", "exit_code": 0, "output": { "value": "…", "untrusted": true } } }
```

**Questions.**

- **C5.14 Long-running actions.** (a) The executor answers `accepted` at once and sends `progress` / `acted` later on the same session; (b) the core polls with a `status` request; (c) synchronous only, with a timeout. *Suggested default: (a)*, matching SSE progress on the API side.
- **C5.15 Who is `requested_by`?** (a) The core sends the user identity, logged on the target; (b) not sent. *Suggested default: (a)*, so both logs (ADR 0008) say who asked; it is informative only, the target cannot verify it.
- **C5.16 Dry run.** ADR 0007 wants a readable plan before execution. (a) Every action may declare a `dry_run` mode in its manifest; (b) plans are built only in the core from the action description. *Suggested default: (b)* for the first contract; dry-run support is device-specific.

### 5.6 The generated local policy

**Proposed shape.** One JSON file, generated by the core, written on the target by a command the user pastes (postures 1 and 2) or by the core (posture 3). Owned by root, readable by the executor account, **not writable** by it except in posture 3. ⚠ "Writable in posture 3" is C5.19 option (a); the suggested default of C5.19 is (b), a second privileged key, under which the file would stay non-writable by the executor account. See C5.30.

```json
{
  "policy_version": "0.1",
  "generated_at": "2026-12-09T08:00:00Z",
  "generated_for": { "target": "<uuid>", "core": "sha256:<core key fingerprint>" },
  "posture": "observation_only",
  "capabilities": [
    {
      "name": "example.linux-hwmon/hwmon_temperatures",
      "kind": "collect",
      "module": "sha256:9f2c…",
      "steps": [{ "read_file": "/sys/class/hwmon/hwmon*/temp*_input", "glob": true }, { "extract": { "kind": "whole" } }]
    }
  ],
  "grants": [],
  "log": { "path": "/var/log/portulan/executor.log", "max_bytes": 65536, "keep": 2 }
}
```

`grants` lists OS privileges the policy relies on (e.g. a sudo rule for one argv), so the user sees them, and so the pasted command can install them.

**Questions.**

- **C5.17 How are privileges granted?** ADR 0008: "each privilege is an explicit grant". Mechanisms differ per OS.
  - (a) sudo rules (one argv per rule) on Linux; doas on BSD; nothing on systems without either. Common; sudo is not present on OpenWrt by default (general knowledge, unverified).
  - (b) Group membership and file ACLs only (e.g. add the account to a group that can read a log). No privilege escalation tool; limited.
  - (c) A small privileged helper owned by the executor implementation, invoked per capability. Portable; a second binary to trust.
  - (d) The contract names the grant abstractly (`read:/var/log/x`, `run-as-root:[argv]`) and each executor implementation maps it to its OS.
  - *Suggested default: (d)*, with (a) and (b) as the Linux reference mapping.
  - **Partly answered by ADR 0026 and ADR 0027** (10 December 2026), for reads on Linux only: "Reads that need root (SMART, SnapRAID status) go through sudo rules limited to exact commands" (ADR 0027; ADR 0026 names `smartctl` and `snapraid` for OpenMediaVault). The abstract grant naming of (d), other operating systems and grants for actions stay open.
- **C5.18 Policy integrity.** (a) File permissions only (root-owned, read-only for the executor); (b) also signed by the core key, the executor refusing a policy whose signature fails. *Suggested default: (a)*: a signature does not help if root on the target is compromised, and a signature checker in shell is hard (U3). In posture 3 the question returns; see C5.19.
  - Prototype fact (10 Dec 2026): only a digest of the policy was done (`sha256sum` in `hello`, when present); signature checking in shell was not tried, so the prototype gives no evidence on (b). ADR 0017 lists "signature" among the still-open ways a module's collections reach the target's policy.
- **C5.19 Delegated management (posture 3): how does the core change the policy?** (a) A `policy_update` message; the executor account has write access to the policy file and the grants mechanism; (b) the core uses a second, privileged SSH key just for policy updates. *Suggested default: (b)*: the everyday key stays unprivileged even in posture 3.
- **C5.20 Is the posture global per machine or per capability?** ADR 0008: "each machine is in one of three postures". (a) Per machine, as written; (b) per capability. *Suggested default: (a)*.
- **C5.21 Policy format.** (a) JSON (same parser as messages); (b) a line-based format easy to grep in shell. *Suggested default: (a)*, unless U3 shows a shell executor cannot parse JSON policies; this is a large part of U3. (Review note: this depends on the U3 prototype; it is a task before it is a decision.)
  - Prototype fact (10 Dec 2026), which settles the factual condition above for container images: a JSON policy was parsed strictly in POSIX sh by about 70 lines of awk, with no `jq`, on BusyBox ash/awk and dash/mawk. Whether a line-based format would be simpler was not measured. The format must fix what the prototype had to restrict: object keys in `[A-Za-z0-9_-]+`; no control characters in decoded policy values (a `printf` format needs `"%s\\n"`, not a JSON newline); no `\uXXXX` escapes above ASCII. The suggested default (a) stands, with those rules.
  - **Answered by ADR 0025** (10 December 2026): manifests and policies can be written by hand in YAML or JSON; "What reaches a target is JSON", so "a target never needs a YAML parser". On the target this is option (a).

### 5.7 Logging on both sides

**Proposed shape.** The target log is JSON lines, one per request (collections and actions), with request id, capability name, parameters, outcome, and duration. Rotation: at most `keep` files of `max_bytes` each, defaults small (e.g. 2 × 64 KiB). The core keeps its log in PostgreSQL. The bench can compare both by request id.

```json
{"at":"2026-12-09T08:30:00Z","id":"c-0100","capability":"example.backup-server/datastore.garbage_collect","params":{"datastore":"store1"},"outcome":"refused","code":"policy.posture"}
```

**Questions.**

- **C5.22 What is logged on the target?** ADR 0008 says "every action". (a) Actions and refusals only; (b) actions, refusals and collections. *Suggested default: (a)* on small devices, (b) configurable: collections every minute would rotate the action history away within hours. **⚠ (a) reads ADR 0008 ("Every action is logged twice: in the core and on the target") as excluding collections; whether a collection is an "action" is the maintainer's reading to make (CF-11). If he reads collections as actions, (a) narrows ADR 0008 and would need a superseding ADR; (b) is the option that logs everything on both sides.**
- **C5.23 Log location on devices with volatile storage.** On OpenWrt `/var/log` is usually in RAM (general knowledge, unverified), so the log is lost at reboot. (a) Accept volatility, document it, and rely on the core log; (b) write to flash with a tiny cap (flash wear); (c) the executor ships its log to the core on each session, and the core keeps a copy marked "target-reported". *Suggested default: (c)* combined with (a). **⚠ (a) narrows ADR 0008 ("Every action is logged twice: in the core and on the target") — accepting loss of the target-side log at reboot and sysupgrade would need a superseding ADR, or at least an explicit reading the maintainer accepts. (c) keeps a copy in the core, not on the target. (b) is the option that keeps a persistent target-side log as ADR 0008 states.** `collectors-v1.md` §4.5 assumes this suggested default.
- **C5.24 Log integrity.** (a) Plain JSON lines; (b) hash-chained entries so tampering is detectable. *Suggested default: (a)* for the base level, (b) optional.

### 5.8 Enrolment and host-key pinning

**Proposed shape.**

1. The user adds a target in the UI. The core generates an SSH key pair for it in the vault.
2. The UI shows one command to paste on the target. It creates the account, installs the executor (or checks it is present), writes the policy, installs the `authorized_keys` line, and **prints the target's SSH host key fingerprint**.
3. The user pastes the printed fingerprint (or confirms it matches) in the UI. The core pins it.
4. The core connects, checks the pinned fingerprint, exchanges `hello`, and shows the executor's name, version and levels (ADR 0011).

**Questions.**

- **C5.25 How is the host key fingerprint confirmed?**
  - (a) Trust on first use; shown to the user afterwards. Easy; a man-in-the-middle at enrolment goes unnoticed.
  - (b) The pasted command prints it; the user copies it back into the UI (above). Verified; one more copy step.
  - (c) The pasted command prints a short code that the UI compares automatically on first connection.
  - *Suggested default: (b)*, close to ADR 0011's "pinned at enrolment and shown to the user"; the floor of skill (paste a command) still holds. Same question as `collectors-v1.md` K14 (b) (TLS pins) and C5.11. (⚠ Second pass: the option of K14 that mirrors this one is K14 (a); K14 (b) is pin on first use.)
  - **Answered by ADR 0029** (10 December 2026): "the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert." This is option (b); trust on first use (a) is excluded.
- **C5.26 One key per target or one per core?** (a) Per target: a leak exposes one target; more keys to rotate. (b) One per core: simpler; one leak exposes everything. *Suggested default: (a)*.
- **C5.27 Key rotation.** Research says Dropbear cannot use OpenSSH certificates (factual-open-questions U5). (a) Rotation by a contract action `executor.rotate_key` that replaces the `authorized_keys` line, permitted by the policy in every posture; (b) rotation only by a re-pasted command; (c) no rotation in the first version. *Suggested default: (a)* with the new key confirmed by a successful login before the old one is removed. ADR 0008 says "ideally", so (c) does not contradict it. **⚠ (a) is in tension with ADR 0008 — would need a superseding ADR or an explicit reading by the maintainer:** it is a write on the target (replacing an `authorized_keys` line) performed by the core "in every posture", including observation only, without local consent, whereas ADR 0008 makes observation only the default and says widening is "always a visible, deliberate act on the target, except in delegated management". Key rotation is arguably not a widening, but it is a write without local consent (review D4). **(b) and (c) comply with ADR 0008 as written.** For PVE API tokens a native expiry exists (`collectors-v1.md` §3.5, K26).
- **C5.28 Does enrolment need root?** Creating an account and installing grants does. (a) The pasted command runs with sudo/root once, and the executor never does; (b) a rootless mode where the user's own account runs the executor. *Suggested default: (a)*, which is what ADR 0008's "the OS bounds the executor" implies.

### 5.9 The base level in plain shell (U3, unverified)

**Settled.** A shell executor is planned "provided a shell-only executor proves feasible (open question U3)" (ADR 0011).

**Proposed shape.** Every base-level element is chosen so that POSIX `sh` plus `cat`, `sed`, `grep`, `awk` could implement it:

- framing: one JSON object per line (C5.1);
- dispatch: by capability name, found in the policy;
- steps: `read_file` (with glob), `run` (argv only), extractors `whole`, `line`, `field`, `key_value`;
- output: values as JSON strings, escaped (the hard part);
- policy parsing: the hard part if the policy is JSON (C5.21).

**This is unverified.** The draft makes no claim that it works. Two specific risks for the maintainer: (1) correct JSON string escaping of arbitrary bytes (control characters, invalid UTF-8) in POSIX sh; (2) parsing a JSON policy without `jq`. A prototype against the bench is what settles U3 (open-questions.md).

**Prototype result (added 10 Dec 2026).** A throwaway prototype (`prototypes/shell-executor/`) answered both risks in containers: escaping of arbitrary bytes and strict JSON parsing worked on BusyBox ash (BusyBox awk), dash (mawk) and an OpenWrt 23.05.5 x86-64 rootfs, with and without `jq` or `jsonfilter`; every test passed and every response line was checked by an independent strict parser. Its own verdict is "**feasible with conditions**":

1. a byte-correct `awk` is mandatory; shell alone is not enough, and `jq` or `jsonfilter` do not replace it (weaker validators, C1.5);
2. input is bounded only in one-request-per-session mode, or by an OS limit on the account (C5.1);
3. command timeouts depend on `timeout(1)`, absent from the OpenWrt 23.05.5 rootfs used, and where present it kills only the direct child (C5.34);
4. nothing ran on real small-CPU hardware or over a real Dropbear session; one request cost about 30 ms on x86 (dozens of forks), and the cost on a router is unmeasured.

Not implemented: actions, scripts, HTTP, streams, signatures, grants, size negotiation. U3 stays **Unverified** in `docs/open-questions.md` until the maintainer reviews this evidence; condition 4 is the part no container can settle.

**Questions.**

- **C5.29 If U3 fails on JSON parsing, what gives?**
  - (a) Keep JSON everywhere; the minimal executor needs `jq` or a tiny compiled helper (no longer "plain shell").
  - (b) The policy is pre-compiled by the core into a shell-friendly form (one line per capability) alongside the JSON; messages stay JSON.
  - (c) Drop the shell executor (ADR 0011 says the maintainer then decides again).
  - *Suggested default:* none until the prototype exists; (b) is the fallback worth prototyping. (Review note: a task, the U3 prototype, comes before this decision. Same question as `collectors-v1.md` K5.)
  - Update (10 Dec 2026): the prototype now exists and did **not** fail on JSON parsing (§5.9): JSON stays parseable with `sh` + `awk`, without `jq` or a compiled helper. So the premise of this question did not occur in containers; (a) and (b) are not needed for parsing. The question stays open only for the conditions the prototype could not test (real hardware speed and memory, Dropbear), which `collectors-v1.md` K5 carries.

#### Questions added after the review (9 Dec 2026)

- **C5.30 Who writes the policy file in posture 3?** §5.6 says the file is "not writable by [the executor] except in posture 3", which is C5.19 option (a); C5.19's suggested default is (b), a second privileged key. Both shapes are listed; the choice is C5.19, and §5.6 must follow whichever is chosen.
- **C5.31 Does a module version update re-trigger the pasted command?** (From `collectors-v1.md` KF-10.) With C5.4 (b) and C5.5 (a), a module update that changes a collection changes the target policy. (a) Yes, every changed collection needs a pasted command on every target; (b) only updates that widen `touches` need one, updates that keep or narrow it are pushed; (c) module updates never change an activated policy until the user re-enrols. ADR 0004 makes auto-update opt-in and off by default; ADR 0008 makes widening a deliberate act on the target. **Answered by ADR 0025** (10 December 2026): in the first version the user pastes a command "at each module installation or update" and "sees what changes before running it". This is option (a) for the first version; the ADR does not distinguish updates that narrow what a module touches.
- **C5.32 Who stamps the time of an observation?** (From CF-23, previously "not numbered".) No ADR covers clock skew between targets and the core. (a) The executor stamps; the core also records receipt time; (b) the core stamps on receipt only; (c) the executor stamps and the core flags a skew above a threshold. CF-23 sketched (a); recorded here as an option, not a decision. Prototype fact (10 Dec 2026): BusyBox `date -u` gives whole seconds only, so an executor-side stamp on such targets has one-second resolution.

#### Questions added on 10 December 2026 (from the prototype)

- **C5.33 Error codes and `run`-step result fields the contract lacks.** The prototype had to invent: an `error` message type with codes `executor.policy_unavailable` (policy missing, unreadable, not JSON, wrong version) and `executor.policy_invalid` (a capability whose description is unsafe), and, in `collected`, `exit_code`, `truncated` and a timeout outcome.
  - (a) Add them to the contract as the prototype named them: an `error` type distinct from `refused` (a refusal is the policy's decision; an error is the executor unable to apply a policy), and `exit_code`, `truncated`, `timed_out` per `run` step.
  - (b) Fold everything into `refused` with new codes, and put the three fields in a free `detail` object.
  - (c) Leave them executor-specific.
  - *Suggested default: (a)*: the core must tell "the target said no" from "the target cannot apply any policy", because they map to different states (C2.52), and (c) would make the bench unable to check them.
- **C5.34 Command timeouts where `timeout(1)` is missing.** The prototype found no `timeout` in the OpenWrt 23.05.5 rootfs; without it a hanging command hangs the session (output volume stays capped). Where present, it kills only the direct child, and BusyBox reports exit 143 where coreutils reports 124. POSIX sh cannot kill a process group.
  - (a) The contract requires a per-step timeout of every executor; a base-level executor that cannot enforce one must say so in `hello`, and the core then ends the session itself after a deadline.
  - (b) The core always enforces the deadline by closing the session; executors may also enforce one.
  - (c) No timeout rule in the contract.
  - *Suggested default: (b)*: it holds whatever the target ships, and closing the SSH session is always in the core's hands. The `hello` flag of (a) is worth adding so the interface can say "this target cannot stop a hung command itself".

---

## 6. Versioning and evolution of the contract

**Settled.** The written specification is authoritative (ADR 0011). A decision is changed by a new ADR that supersedes the old one (ADR README).

**Proposed shape.**

- The contract has a version `MAJOR.MINOR.PATCH` (Semantic Versioning 2.0.0, open-source usage).
  - PATCH: wording fixes, no schema change.
  - MINOR: additions (new common measure, new optional field, new refusal code with a documented fallback).
  - MAJOR: removals or changes of meaning.
- While MAJOR is 0, MINOR changes may break (SemVer rule), and every 0.x is treated as incompatible with the others.
- API routes carry the major version (`/api/v1/`).
- Each manifest states the contract range it supports (`"contract": ">=0.1 <0.2"`); the core refuses to activate a module outside its range and says why.
- Each executor states its versions in `hello`; the core picks the highest common one.
- The **schemas are published** with each contract release, and each release has a changelog that says which ADR or question it implements.
- Common types are versioned with the contract; module-own types with the module.
- Deprecation: a field is marked deprecated in one MINOR release and removed no earlier than the next MAJOR.

**Questions.**

- **C6.1 One version for the whole contract, or one per part?**
  - (a) One version for data model, manifest, API and executor protocol. Simple to talk about; an executor-protocol change bumps the API version.
  - (b) Separate versions per part (data model, manifest, API, executor protocol). Precise; four version numbers to combine and test.
  - (c) One contract version, with each part declaring the minimum contract version it changed in.
  - *Suggested default: (a)* while in 0.x, then (b) once 1.0 exists and the parts move at different speeds.
- **C6.2 Where does the contract live?** (a) A `spec/` (or `contract/`) folder in this repository with Markdown text plus schemas (ADR 0013 "one repository"); (b) a separate repository. *Suggested default: (a)*, as ADR 0013 asks for one repository with a folder per component.
- **C6.3 How long are old versions supported?** (a) The core supports the current MAJOR and the previous one; (b) only the current; (c) none promised until 1.0. *Suggested default: (c)*, stated plainly.
- **C6.4 What does it take to reach 1.0?** (a) The three ADR 0014 collectors, the shell executor question (U3) settled, and the bench passing on all reference topologies; (b) the maintainer's call, no criterion; (c) (added after review) as (a), but the bench passing on the reference topologies for which modules exist, the others listed as not yet covered. *Suggested default: (a)* as a written criterion the maintainer can change. ⚠ Review note: as framed, (a) is unattainable for v1-era work, since C7.5 says "all-UniFi" and "closed brand" need modules nobody has written.
  - Note (10 Dec 2026): "the three ADR 0014 collectors" in (a) is out of date. ADR 0018 adds a backup-server collector and a NAS / NFS collector, with first targets Proxmox Backup Server, OPNsense, OpenMediaVault including SnapRAID, and NFS, so that the first version detects all four drifts of ADR 0002. ADR 0018 settles what the first usable version contains, not what "1.0" of the contract requires; this question stays open.
- **C6.5 Who may add a common type?** (a) Only a contract release (the maintainer); (b) a module may propose one, promoted later. *Suggested default: (a)*, with promotion of a widely used own type as the usual path. **Partly overtaken by ADR 0030** (10 December 2026): "if someone writes a module that brings a new fact tomorrow, the core must not have to be recompiled"; see the note on C3.12 for what stays open about common types.
- **C6.6 Proposed shape vs suggested default on versioning.** (Added after review.) §0 says each part has "its own published schema and version"; C6.1 suggests (a), one version for everything in 0.x. Which does §0 describe? (a) §0 is rewritten to one version in 0.x; (b) §0 stands and C6.1 (b) applies from the start. This only aligns the text; the choice itself is C6.1.

---

## 7. Conformance and the test bench

**Settled.**

- A test bench examines an executor from the outside; it certifies executors and modules; it tests refusals (ADR 0011).
- A bench of reference topologies holds at least: a flat network behind an ISP box; a firewall with VLANs; two sites linked by a tunnel; no hypervisor; an all-UniFi network; a managed network of a closed brand. The list can grow (ADR 0006).
- Every feature is checked against the reference topologies (ADR 0006, Consequences).
- Reference topologies for the bench are no-code modules (ADR 0004).
- Acceptance cases: the four drifts of ADR 0002.
- The first usable version detects all four drifts (ADR 0018, added 10 Dec 2026), so the four acceptance fixtures of §7.3 are first-version work, not later work.

**Proposed shape.** Three benches, all black-box.

**7.1 Executor bench.** The bench plays the core and talks to the executor through its transport. It checks:

| Area | Checks |
|---|---|
| Handshake | valid `hello`; refuses an unsupported version with `protocol.unsupported_version`; reports levels honestly (each declared level is then exercised) |
| Base collection | `read_file` (plain and glob), `run` (argv), each required extractor; exact outputs against fixture files |
| Refusals | unknown capability → `policy.action_not_permitted`; bad parameter → `policy.param_invalid`; `act` in observation posture → `policy.posture`; malformed JSON → `protocol.malformed`; oversize → `protocol.too_large` |
| Injection | parameters containing `;`, `$(…)`, backticks, quotes, newlines, `../` are passed as data or refused, never interpreted |
| Policy boundary | a capability absent from the policy is refused even when the core sends a perfectly valid request for it |
| Logging | every action and refusal appears in the target log with the request id; the log never exceeds `max_bytes × keep` after N requests |
| Robustness | survives a dropped session mid-request; no partial policy left after a failed enrolment |

The bench runs the executor as an unprivileged account in a container or VM fixture, which also checks that the base level needs no privilege.

**7.2 Module bench.** It checks:

- the manifest validates against the schema of its declared contract version;
- the module does nothing outside `touches`: the bench runs the module's collections and actions through a recording executor against a fixture target and compares every file read, argv run and network destination with the manifest;
- every declared measure, state, fact and relationship it emits validates against its type;
- it names no other module (static check of the manifest and, for content modules, of their files);
- its datasets distinguish an unreachable fixture target from an empty one.

**7.3 Topology bench.** Each reference topology is a no-code module containing fixture data: the entities and observations each module would produce on that topology, the declarations a user would make, and the **expected result**: merged entities, relationships, coverage degrees, `unknown` hops and drift findings.

```json
{
  "topology": "flat-isp-box",
  "description": "One ISP box with no module, three hosts on one LAN, DHCP from the box.",
  "observations": [
    { "module": "fixture.host-collector", "target": "host-1", "facts": [{ "attribute": "gateway", "value": "192.0.2.1" }] }
  ],
  "expected": {
    "entities": [{ "match": { "identifiers": [{ "scheme": "ip_address", "value": "192.0.2.1" }] }, "coverage": "seen_from_outside", "roles": [] }],
    "findings": []
  }
}
```

(Changed 10 Dec 2026: the expected degree was `deduced`, which is not one of the four degrees of ADR 0006 and ADR 0019; see C2.24.)

The four ADR 0002 acceptance drifts each get a fixture whose `expected.findings` contains the drift.

**Questions.**

- **C7.1 Certification output.** (a) Pass/fail per level and per area, published as a JSON report the core can show next to the executor ("which executor runs on each target", ADR 0011); (b) a single pass/fail. *Suggested default: (a)*.
- **C7.2 Does the core refuse uncertified executors or modules?** (a) Refuse; (b) accept and show "not certified"; (c) accept silently. *Suggested default: (b)*: a third party may write an executor for hardware nobody else has (ADR 0011), and refusing it would lock them out.
- **C7.3 How is "does nothing outside `touches`" checked for code modules talking to the network?** The recording executor sees argv and files, but a module script could open sockets itself. (a) Run under a network namespace that logs and blocks undeclared destinations; (b) trust the declaration for network and check only files and commands; (c) forbid network access to scripts, allowing it only through `http` steps the executor performs. *Suggested default: (c)* for the first contract, since it makes the declaration checkable. Second pass (10 December 2026): for the script a module carries for the core, ADR 0030 bounds the engine with "no access to the system"; whether that script may ask for declared requests through an executor is open (O21). Scripts run on a target are not covered by ADR 0030.
- **C7.4 Topology fixtures: recorded or synthetic?** (a) Synthetic only, written by hand (ADR 0001: nothing in the shape of the maintainer's installation); (b) recorded from real devices, then anonymised and restated generically. *Suggested default: (a)*, with (b) allowed when the restatement is reviewed by the maintainer.
- **C7.5 Which topologies first?** ADR 0014's first collectors (OPNsense, Proxmox VE, OpenWrt) fit "a firewall with VLANs" and "no hypervisor" (OpenWrt alone). (a) Start with "flat network behind an ISP box", "firewall with VLANs", "no hypervisor"; (b) all six before any feature. *Suggested default: (a)*; "all-UniFi" and "closed brand" need modules nobody has written yet. Note (10 Dec 2026): with ADR 0018's added targets (Proxmox Backup Server, OpenMediaVault with SnapRAID, NFS), none of the six reference topologies names a backup server or a NAS. The drift fixtures of §7.3 need one; whether that is a seventh topology or an addition to an existing one is not settled (ADR 0006: "The list can grow").
- **C7.6 Who runs the bench?** (a) CI in this repository for shipped modules and reference executors, and a published command for third parties; (b) third parties only. *Suggested default: (a)*. The CI must follow ADR 0016's isolation rules.

---

## 8. Consolidated questions, in priority order

Priority rule: questions that block writing the first collectors of ADR 0014 (OPNsense, Proxmox VE, OpenWrt, hardware health, freshness) come first, then what blocks the API and front end, then what can wait for acting.

**Note (10 Dec 2026).** These tables are kept as written on 9 December, with rows answered since marked. ADR 0018 adds Proxmox Backup Server, OpenMediaVault with SnapRAID, and NFS to the first collectors, and puts the four drifts in the first version. The **current** ranked list, deduplicated across the three drafts and limited to what blocks the v1 collectors and the core, is §11; it supersedes these tables as an ordering (it decides nothing).

**Note (second pass, 10 December 2026).** The rows below are left as written. Rows now **answered** (see each question): C5.8 and C5.9 (ADR 0023); C5.5, C5.31, C5.6 / C3.7, C5.12, C5.21 (ADR 0025); C3.13 (ADR 0022); C2.32, C2.33, C2.46, C2.27, C2.31, C2.48, C4.7, C2.43 (ADR 0028); C2.11 (ADR 0027); C5.25, C5.11, C4.3 (ADR 0029). Rows **partly answered**: C2.28, C2.38, C2.44, C2.54 (ADR 0028); C5.17 (ADR 0026, ADR 0027); C2.52 (ADR 0020, ADR 0029); C2.2 / C2.16, C3.12, C6.5 (ADR 0030); C3.6 (ADR 0022). Suggested defaults in these rows that are **overtaken**: C3.10 "never inside the core" (ADR 0030: JavaScript run by an engine embedded in the core); C3.1 "JSON" (ADR 0025, ADR 0031: YAML or JSON by hand); C2.25 "computed" (ADR 0028: each module declares the degree); C4.7 "`untrusted` wrapper" (ADR 0028: envelope with `provenance`); C2.11 "structured query plus contract operators" (ADR 0027: fixed operators, no query language); "types in the contract" for C3.12 in part (ADR 0030).

### Tier 1: blocks the first collectors

Review note (9 Dec 2026): several rows below are not strictly blocking. C5.17 (grants) is empty for the proposed OpenWrt and PVE path-B policies; C3.2 (hashing) matters for third-party modules, not for the shipped first collectors; C5.25 is needed only for path B and OpenWrt. C3.13 (is the manifest in scope at all) is a prerequisite of every C3.x row. The review's own consolidated list of 25 questions (`review-of-drafts.md` §4.3) is an alternative ordering; neither ordering is decided.

| # | Question | Suggested default |
|---|---|---|
| C5.8 | Who performs an HTTP API pull (OPNsense, Proxmox VE)? | An `http` capability any executor may offer; usually an executor next to the core |
| C5.4 | What the core sends for a collection: name only, or the description? | **Answered by ADR 0017**: name and typed params only; the target's policy holds the command |
| C5.5 | Who installs a new collection in the policy in "observation only"? | A pasted command, first version |
| C3.10 | How modules with code are run | As programs behind an executor; never inside the core |
| C3.1 | Manifest file format | JSON |
| C5.1 | Framing over SSH | Newline-delimited JSON; one-shot session allowed for base |
| C5.9 | How credentials reach the executor | Sent per request from the vault |
| C2.32 | Encoding of "not provided" | Absent field plus a `not_provided` list |
| C2.34 / C2.35 | Granularity and states of source availability | Per module × target; `available / degraded / unreachable / refused / error / disabled / pending` |
| C2.27 / C2.28 | UCUM adoption and who converts units | UCUM codes in a closed list; core converts with a declared scale |
| C2.31 | Measure naming scheme | Dotted names, after checking OpenTelemetry conventions |
| C2.37 | Definition of lag (missing fourth date) | Add an optional "first newer version" date; amend ADR 0003 (⚠ needs a superseding ADR; (a) is ADR-compliant) |
| C2.38 | Channel vocabulary | Vendor strings plus a stability class |
| C2.39 | Software identifier | Name plus purl when known |
| C5.6 / C3.7 | Where extraction runs; which extractors | Minimal extractors on the executor, the rest in the core |
| C5.12 | Levels ordered or independent | Base plus independent named capabilities |
| C5.25 | Host key fingerprint confirmation | Printed by the pasted command, copied back into the UI |
| C5.17 | How privileges are granted | Abstract grants mapped per OS; sudo rules and groups on Linux |
| C3.2 | What is hashed to pin a module | Canonical tree hash, SHA-256 |
| C3.13 | Is the manifest now in scope (ADR 0005) | None suggested; prerequisite of C3.x |
| C2.43 / C2.44 / C4.7 | `origin` collision; which strings are untrusted; wire shape of untrusted text | None suggested; drafts disagree |
| C2.45 / C2.46 | `channel` shape; `not_provided` path syntax | None suggested; drafts disagree |
| C2.48 | hwmon millivolt `temp*` channels | None suggested |
| C2.49 | "partial by permission" state | None suggested |
| C5.31 / C5.32 | Module update vs pasted command; who stamps time | None suggested |

### Tier 2: blocks the inventory, the API and the front end

| # | Question | Suggested default |
|---|---|---|
| C2.13 | The "link" collision | "relationship" generic; "link" for RFC 8345 |
| C2.4 / C2.5 / C2.6 | Identifier strength refinements and "ambiguous" | Serial + manufacturer; conflicts raised; two weak identifiers merge (⚠ C2.4 (b), C2.5 (b) and C2.6 (c) narrow or contradict ADR 0006) |
| C2.1 | Where ports live | Sub-entities |
| C2.14 | Target of `managed_by` | Always an entity |
| C2.9 / C2.10 | Origin words; imported declarations | `intended / learned / deduced` on the wire; imports count as declared |
| C2.11 | How drift rules are expressed | Structured query plus contract operators |
| C2.23 / C2.24 / C2.25 | Coverage of all types; a `deduced` degree; computed by the core | C2.23 **answered by ADR 0019** (every entity); C2.24 default changed to "seen from outside" (no fifth degree, ADR 0019 "same four degrees"); computed |
| C2.11 | Drift rule expression | Moved up: blocks the first version since ADR 0018 (§11) |
| C4.1 / C4.2 | Query operators and cost limits | Minimal set; limits in the contract |
| C4.3 | API authentication | Local accounts and tokens; OIDC as a module later |
| C4.6 / C4.7 / C4.8 | MCP tool shape; untrusted marking; manifests as untrusted | Generic tools plus role actions; `untrusted` wrapper; yes |
| C1.1 – C1.4 | Unknown fields, dates, schema language, casing | Reject in manifests, ignore in messages; ISO reduced precision; JSON Schema + OpenAPI; snake_case |
| C6.1 – C6.5 | Versioning | One version in 0.x; in this repository; no support promise before 1.0 |
| C7.1 – C7.6 | Bench | JSON report; uncertified shown not refused; three topologies first |
| C2.2 / C2.3 / C2.16 | Open or closed kinds and relationships | Common list plus namespaced own types |
| C3.3 / C3.5 / C3.8 / C3.11 / C3.12 | Module id, `touches` precision, kinds, needs, common types | Free slug; globs and typed argv; closed kinds; needs by role; types in the contract |
| C2.12 | Fact history | Time-versioned |
| C2.40 / C2.42 | `latest.checked_at`; image digests | Yes; yes |
| C5.22 / C5.23 | What is logged on target; volatile storage | Actions and refusals; executor ships its log to the core (⚠ may narrow ADR 0008 "logged twice") |
| C5.26 | Key per target or per core | Per target |

### Tier 3: can wait until Portulan acts

| # | Question | Suggested default |
|---|---|---|
| C2.20 | Standard actions in the first contract | Role names plus read-only standard queries |
| C5.14 / C5.15 / C5.16 | Long actions; `requested_by`; dry run | Async progress; sent; plans in the core |
| C5.19 / C5.20 | Delegated management mechanism; posture scope | Second privileged key; per machine |
| C5.27 / C5.28 | Key rotation; root at enrolment | Contract action (⚠ tension with ADR 0008 observation-only posture); root once |
| C5.13 | How scripts reach targets | Installed with the policy, by digest (sending them per request is excluded by ADR 0017 for collections and ADR 0008 for actions) |
| C3.4 | Module signatures | Optional, later |
| C3.9 | Code in front-end parts | None until O6 |
| C5.18 / C5.24 | Policy signature; hash-chained logs | Not in base |
| C5.29 | Fallback if U3 fails | Prototype done: JSON parsing did not fail in containers (§5.9); real hardware untested |
| C2.15 / C2.17 / C2.18 / C2.19 / C2.21 / C2.22 / C2.26 / C2.29 / C2.30 / C2.33 / C2.36 / C2.41 / C2.7 / C2.8 | Vocabulary and modelling details | As suggested in section 2 |
| C4.4 / C4.5 / C5.2 / C5.3 / C5.10 / C5.11 / C7.x remaining | Transport and API details | As suggested |
| C2.47 / C2.50 / C2.51 / C3.14 / C4.9 / C5.30 / C6.6 | Questions added after review (table vs default, Debian tiers, overloaded words, namespace, notification event, posture-3 writes, versioning text) | None suggested |

---

## 9. Contradictions and gaps found in the ADRs

Each item is a finding for the maintainer, not a correction. None of them is resolved here. Item n is cited elsewhere as **CF-n**.

1. **"The core never sends shell" (ADR 0008) vs "run a described collection: run a command" (ADR 0011).** If the description travels from the core at run time, the core is sending commands. The ADRs do not say where the description lives. → C5.4, C5.5. **Answered by ADR 0017** (10 Dec 2026): the core sends only a collection name and typed parameters; the target's local policy holds the command; "run a command" in ADR 0011 means the command the policy associates with a named collection. How collections reach the policy is still open (C5.5).
2. **HTTP API pulls are not in the base level (ADR 0011), yet two of the three first collectors are API-based (ADR 0014).** ADR 0011 also says remote pulling "must also be possible" without saying who pulls, and ADR 0002 keeps the vault in the core. → C5.8, C5.9. Note (10 Dec 2026): with ADR 0018's additions (Proxmox Backup Server, OpenMediaVault), most first targets are likely API-based (general knowledge, **UNVERIFIED** for these two). **Answered by ADR 0023, ADR 0024 and ADR 0025** (10 December 2026): an "http" executor next to the core performs HTTP API collections under its own local policy, with the credential from the vault with each request (ADR 0023); `http` is an independent executor capability (ADR 0025); API keys and tokens are allowed for API collection under conditions (ADR 0024). OpenMediaVault is not read through its API (ADR 0026: executor on the NAS over SSH).
3. **Four entity types (ADR 0006) vs ports, VLAN of a port and physical links in the same ADR.** Ports need identity for physical links to have endpoints. → C2.1.
4. **"Link" means two things.** ADR 0006 and the glossary use "link" for any relationship and "physical link" for cables; RFC 8345 uses "link" for the latter only (vocabulary-mapping caution 2). ADR 0005 lists "links" among manifest declarations, which inherits the ambiguity. → C2.13.
5. **"Managed by" points to "the module or controller" (ADR 0006)** while ADR 0004 forbids naming modules. A data relationship to a module ties inventory data to module identity. → C2.14.
6. **Coverage degree is defined for equipment only (ADR 0006)**, and none of its four degrees covers **deduced** entities, which the same ADR allows. → C2.23, C2.24. First half **answered by ADR 0019** (10 Dec 2026): every entity has a coverage degree. The deduced half stays open (C2.24); ADR 0019's "same four degrees" now weighs against a fifth degree.
7. **ADR 0003's three dates cannot express the usual meaning of "8 months behind"**, which needs the publication date of the first newer version. → C2.37.
8. **ADR 0003 requires the latest version "on the same release channel"** but no ADR defines what a channel is or how two channels are compared ("never offered a beta" needs an ordering). → C2.38. Partly answered by ADR 0028 (10 December 2026), for a distribution package: the lag is measured against the repository the package comes from. The general definition stays open (C2.38).
9. **ADR 0005 says "the manifest format is out of scope for the first cycle"**; ADR 0016 closes that cycle. Whether the manifest is now in scope is not stated by any ADR. → C3.13. **Answered by ADR 0022** (10 December 2026): the module manifest is in scope.
10. **ADR 0004 makes drift rules no-code modules; ADR 0005 forbids clients from sending a query language.** A rule needs an expression of some kind, and the ADRs do not say whether modules may carry one. → C2.11. **Answered by ADR 0027** (10 December 2026): a fixed set of operators combined with all / at least one; no query language.
11. **ADR 0008 "every action is logged twice"** does not say whether collections are actions. On small devices this decides whether the target log is useful. → C5.22.
12. **ADR 0008 target-side log rotation** assumes persistent storage; on routers whose `/var/log` is in RAM (unverified), the log disappears at reboot. → C5.23.
13. **ADR 0011 "capability levels", with "higher levels (scripts, actions, stream listening)" called optional**: it is unclear whether they are ordered. An executor that only listens to syslog would otherwise have to implement actions. → C5.12. **Answered by ADR 0025** (10 December 2026): a mandatory base, then independent capabilities.
14. **ADR 0011 "structured text, no mandatory SDK" plus ADR 0013 "messages are in JSON"** make the shell executor depend on JSON escaping and parsing in POSIX shell: this is the real content of U3 and should be named as such in `open-questions.md`. → C5.29.
15. **ADR 0011 "nothing of the contract travels in clear"** vs **"this exchange travels in clear on the network"** for module-to-service traffic. Not a contradiction (ADR 0011 separates the two), but the contract must define where the boundary sits: an HTTP step executed *by an executor* is part of the contract's execution yet carries service traffic. → C5.10.
16. **ADR 0014 requires "authentication"**, but no ADR says of whom (UI users, API clients, the MCP) or how. → C4.3. Partly answered by ADR 0018 (10 Dec 2026): it is "the login of the Portulan interface itself". How, and whether API clients and the MCP use the same accounts, stays open. How is **answered by ADR 0029** (10 December 2026): local accounts, with sessions and tokens; OIDC / SSO later, as a module.
17. **ADR 0002 "each module's availability state"** is per module; a module reading several targets needs a state per target. → C2.34.
18. **ADR 0004 says modules arrive "by a link to a repository"**, while ADR 0016 forbids git dependencies for the Rust build. Not a contradiction (different scope: runtime modules vs build dependencies), but the module hash scheme must cover repository links. → C3.2. Note (10 Dec 2026): ADR 0021 adds two build-time rules for the Rust workspace: the audit fails on any `[patch]` or `[replace]` section in a `Cargo.toml` (exceptions decided by the maintainer), and the fetch step blocks yanked crates. Like ADR 0016, these govern build dependencies, not runtime modules; no draft question depended on them. Whether runtime modules need an analogue (e.g. a module version withdrawn by its author, as a yanked crate is) is not raised by any ADR and is not asked here.
19. **Identity of the core towards executors** is not covered by any ADR: the executor trusts whoever holds the SSH key. If the core's key leaks, the target policy is the only bound, which is ADR 0008's intent; but how a user revokes a core key is not described. Related to C5.26, C5.27.
20. **ADR 0009's MCP "can do only what the user has already decided"** does not say whether module-written text (action descriptions) may become MCP tool descriptions. That is a steering channel separate from equipment text (O14). → C4.6, C4.8.
21. **ADR 0006 roles carry "standard actions" from the first version, but ADR 0014 does not act** and U1 (feasibility of operations) is unverified. Standard actions designed now cannot be tested. → C2.20.
22. **Missing: notification.** ADR 0003 asks Portulan to "notify" on lag, ADR 0004 lists notification targets as modules, but nothing defines the event a notification module consumes. A finding / event type will be needed in the data model; this draft only sketches SSE events (§4.1). → C4.9.
23. **Missing: time.** No ADR covers clock skew between targets and the core. Observation timestamps from a router with a wrong clock would corrupt time series. The contract should say whose clock stamps a measure (proposal: the executor stamps, the core also records receipt time). → C5.32 (numbered after review).
24. (Added 10 Dec 2026.) **ADR 0020 calls a stale source "a warning"**, yet its worst-state order ranks `stale` below `warning` as a separate step. Whether a stale source counts in the "needs attention" block (alerts plus warnings) depends on which line wins. ADR 0020 also names `unreachable` in the order but does not say whether it is counted in "needs attention". → C2.52. **Answered by ADR 0020 as it now reads** (10 December 2026): "warning = stale (same rank)" and "Unreachable and stale both count in 'needs attention'".
25. (Added 10 Dec 2026.) **ADR 0020's default Home shows "WAN throughput"**, but no common measure, no notion of a WAN interface and no identified v1 source exist for it. → C2.57.
26. (Added 10 Dec 2026.) **ADR 0018 names "NFS" as a first target next to OpenMediaVault.** It does not say whether "NFS" means a generic NFS server (any Linux host exporting shares) or the NFS exports of the OpenMediaVault NAS. → `collectors-v1.md` K27. Partly answered by ADR 0026 (10 December 2026): a generic Linux host module is in the first version "so that a plain NFS server is covered for drift 4", and OpenMediaVault is read by an executor on the NAS. Which module reads the export table of a plain NFS server is not said by ADR 0026.
27. (Added 10 Dec 2026.) **Drift 3 ("a storage pool that no backup covers") and SnapRAID.** ADR 0018 includes SnapRAID with OpenMediaVault. SnapRAID computes parity; whether a pool protected only by parity counts as "covered" for drift 3 is not stated. → `collectors-v1.md` K29. **Answered by ADR 0026** (10 December 2026): "SnapRAID is not backup. It is shown as 'parity only', and a pool protected only by SnapRAID still counts as not backed up (drift 3)."
28. (Added 10 Dec 2026.) **None of the six reference topologies of ADR 0006 contains a backup server or a NAS**, while ADR 0018 makes drifts 1–3, which need them, first-version acceptance cases. → C7.5.
29. (Added 10 Dec 2026.) **ADR 0019 gives a degree to every entity, networks included**, but its examples cover services only; what a network's degree means, and the degree of an entity known only through its manager's module, are not described. → C2.54.

---

## 10. Proposed vocabulary table

Per CLAUDE.md §3 and ADR 0010. Everything here is Proposed; rank is the CLAUDE.md §3 order (1 ISO, 2 IETF, 3 other body, 4 open source, 5 Portulan, flagged).

| Concept | Proposed wire term | Source | Rank | Note |
|---|---|---|---|---|
| physical equipment | `equipment` | ADR wording; Redfish Chassis/ComputerSystem partial | 5 (flag) or 1 | no exact standard word |
| VM or container | `guest`, `kind: vm / container` | open-source usage | 4 | Redfish has Virtual only |
| application | `service` | open-source usage; CycloneDX service partial | 4 | **not** TOSCA "Service" (false friend) |
| VLAN, tunnel | `network`, `kind: vlan / tunnel` | RFC 8345 network; ISO/IEC/IEEE 8802-1Q VLAN (unread) | 2 / 1 | |
| VLAN membership of a port | `tagged / untagged`, `pvid` | IEEE 802.1Q YANG (member set, untagged set, `pvid`, `vlan-transmitted`; complements §8); standard text unread | 3 (1 if the ISO text confirms) | see C2.17 |
| port | `port` | Redfish Port (ISO/IEC 30115, edition to check) | 1 | RFC 8345 "termination point" as alias |
| cable or radio link | `link` | RFC 8345 | 2 | see C2.13 |
| generic relation | `relationship` | OASIS TOSCA 2.0 | 3 | see C2.13 |
| managed by | `managed_by` | Redfish ManagedBy | 1 | |
| hosted on | `hosted_on` | TOSCA Simple Profile (non-normative now); RFC 8345 supporting node | 3 / 2 | |
| merge | `merge` | open-source usage | 4 | alt. "reconcile" (RFC 8944) |
| strong / weak identifier | `strength: strong / weak` | Portulan | 5 (flag) | RFC 9110 strong/weak is a false friend |
| serial number, UUID | `serial_number`, `uuid` | RFC 8348 field names | 2 | |
| declared / observed | `intended / learned` (wire), "declared / observed" (UI) | RFC 8342 §5.3.4 | 2 | analogue, see C2.9 |
| deduced | `deduced` | Portulan | 5 (flag) | |
| role | `role` | Portulan word over TOSCA capability | 5 (flag) | "capability" already used twice |
| firewall, reverse proxy, DNS roles | `firewall`, `reverse_proxy`, `dns_authoritative_server`, `dns_recursive_resolver` | RFC 4949, RFC 9110, RFC 9499 (obsoletes RFC 8499) | 2 | |
| network placement | `interfaces`, `addresses`, `networks` | RFC 8345 / 8346 structure | 2 | "placement" itself flagged |
| coverage degree | `coverage` | Portulan | 5 (flag) | |
| unknown | `kind: unknown`, `status: unknown` | word from RFC 8348, semantics Portulan | 5 (flag) | |
| health | `OK / Warning / Critical` | Redfish Status.Health | 1 | |
| units | UCUM codes | UCUM | 3 | ADR 0010: not adopted; ADR 0028 (10 December 2026): "a closed list of UCUM units" |
| software identity | `purl` | ECMA-427 | 3 | ISO SWID formally outranks it; see C2.39 |
| durations, dates | ISO 8601 | ISO | 1 | |
| timestamps | RFC 3339 | IETF | 2 | ISO 8601 profile |
| release series end | `maintained / security_only / end_of_life` | OpenWrt and endoflife.date usage | 4 | |
| source state | `available / degraded / unreachable / refused / error / disabled / pending` | PDM usage, extended | 4 / 5 | |
| operation, plan | `operation` | TOSCA 2.0 (operation, workflow) | 3 | out of scope until acting |
| manual step | `manual_step` | Portulan | 5 (flag) | |
| severity of a finding (added 10 Dec 2026) | `alert / warning / information` | ADR 0020 wording (open-source usage to check) | 4 / 5 | see C2.58 |
| stale (added 10 Dec 2026) | `stale` | ADR 0020 wording: "it answers, but its data is old" | 4 | see C2.36, C2.52 |
| service run state (added 10 Dec 2026) | `service.run_state`: `running / stopped / unknown` | open-source usage, not looked up | 4 | see §2.13 |
| administration page (added 10 Dec 2026) | `service.admin_url` | ADR 0020 wording | 5 (flag) | see C2.55, C2.56 |

---

## 11. Decisions still needed, ranked (added 10 Dec 2026)

**Status: PROPOSED ordering. Nothing here is decided.** Each item is a question for the maintainer, with 2 to 4 options and a **recommendation**. A recommendation is an agent's suggestion, not a decision (CLAUDE.md §1); only the maintainer's answer, recorded in an ADR, settles it.

Scope: what blocks writing the first-version collectors (ADR 0014 as amended by ADR 0018: OPNsense, Proxmox VE, OpenWrt, Proxmox Backup Server, OpenMediaVault with SnapRAID, NFS) and the core. Deduplicated across `contract.md`, `collectors-v1.md` and `security-ai-and-widgets.md`; source ids are given so the full trade-offs can be read. Rank: what blocks every collector first, then per-target blockers, then the data every collector emits, then the core.

Already answered by ADRs 0017–0021, and therefore not in this list: what the core sends for a collection (C5.4, ADR 0017); coverage of non-equipment entities (C2.23, ADR 0019); drift acceptance in v1 (K18, ADR 0018).

**Second pass (10 December 2026).** ADRs 0022–0031 answer or overtake most of the 24 items; each is marked under its recommendation, and the items are kept. Not answered by any ADR: 8 (executor wire profile) and 21 (service run state and administration address). The scope sentence above is also out of date: ADR 0026 adds a generic Linux host module and one module per application installed outside packages (which applications: `docs/open-questions.md` O23).

### A. How collection works (blocks every collector)

**1. Is the module manifest now in scope?** Sources: C3.13, CF-9, ADR 0005, ADR 0017.
- (a) Yes, recorded by a short ADR that supersedes ADR 0005's line "The manifest format is out of scope for the first cycle".
- (b) No: the first collectors use an internal, unpublished format; the manifest comes later.
- **Recommendation: (a).** ADR 0017 already requires a description per named collection, from which the core generates the target's policy, and ADR 0004 requires the user to see what a module touches before activating it. Both need the manifest from the first module; an internal format would be written twice.
- **Answered by ADR 0022** (10 December 2026): "The module manifest is in scope." This is option (a).

**2. Who performs HTTP API pulls, and how does the credential reach it?** Sources: C5.8, C5.9, K1. Affects OPNsense, Proxmox VE and, likely, Proxmox Backup Server and OpenMediaVault.
- (a) The core itself, with a generic HTTP step; the credential never leaves the core.
- (b) An executor next to the core, under its own unprivileged account, offering an `http` capability; the core sends a collection name and the credential from the vault with each request.
- (c) An executor on each device, reading the API on `localhost`.
- (d) (b) by default, (c) allowed where the user installs an executor on the device.
- **Recommendation: (d).** It keeps ADR 0017's rule (a local policy holds each URL and method), keeps the vault as the only credential store (ADR 0002), and needs no FreeBSD executor for v1. Under (a) no policy exists anywhere.
- **Answered by ADR 0023** (10 December 2026): "An 'http' executor runs next to the core, with its own local policy"; "The credential reaches it from the vault with each request"; "An executor on the device itself remains possible." This matches (d). OpenMediaVault is not among the API-read targets (ADR 0026).

**3. How does ADR 0008 apply to appliances reached by an API key or token?** Sources: K21, K22, KF-1 to KF-3, ADR 0008.
- (a) Read ADR 0008 as covering them unchanged: an API key or token counts as a key, and the core-side executor's policy plus the vendor's permissions count as "the target decides".
- (b) A new ADR adds an "API credential" section: a read-only vendor role where one exists, an expiry where the vendor supports it, step-by-step creation shown by the product, and the interface saying that this bound is weaker than a policy on the device.
- (c) Appliances are reached only through an executor on the device over SSH, so ADR 0008 applies as written.
- **Recommendation: (b).** ADR 0008 says "SSH key only" and "the product gives the user the CLI commands to add a key", which does not describe a key created in a firewall's web interface; (a) would stretch an Accepted ADR without saying so, and (c) leaves OPNsense out of v1 (no FreeBSD executor).
- **Answered by ADR 0024** (10 December 2026): "API keys and tokens are allowed for API collection", provided the credential has a read-only role, "expires when the product allows it", and "the interface shows it as weaker than an SSH key". SSH access stays by key only. This is closest to (b); the ADR does not mention step-by-step creation.

**4. How do a module's collections reach the target's policy under "observation only", including on a module update?** Sources: C5.5, C5.31, KF-10, ADR 0017 (Consequences: "still open").
- (a) Always a command the user pastes on the target, for every new or changed collection.
- (b) Read-only collections are pushed by the core in every posture; actions never.
- (c) One pasted command per target allows a class of read-only collections (e.g. reads under `/proc` and `/sys`); the core may push within it.
- (d) (a) for a new module; an update is pushed only if it keeps or narrows what the module touches.
- **Recommendation: (a) for v1.** It is the only option that keeps ADR 0008's "each widening of the scope is a command the user pastes on the target" without a new reading. Few v1 targets carry an on-device executor (OpenWrt, an optional Proxmox VE node, a generic NFS host). Revisit (d) once the cost is felt.
- **Answered by ADR 0025** (10 December 2026): "in the first version, the interface gives the user a command to paste on the target at each module installation or update. The user sees what changes before running it." This is option (a).

**5. File format of manifests and of the target policy.** Sources: C3.1, C5.21.
- (a) JSON for both.
- (b) TOML written by authors, canonical JSON stored, hashed and sent to targets.
- (c) YAML written by authors, JSON for the policy.
- **Recommendation: (a).** JSON is the only format the ADRs name (ADR 0013), and the prototype parsed a JSON policy strictly in about 70 lines of awk. (b) and (c) add a parser to the supply chain.
- **Answered by ADR 0025 and ADR 0031** (10 December 2026): "both YAML and JSON can be written by hand. What reaches a target is JSON"; the core reads YAML with `yaml-rust2`. **The recommendation (a) is overtaken**; the answer is closest to (c), with JSON also accepted from authors. The YAML reader is a dependency the maintainer chose deliberately (ADR 0031).

**6. Executor capability levels: ordered, or a base plus independent capabilities?** Sources: C5.12, CF-13, ADR 0011.
- (a) Ordered levels, each including the previous one (the literal reading of ADR 0011).
- (b) A mandatory base plus independent named capabilities (`http`, `scripts`, `actions`, `streams`), recorded by an ADR that clarifies ADR 0011, as ADR 0017 did.
- **Recommendation: (b).** The v1 core-side executor needs `http` without `actions`, and the OpenWrt executor needs the base only; ordered levels would force unrelated features on both.
- **Answered by ADR 0025** (10 December 2026): a mandatory base, then independent capabilities (scripts, actions, streams, http), each declared by the executor. This is option (b).

**7. Where does extraction run, and with which text rules?** Sources: C5.6, C3.7, prototype.
- (a) The executor runs `whole`, `line`, `field` and `key_value`; the core runs JSON Pointer and regular expressions; the prototype's text rules are written into the contract (final newline on `whole`, none on the others; NUL becomes U+0001; each invalid UTF-8 byte becomes one U+FFFD).
- (b) The executor returns raw content; the core extracts everything.
- (c) All extractors on the executor.
- **Recommendation: (a).** The prototype implemented it in POSIX sh; it matches ADR 0017's "a field to extract" in the policy; (b) moves more untrusted text into the core.
- **Answered by ADR 0025** (10 December 2026): "four minimal extractors on the executor (whole output, line, field, key=value); everything else is extracted by the core. The text rules (line endings, invalid bytes) are written in the contract." This matches (a) for where extraction runs; the ADR names neither JSON Pointer nor regular expressions, nor the prototype's rules.

**8. Executor wire profile.** Sources: C5.1, C5.3, C1.1, C1.5, C5.33, C5.34, prototype.
- (a) The tested package: newline-delimited JSON, with one request per session allowed for base-level executors; every executor accepts requests up to 64 KiB and may refuse larger ones with `protocol.too_large`; a strict JSON profile (no duplicate keys, no trailing data, no `\u0000`, keys in `[A-Za-z0-9_-]`), then unknown keys ignored in messages and rejected in manifests and policies; an `error` message type with `executor.policy_unavailable` and `executor.policy_invalid`; `exit_code`, `truncated` and `timed_out` per `run` step; the core enforces a deadline by closing the session.
- (b) The same package with plain RFC 8259 parsing (no strict profile).
- (c) Length-prefixed frames instead of lines; the rest as (a).
- **Recommendation: (a).** Every element was implemented and tested in the prototype. The lenient parsers found on small targets (`jq`, `jsonfilter`) are where a core and an executor would read one message differently.

**9. Pinning at enrolment (SSH host keys, TLS certificates), and what a mismatch shows.** Sources: C5.25, C5.11, K14, KF-15.
- (a) The pasted command, or the appliance's console, prints the fingerprint; the user copies it into the interface; a mismatch blocks reading and shows an alert.
- (b) Trust on first use, shown afterwards; a mismatch shows an alert.
- (c) The target prints a short code that the interface compares automatically on first connection.
- **Recommendation: (a).** It is closest to ADR 0011's "pinned at enrolment and shown to the user"; (b) leaves a man-in-the-middle at enrolment unseen.
- **Answered by ADR 0029** (10 December 2026): "the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert." This is option (a); trust on first use (b) is excluded. Whether a mismatch also blocks reading is not said.

### B. Per-target blockers

**10. OPNsense: which privileges, and where the version comes from.** Sources: K2, K3, O11, U6.
- (a) "Lobby: Dashboard" only; installed version parsed strictly from a display string (`unknown` on any surprise); latest from an upstream source.
- (b) Add "System: Firmware": structured version and same-series latest, but the key can also update, reboot and power off the firewall.
- (c) Add "Status: Interfaces": MAC addresses and VLANs, but the key can also reload interfaces.
- (d) Dashboard, plus a read-only SSH executor on the firewall for version files.
- **Recommendation: (a)**, with (b) and (c) offered behind an explicit warning that the key can then change the firewall. Only (a) matches "observation only". Note: no source of WAN throughput has been identified under (a) (question 16).
- **Partly answered by ADR 0029 and ADR 0028** (10 December 2026): "the API key holds the 'Lobby: Dashboard' privilege only by default, and Portulan sends only GET requests. 'Status: Services' is offered as an option, with a warning that it can also start and stop services" (ADR 0029). The ADR offers no other privilege, so the part of the recommendation that offers (b) "System: Firmware" and (c) "Status: Interfaces" is **overtaken**. The latest version is fetched by the OPNsense collector itself (ADR 0028); from which upstream source stays open (O11), and the privilege model is untested live (U6).

**11. OpenWrt: executor and account.** Sources: K5, K6, U3, U4, prototype.
- (a) The shell executor under a dedicated unprivileged account, kept across firmware upgrades through `/etc/sysupgrade.conf`; the collector waits for one live test on a real router (Dropbear `command=` and `restrict`, a non-root `authorized_keys`, survival across sysupgrade, speed and memory).
- (b) As (a), but `root` with a forced command and `restrict` if the non-root account fails the test. This contradicts ADR 0008 and would need a superseding ADR.
- (c) A static Rust executor built for the router's architecture instead of the shell one.
- **Recommendation: (a).** The prototype answered the shell question in containers ("feasible with conditions"); what remains is the live test, which no container can replace.
- **Answered by ADR 0029** (10 December 2026): "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router." This is option (a); U3 stays Unverified until that test.

**12. What is ADR 0018's "NFS" target, and how does Portulan know a machine "no longer needs" a share (drift 2)?** Sources: K27, K28, CF-26, ADR 0002.
- (a) A generic NFS-server collector (base-level executor reading the export table) for any Linux host; the user declares, per export, which machines need it; an allowed client outside that list is a drift.
- (b) Exports read only through the OpenMediaVault collector; same declaration rule.
- (c) The generic collector of (a); "no longer needs" inferred from the inventory (client retired, unreachable for long, or no longer mounting the share).
- (d) The generic collector of (a); the declaration is the rule, and the inference of (c) is shown as information.
- **Recommendation: (d).** ADR 0018 lists NFS apart from OpenMediaVault, which reads as any NFS server; ADR 0002 frames drift as declared vs observed; the inference helps without raising false alerts.
- **Partly answered by ADR 0027 and ADR 0026** (10 December 2026). Drift 2 (ADR 0027): "When the user has declared the clients of a share, any difference is an alert. When the user has not: a client that is retired, unreachable or unknown to the inventory is a warning; a client with no observed use is information." "NFSv4 clients are not read." This is close to (d), except that the inference applies only where nothing is declared, and part of it is a warning. ADR 0026 puts a generic Linux host module in the first version "so that a plain NFS server is covered for drift 4"; which module reads a plain server's export table is not said.

**13. Drift 3: does SnapRAID parity count as backup coverage of a pool?** Sources: K29, CF-27.
- (a) No: parity is not backup; a pool protected only by SnapRAID is a drift-3 finding, and the SnapRAID state (e.g. age of the last sync) is shown on its own.
- (b) Yes: a pool with a recent SnapRAID sync counts as covered.
- (c) A pool covered by parity only is a warning; a pool with neither is an alert.
- **Recommendation: (a).** It is the literal reading of ADR 0002's "a storage pool that no backup covers". (c) is the alternative if the maintainer wants parity to soften the finding.
- **Answered by ADR 0026** (10 December 2026): "SnapRAID is not backup. It is shown as 'parity only', and a pool protected only by SnapRAID still counts as not backed up (drift 3)." This is option (a).

**14. How are drift rules expressed?** Sources: C2.11, CF-10. Blocks the four drifts, all in v1 since ADR 0018.
- (a) A small fixed set of operators in the contract (`threshold`, `equal`, `set_equal`, `subset`, `exists`, `not_covered_by`) combined with `all` / `any`, parameterised in JSON.
- (b) A structured query (§4.1) plus a condition on its result.
- (c) An embedded expression language (e.g. CEL, JSONLogic).
- **Recommendation: (a) for v1.** It covers the four cases: (1) `all` of "no GC schedule" and a usage `threshold`; (2) observed clients `subset` of declared ones; (3) `not_covered_by`; (4) `threshold`. It needs no language (ADR 0005). (b) can follow once the query format exists.
- **Answered by ADR 0027** (10 December 2026): "a fixed set of operators (equal, contains, at least, at most, absent, and so on) combined with all / at least one. There is no query language." This is option (a) in kind; the operator names are the ADR's, not this draft's. ADR 0027 also fixes the thresholds of drift 1 (alert at or above 80 % usage with no garbage collection scheduled, or none run for 14 days; warning when the estimated full date is less than 30 days away; thresholds can be changed) and the guest-level matching for drift 3.

### C. What every collector emits

**15. Untrusted text on the wire.** Sources: C4.7, C2.43, C2.44, S13 to S16, review X1 to X3.
- (a) The contract's wrapper `{"value": "…", "untrusted": true}` on every string read from equipment.
- (b) The security draft's envelope, with its provenance field renamed so that fact `origin` keeps one meaning: `{"untrusted_text": "…", "provenance": {…}, "altered": false, "truncated": false}`, on every string read from equipment, host names included.
- (c) As (b), but names that pass RFC 1123 syntax are returned unwrapped.
- **Recommendation: (b).** It carries the truncation and alteration flags that the normalisation and size rules need, ends the `origin` clash, and does not trust a pattern that limits characters, not meaning. The word `provenance` is to be checked under ADR 0010.
- **Answered by ADR 0028** (10 December 2026): "every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field. An AI always sees it as data." This matches (b) on the field name and on host names; the `altered` and `truncated` flags are not in the ADR. Size limits, escaping and the MCP presentation stay open (O14).

**16. Common measures for v1, including what ADR 0020's default Home needs.** Sources: C2.31, C2.57, C2.58, K20, K16, C2.29, KF-11.
- (a) Dotted names; the §2.9 table plus storage usage per storage id and `network.io.receive` / `network.io.transmit` (`By/s`, per interface), with a `wan` interface role declared by the user or supplied by a firewall or router module; `memory.used` defined as total minus available; Redfish health words mapped to ADR 0020's severities by one table (C2.58 (a)).
- (b) As (a), without the `wan` role: the Home tile shows the interface the user picks.
- (c) As (a), but WAN throughput stays off the v1 Home until a v1 source is shown to provide it.
- **Recommendation: (a)**, after one research task: find a read-only source of interface counters for OPNsense (none is granted by "Lobby: Dashboard" in the list read) and confirm OpenWrt's. If none exists, fall back to (c).
- **Partly answered by ADR 0028** (10 December 2026): "dotted names (for example `memory.used`)" and "Memory used = total − available". Under ADR 0030 the measure names are declared by module manifests, not fixed in the core. WAN throughput, the `wan` role, storage usage and the health-word mapping stay open.

**17. Units and who converts them.** Sources: C2.27, C2.28, C2.48, K23.
- (a) A closed list of UCUM codes in the contract; each collection declares a scale; the core converts; hwmon `temp*` channels from chips that report millivolt are "not provided" unless the label identifies a temperature.
- (b) Full UCUM with a conversion engine in the core.
- (c) Free unit strings.
- **Recommendation: (a).** "Borrow the vocabulary, not the machinery" (ADR 0010); the executor stays simple; a voltage is never shown as a temperature.
- **Answered by ADR 0028** (10 December 2026): "a closed list of UCUM units. The core converts units." "Sensor channels reported in millivolts are 'not provided'." This matches (a); the per-collection scale and the exception "unless the label identifies a temperature" are not in the ADR.

**18. Value states.** Sources: C2.32, C2.33, C2.46, K11.
- (a) Absent field plus a `not_provided` list of dotted paths (`installed.version_published`); no "not applicable" state; an empty sensor list is "not provided".
- (b) As (a), with JSON Pointer paths (`/installed/version_published`).
- (c) A wrapper object on every value (`{"state": "provided", "value": …}`).
- **Recommendation: (a).** It is what `collectors-v1.md` already writes, it is cheap to produce from shell, and "no sensor" never reads as "no problem".
- **Answered by ADR 0028** (10 December 2026): "the field is absent and listed in a `not_provided` list of dotted paths. There is no separate 'not applicable' state." This is option (a); the ADR does not mention the empty sensor list.

**19. Source availability, stale data and the worst-state order.** Sources: C2.34, C2.35, C2.36, C2.49, C2.52, KF-14, KF-15, ADR 0020.
- (a) Availability per module × target; statuses `available`, `degraded`, `unreachable`, `refused`, `error`, `disabled`, `pending`; a `partial` flag for lists filtered by permission; a stale threshold declared per collection; the C2.52 mapping, with a stale source counted as a warning in "needs attention" (ADR 0020: "is a warning"), and `unreachable` also counted.
- (b) As (a), but a stale source is not counted (ADR 0020's order puts `stale` below `warning`), and `unreachable` is not counted.
- (c) Proxmox Datacenter Manager's five statuses, no `partial` flag.
- **Recommendation: (a).** A source that cannot be reached must never look like "nothing to report" (ADR 0002), so it should count. Counting `unreachable` goes beyond ADR 0020's "alerts plus warnings"; if the maintainer agrees, ADR 0020 needs a clarifying line.
- **Partly answered by ADR 0020 as it now reads** (10 December 2026): "warning = stale (same rank)" and "Unreachable and stale both count in 'needs attention'". Option (b) is excluded, and the last sentence of the recommendation (that ADR 0020 would need a clarifying line) is overtaken: the ADR now says it. Granularity, the status list, the `partial` flag and the stale threshold stay open.

**20. Coverage degree: who computes it, and the cases ADR 0019 does not show.** Sources: C2.24, C2.25, C2.54.
- (a) The core computes it; a deduced entity is "seen from outside"; a guest or service known only through its manager's module (e.g. the hypervisor's API) is "module in read", with the source shown; a network (which ADR 0019 now names) takes the highest degree among the modules that describe it.
- (b) As (a), but an entity known only through another entity's module is "seen from outside".
- (c) A fifth degree `deduced` (supersedes ADR 0006 and ADR 0019).
- **Recommendation: (a).** ADR 0019 came from guests shown as "via <host>"; (a) gives them a degree that says a module reads data about them, and keeps the four degrees.
- **Overtaken by ADR 0028** (10 December 2026): "each module declares the degree it brings to each entity (ADR 0019)". Options (a) and (b) both start from "the core computes it", which no longer holds. Which degree a module declares in the cases ADR 0019 does not show, and the deduced entity (C2.24), stay open.

**21. Services: run state, "must run", administration address.** Sources: §2.13, C2.55, C2.56, S19, ADR 0020.
- (a) `service.run_state` (`running`, `stopped`, `unknown`); a declared `service.must_run`; a declared administration address that differs from the discovered one raises an information item; only `http` and `https` addresses become links, and discovered ones are labelled as such.
- (b) As (a), but a differing address raises nothing.
- (c) As (a), and a discovered address becomes a link only after the user confirms it once.
- **Recommendation: (a).** The declared address wins as ADR 0020 says, the user still learns the service moved, and a device cannot make a `javascript:` URL its "administration page".

**22. Freshness vocabulary: channel, series, software identifier.** Sources: C2.38, C2.45, C2.50, C2.39, K10, KF-4.
- (a) `channel` as an object `{vendor, stability}`, with `stability` from a closed list (`stable`, `prerelease`, `development`); series maintenance `maintained`, `security_only`, `end_of_life` (LTS and extended support mapped to `security_only`); identifier = a name, plus purl when one exists, plus CPE when the upstream source publishes one.
- (b) A closed channel list only; purl only.
- (c) Free channel strings compared for equality; CPE 2.3 as the identifier.
- **Recommendation: (a).** ADR 0003's "never offered a beta" needs a comparable stability class; vendors' own channel names still show; no firmware of v1 has an obvious purl type.
- **Partly answered by ADR 0028** (10 December 2026), for distribution packages only: "the lag is measured against the repository the package comes from. A newer upstream series is shown as information." The rest stays open.

**23. Upstream version data.** Sources: K8, K9, K24, K25, C2.40, O10, O11.
- (a) A separate, opt-in version-source module, run by the core-side `http` executor so its internet access is declared and shown; endoflife.date for series status; for Proxmox VE, "latest" from the node's own package index (endoflife.date gives only minor releases); `latest.checked_at` when known, otherwise the interface says the age is unknown.
- (b) Each collector reads its vendor's upstream itself.
- (c) No upstream in v1: "latest" only from what devices report.
- **Recommendation: (a).** No module names another (ADR 0004); some users refuse internet access, so it is opt-in and visible; ADR 0003 says the interface "says so instead of guessing".
- **Answered by ADR 0028** (10 December 2026): "each collector fetches the latest version of its own product", and "A collector that fetches the latest version from the internet makes that access visible to the user". This is option (b); **the recommendation (a), a separate opt-in version-source module, is overtaken.** Proxmox Backup Server version dates are "the install date (package history) and the changelog date, labelled as such". The series-status source stays open (O10).

### D. The core

**24. Login of the Portulan interface.** Sources: C4.3, CF-16, ADR 0014, ADR 0018.
- (a) Local accounts, a session cookie for the interface, bearer tokens for API clients and the MCP; OIDC later as an identity-provider module (ADR 0004).
- (b) OIDC only.
- (c) One local administrator account in v1.
- **Recommendation: (a).** ADR 0018 confirms the login is the interface's own; ADR 0020 speaks of what "each user" chooses, which (c) cannot serve; (b) makes a homelab depend on an identity provider.
- **Answered by ADR 0029** (10 December 2026): "local accounts, with sessions and tokens. OIDC / SSO comes later, as a module." This is option (a).

### Left out of the 24, and why

- **Lag definition (C2.37):** option (a), ADR 0003's three dates, works for v1 as written; the other options need a superseding ADR and a date almost no v1 source gives.
- **Merging rules (C2.4 to C2.6):** ADR 0006 as written (C2.6 (a)) is enough to start; the refinements narrow it and can wait for real merges.
- **Proxmox VE temperature (K4), cadences (K12), token expiry (K26):** optional or tunable later.
- **Target log on volatile storage (C5.22, C5.23):** needed before the OpenWrt executor ships, not before the collectors are written; the ADR-compliant option (C5.23 (b)) exists.
- **Widget configuration storage (C4.10), modules with code (C3.10), module hashing and signatures (C3.2, C3.4), the "link" collision (C2.13), grants (C5.17):** they block the front end, third-party modules or acting, not the v1 collectors (no v1 collector carries code or needs a grant). **Overtaken in part** (second pass, 10 December 2026): "no v1 collector carries code or needs a grant" no longer holds as a premise. ADR 0030 answers C3.10 (a module may carry a JavaScript script run in the core), and ADR 0026 and ADR 0027 give the OpenMediaVault collector sudo rules limited to exact commands (`smartctl`, `snapraid`).

### Research tasks to run first (not decisions)

Proxmox Backup Server API, privileges and garbage-collection fields; OpenMediaVault access, NFS exports and SnapRAID state; the generic NFS export table; a read-only source of interface counters on OPNsense; the JSON shape of OPNsense `system diag disk`; whether Proxmox VE refreshes its package index by itself; a live OpenWrt test (Dropbear options, non-root account, sysupgrade, executor speed and memory); which hwmon drivers report `temp*` in millivolt.

---

## Cross-reference of duplicated questions across drafts (added after review)

The same question is asked in more than one draft. Neither is deleted; answer them together. Source: `review-of-drafts.md` §2.3, completed with the questions added after the review.

| Topic | this draft | `collectors-v1.md` | `security-ai-and-widgets.md` |
|---|---|---|---|
| Who performs HTTP API pulls | C5.8 | K1 | — |
| Untrusted-text wire marking | C4.7 | (uses this draft's form) | layer 2, S13 (S5, S6, S11 for parts) |
| Field name `origin` (fact origin vs provenance) | §2.3, C2.9, C2.43 | — | S14 |
| Which strings are untrusted; returned by default | §2.1, C2.44 | — | S15, S16 |
| Module referenced by name vs digest | §3 (`m:<digest prefix>`), C3.14 | (`portulan.*` working ids) | S17 |
| Entity id format in examples | UUIDs (RFC 9562) | UUIDs | S18 (`ent_7f3a`) |
| Module texts untrusted / not tool descriptions | C4.6, C4.8 | — | S4 |
| No code in front-end parts until O6 | C3.9 | — | W2 |
| TLS pinning of API targets | C5.11 | K14 | — |
| Host-key confirmation at enrolment | C5.25 | K14 (b) (⚠ second pass: the matching option is K14 (a)) | — |
| Software identifier | C2.39 | K10 (and its §1.2, which assumes the other option) | — |
| Freshness of "latest" / index age | C2.40 | K9, K25, KF-17 | — |
| Fallback if the shell executor fails | C5.29 | K5 | — |
| Empty sensor list vs "not applicable" | C2.33 | K11 | — |
| Measure list gaps; meaning of `memory.used` | C2.31 | K20, KF-11 | — |
| Health string mapping | C2.29 | K16 | — |
| Channel shape | C2.38, C2.45 | §2.3, §4.3 (object form) | — |
| `not_provided` path names | C2.32, C2.46 | §1.2 (dotted paths) | — |
| hwmon millivolt channels / units | C2.27, C2.28, C2.48 | K23 | — |
| "Partial by permission" | C2.49 | KF-14 | — |
| API credentials vs "SSH key only"; policy location | C5.5 | K21, K22 | — |
| Module version update vs pasted command | C5.31 | KF-10 | — |
| Target log on volatile storage | C5.22, C5.23 | §4.5, KF-9 | — |
| Key rotation / expiry | C5.27 | K26 (PVE tokens) | — |
| Drift acceptance / 1.0 criterion | C6.4 | K18 | — |
| Auto mode vs ADR 0009 | — | — | S3 |
| Drift acceptance in v1 | C6.4 (note) | K18 (**answered by ADR 0018**) | — |
| What the core sends for a collection | C5.4 (**answered by ADR 0017**) | §1.2 | §1.1 |
| NFS target; drift 2 signal; SnapRAID and drift 3 (added 10 Dec 2026) | CF-26, CF-27, C2.11 | K27, K28, K29, §10 | — |
| Coverage degree edge cases (added 10 Dec 2026) | C2.24, C2.54 | §1.2 | — |
| Stale source, worst state (added 10 Dec 2026) | C2.36, C2.52 | KF-17 | — |
| Administration-page address (added 10 Dec 2026) | §2.13, C2.55, C2.56 | — | S19 |

Note (second pass, 10 December 2026): topics in this table now answered, in whole or in part, by ADRs 0022–0031 (see each question): who performs HTTP API pulls (ADR 0023); untrusted-text wire marking, the `origin` field name, which strings are marked (ADR 0028); TLS pinning and host-key confirmation (ADR 0029); empty sensor list vs "not applicable", `memory.used`, `not_provided` path names, hwmon millivolt channels (ADR 0028); API credentials vs "SSH key only" (ADR 0024); module version update vs pasted command (ADR 0025); drift 2 signal, SnapRAID and drift 3 (ADR 0026, ADR 0027); who declares the coverage degree (ADR 0028); stale source and worst state (ADR 0020 as it now reads).

`CF-n` = this draft's §9 finding n; `KF-n` = `collectors-v1.md` §8 finding n.

## Changes after review (9 Dec 2026)

Applied from `docs/drafts/review-of-drafts.md` (and, where cited, `docs/research/complements.md`). Nothing here is decided. No decision content of an Accepted ADR was changed; where a suggested default narrows or contradicts one, it is now flagged instead.

1. Reference conventions added: `§` for sections, CF-n / KF-n for findings (review §2.2).
2. §2.1: wrong cross-reference "C4.6" corrected to C4.7; the disagreement with the security draft on untrusted text noted.
3. ADR flags ("⚠ … would need a superseding ADR", with the ADR-compliant option named): C2.5 (b) vs ADR 0006 (review D1); C2.6 (c) vs ADR 0006 "automatic" (D2); C2.23 (b) vs ADR 0006 (D3); C2.37 (b)/(c) vs ADR 0003; C5.22 (a) and C5.23 (a) vs ADR 0008 "logged twice" (D5); C5.27 (a) vs ADR 0008 observation-only posture (D4); C5.12 (b) vs the literal ADR 0011 wording. The suggested defaults themselves are left as written. Tier 1/Tier 2 tables carry the same flags.
4. §5.1: the "never emit `from=`" rule turned into a proposal conditional on U4, which stays Unverified until a live test (review §1.3).
5. §3 Settled: the ADR 0011 line now quoted verbatim (review §1.4); ADR 0005 "out of scope for the first cycle" restated, with new question C3.13.
6. Facts: RFC 8499 → RFC 9499 (DNS Terminology, March 2024, "Obsoletes: 8499"; §6 re-read 9 Dec 2026) in §2.6 and §10; C2.17 and §2.5 now cite the IEEE 802.1Q YANG terms (complements §8); C2.28 kernel units now verbatim "millidegree Celsius", `mCel` valid UCUM; hwmon millivolt exception flagged under the §3 example; PDM "unknown update status" added to §2.11; Debian `eol-lts`/`eol-elts` tier noted in §2.12; Komodo and Beszel evidence added to C5.2.
7. Disagreements between drafts recorded as numbered questions listing both shapes, without choosing: C2.43 (`origin`), C2.44 (which strings are untrusted), C4.7 (d) (security envelope), C2.45 (`channel` shape), C2.46 (`not_provided` paths; the §2.10 example is left as is and flagged), C2.47 (`bridge` vs `switch`), C5.30 (§5.6 vs C5.19), C6.6 (§0 vs C6.1).
8. Missing questions added: C2.48 (hwmon millivolt), C2.49 ("partial by permission"), C2.50 (Debian tiers), C2.51 (overloaded words), C3.13 (manifest in scope), C3.14 (reserved namespace), C4.9 (notification event, from CF-22), C5.31 (module version update vs pasted command), C5.32 (who stamps time, from CF-23).
9. Question framing: C2.37 now states that the fourth date is almost never available in v1; C6.4 gets option (c) and a note that (a) is unattainable as framed; C2.1, C2.31, C5.21, C5.29 marked as depending on a research task or prototype first; Tier 1 note on rows that are not strictly blocking.
10. §9 items 9, 22, 23 now point at C3.13, C4.9, C5.32.
11. Cross-reference table of duplicated questions across the three drafts added.

## Changes (10 Dec 2026)

Applied against ADRs 0017–0021 (Accepted 9 December 2026) and the shell-executor prototype (`prototypes/shell-executor/README.md`). Nothing is presented as decided unless an ADR says so; no question was deleted.

1. Header and contents: update note; new §11.
2. **Answered by ADR 0017:** C5.4 (option (b)); CF-1. §5 Settled gains ADR 0017; §5.2 now restates it as Settled, keeping the message shape proposed. C5.13 (b) marked excluded for collections. C5.5 and C5.31 stay open (ADR 0017, Consequences). C5.8 gains a note: option (a) leaves no local policy for ADR 0017 to apply to.
3. **Answered by ADR 0018:** `collectors-v1.md` K18 (option (b)). CF-16 partly answered ("the login of the Portulan interface itself"). Notes on C4.3, C5.8, C6.4, C7.5, C2.11 (drift rules now block v1), §7 Settled. New findings CF-26 (meaning of the "NFS" target), CF-27 (SnapRAID and drift 3), CF-28 (no reference topology with a backup server or NAS).
4. **Answered by ADR 0019** (including its 10 December amendment naming networks): C2.23 (option (b)); CF-6 in part. §2.1 and §2.7 Settled updated. **Suggested default fixed:** C2.24 from (b) (fifth degree `deduced`) to (a) "seen from outside", since ADR 0019 says "the same four degrees"; the `coverage: deduced` values in the §2.8 example and the §7.3 fixture changed to `seen_from_outside`. New C2.54 and CF-29 (degree of networks and of entities known only through their manager).
5. **ADR 0020** (including its 10 December additions: "must run" declared in the modal and in a Settings list; a service on an unreachable host shows its last known state, frozen, with its age): §2.11 Settled (stale source; worst-state order; "needs attention" count), with two wording points flagged (CF-24). "Marked stale" for the last data of an unreachable source replaced, since ADR 0020 reserves "stale" for a source that answers with old data. New C2.52 (status mapping onto the worst-state order), C2.57 (WAN throughput and other measures the default Home needs, CF-25), C2.58 (health words vs ADR 0020 severities), §2.13 with C2.55 and C2.56 (stopped service, "must run", administration address), C4.10 (per-user widget configuration), a C3.9 note (every widget configurable). Vocabulary rows added in §10.
6. **ADR 0021:** touches no question in the drafts; noted under CF-18 (build-time rules, not runtime modules).
7. **Prototype facts used:** C1.1 (key charset), new C1.5 (strict JSON profile; `jq` and `jsonfilter` lenient), C5.1 (stream input unbounded in sh; one-request-per-session bounded), C5.3 (64 KiB request cap; output cap and `truncated`), §5.2 (`duration_ms` not available from BusyBox), C5.6 (minimal extractors implemented; text rules to write down), §5.5 (missing codes), C5.18 (no signature evidence), C5.21 (JSON policy parseable in sh + awk; format rules), C5.32 (one-second stamps on BusyBox), §5.9 (result: "feasible with conditions"; U3 stays Unverified pending the maintainer and a real-hardware run), C5.29 (premise did not occur). New C5.33 (error type and `run` result fields) and C5.34 (timeouts without `timeout(1)`).
8. §8 tables kept, with answered rows marked and a note pointing to §11.
9. New §11: 24 ranked decisions with options and recommendations, deduplicated across the three drafts, plus what was left out and the research tasks to run first.
10. Cross-reference table: rows for answered questions and the new ones.

Outside `docs/drafts/` and not changed here (for the main session): `docs/open-questions.md` O17 (yanked crates) is answered by ADR 0021 and could move out; U3 now has prototype evidence to review.

## Changes (10 Dec 2026, second pass)

Applied against ADRs 0022–0031 (Accepted 10 December 2026). Annotations only: no question, option, default or example was deleted or rewritten. Where this draft and an Accepted ADR differ, the ADR wins.

1. Header: second-pass note.
2. **Answered:** C3.13, CF-9, §11 item 1 (ADR 0022); C5.7, C5.8, C5.9, CF-2, §11 item 2 (ADR 0023); §11 item 3 (ADR 0024); C3.1, C3.7, C5.5, C5.6, C5.12, C5.21, C5.31, CF-13, §11 items 4 to 7 (ADR 0025, with ADR 0031 for C3.1); CF-27, §11 item 13 (ADR 0026); C2.11, CF-10, §11 item 14 (ADR 0027); C2.25, C2.27, C2.31, C2.32, C2.33, C2.43, C2.46, C2.48, C4.7, §11 items 15, 17, 18, 23 (ADR 0028); C4.3, C5.11, C5.25, CF-16, §11 items 9, 11, 24 (ADR 0029); C3.10 (ADR 0030); CF-24 (ADR 0020 as it now reads).
3. **Partly answered:** C2.2, C2.16, C3.12, C6.5 (ADR 0030); C2.28, C2.38, C2.44, C2.54, CF-8, §11 items 16 and 22 (ADR 0028); C2.52, §11 item 19 (ADR 0020, ADR 0029); C3.6 (ADR 0022); C5.17 (ADR 0026, ADR 0027); CF-26, §11 item 12 (ADR 0026, ADR 0027); §11 item 10 (ADR 0029, ADR 0028).
4. **Overtaken, marked in place:** §2.7 "the core computes the degree; a module never declares it" and §11 item 20 (ADR 0028); C3.10 default "the core never loads module code into its own process" (ADR 0030); the §2.9 tables of common measures and states and the §4.1 `common` lists as core-fixed lists (ADR 0030); C3.1 default and §11 item 5 "JSON" (ADR 0025, ADR 0031); §2.12 separate module for the latest side and §11 item 23 (ADR 0028); the `{"value", "untrusted": true}` wrapper of §2.1, §4.2 and C4.7 (ADR 0028); the §2.3 drift example severity (ADR 0027); §3 manifest examples (ADR 0030, ADR 0025, ADR 0031); the "usually read through HTTP APIs" note on OpenMediaVault in C5.8 (ADR 0026); part of §11 "Left out of the 24".
5. **Label corrected:** §2.11 Settled quoted an earlier worst-state order of ADR 0020; §3 Settled lines on ADR 0005 "out of scope" and ADR 0011 "no language imposed on modules" now carry ADR 0022 and the open question O20.
6. Not answered by any ADR and left open: §11 items 8 and 21, and every question not listed above.
