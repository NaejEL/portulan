# Vocabulary mapping for open question U2

Status: research only. Everything here is **Proposed** and binds nobody (CLAUDE.md section 1). Read on 9 December 2026.

Rule applied (ADR 0010): ISO first, then IETF, then another recognised standards body, then common open-source usage, last resort a flagged Portulan term. Borrow vocabulary, not machinery.

## 0. Sources read and limits

- IETF RFC 8345, 8944, 8346, 8348, 8343, 8519, 8512, 8342, 9110, 4949, 8499, 4087, 3411: full text from rfc-editor.org. **Correction (after review, 9 Dec 2026):** RFC 8499 is obsoleted by **RFC 9499** "DNS Terminology" (BCP 219, March 2024). RFC 9499 section 6 was read on 9 December 2026 for the DNS role words below.
- IEEE 802.1Q YANG modules (`ieee802-dot1q-bridge.yang`, `ieee802-dot1q-types.yang`, revision 2023-10-26) read in `docs/research/complements.md` section 8. The standard text itself (ISO/IEC/IEEE 8802-1Q) is still unread.
- DMTF Redfish JSON schemas (redfish.dmtf.org/schemas/v1/): Chassis v1_29_0, ComputerSystem v1_29_0, Port v1_20_0, Sensor v1_14_0, SoftwareInventory v1_15_0, EthernetInterface v1_12_6, VLanNetworkInterface v1_3_1, Switch v1_11_0, Manager v1_25_0, Resource. Only the `description` / `longDescription` fields were read. DSP0266 (spec prose) was not read.
- ISO/IEC 30115-1:2022 (Redfish v1.13.0), iso.org/standard/83853.html: abstract only. The 2018 edition is withdrawn. A DIS of edition 2 exists (iso.org/standard/91555.html). **The DMTF schemas read are much newer than the ISO edition**, so a term cited from them (Sensor, Port...) may not be in the ISO text.
- OASIS TOSCA v2.0, OASIS Standard, 22 July 2025 (docs.oasis-open.org/tosca/TOSCA/v2.0/TOSCA-v2.0.md): glossary, sections 3, 6.7.2, 7, 8, 11, 13.
- UCUM (ucum.org/ucum): sections 1, 3, unit tables.
- ISO/IEC 19770-2:2015 (SWID), ISO/IEC 5962:2021 (SPDX 2.2.1), ISO/IEC/IEEE 8802-1Q:2024: catalogue abstracts only (paywalled). **Their normative text was not read.** SWID also via NIST IR 8060.
- purl: README of purl-spec (ECMA-427 text not read). CPE 2.3: NIST IR 7695. CycloneDX (ECMA-424): official JSON schema 1.6 descriptions. SPDX 3: Package class.

## 1. Short answer to U2

- RFC 8345 (with 8944, 8346) fits network topology: network, node, termination point (port), link, supporting-* (hosting and layering), same device in several networks. It does not cover tagged/untagged VLAN membership (the IEEE 802.1Q YANG does; see 2.1), services, tunnels as a first-class thing, roles or operations.
- Redfish fits hardware: chassis/system, port, sensors, health, firmware and software inventory, Manager as the managing entity. It uses UCUM itself. Its scope is a BMC, not a network.
- TOSCA 2.0 gives generic graph words (node, relationship, capability, requirement, operation, workflow). It no longer ships normative node types (Compute, SoftwareComponent, HostedOn): section 6.7.2 says the Simple Profile type definitions "are no longer part of the TOSCA standard". Its word "Service" means something else than Portulan's.
- UCUM fits units. It has no atom for rpm.
- Software identification is several schemes. purl is the cheap useful subset.
- Firewall: RFC 8519 (ACL) and RFC 8512 (NAT, static mappings).
- "Service exposed through a tunnel": no standard term or relation. It must be composed.

## 2. Term by term

Fit: exact / partial / none. "Winner" follows the ADR 0010 order.

### 2.1 Entities

| Portulan | Candidate | Source, section | Defining sentence | Fit and why | Winner |
|---|---|---|---|---|---|
| equipment | Chassis | Redfish Chassis | "This resource shall represent a chassis or other physical enclosure for a Redfish implementation." | partial: an enclosure with ChassisType (RackMount, Blade, StandAlone...), not a router or firewall function | Redfish (ISO/IEC 30115) |
| equipment | ComputerSystem, SystemType=Physical | Redfish ComputerSystem | "The `ComputerSystem` is a singular entity containing all the components, such as memory, CPU, and other devices, necessary to boot an operating system and run user workloads." | partial: compute view | Redfish |
| equipment | node (device in a physical network) | RFC 8345 4.4.9 | "In the case of a physical network, nodes represent physical devices and termination points represent physical ports." | partial: topology view, a node is relative to its network | IETF, for the network view |
| equipment | entPhysicalClass chassis | RFC 8348 section 7, identity `chassis` | "an overall container for networking equipment." | partial: hardware component class | IETF (alternative) |
| guest | ComputerSystem, SystemType=Virtual / OS | Redfish ComputerSystem enum | Virtual: "A virtual machine instance running on this system." OS: "An operating system instance." | partial: VM yes, no container value | Redfish |
| guest | node hosted on a physical node | RFC 8345 4.1 | "a virtual router might be supported or hosted on a physical device represented by a separate node" | partial: the hosting relation, not the word guest | IETF, for the relation |
| guest | hypervisor / guest / container | no primary source read | n/a | none verified | open-source usage |
| service | CycloneDX `service` (endpoints, authenticated, x-trust-boundary, data) | CycloneDX 1.6 schema | `endpoints`: "The endpoint URIs of the service." (the schema gives no definition sentence for service itself) | partial: an SBOM term, not a runtime model | other body (Ecma/OWASP) |
| service | application | CycloneDX component type | "A software application." | partial | other body |
| service | TOSCA "Service" | TOSCA 2.0 1.3.1 | "A system that can be deployed, provisioned, or configured *on-demand* by an Orchestrator." | none, FALSE FRIEND (a whole deployable system) | do not use |
| network | network | RFC 8345 4.1 | "A supporting network is, in effect, an underlay network." (a network is a container of nodes) | partial: a graph, not "a VLAN" | IETF |
| network | interface type tunnel | RFC 8343 section 5; RFC 4087 | RFC 4087: "managed objects used for managing tunnels of [IP]" | partial: tunnel as an interface | IETF |
| network | tunnel | RFC 4949 | "A communication channel created in a computer network by encapsulating (i.e., layering) a communication protocol's data packets in (i.e., above) a second protocol..." | partial: word and definition only | IETF |
| network | VPN tunnel as a link | RFC 8345 4.4.2 | "a VPN topology might model VPN tunnels as links." | partial: overlay pattern | IETF |
| network (VLAN) | VLAN | ISO/IEC/IEEE 8802-1Q:2024 abstract | "...to provide Bridged Networks and VLANs." | exact for the word via ISO adoption of IEEE 802.1Q. Normative text UNREAD | ISO |
| port | termination-point | RFC 8345 4.2, YANG 6.2 | "A termination point can terminate a link. Depending on the type of topology, a termination point could, for example, refer to a port or an interface." | exact concept, different word | IETF (word); Redfish Port is the ISO-side word |
| port | Port | Redfish Port | "contains properties that describe a port of a switch, controller, chassis, or any other device that could be connected to another entity." | exact word; PortType values are fabric-oriented | Redfish (ISO) |
| port | entPhysicalClass port | RFC 8348 section 7 | "some sort of networking port capable of receiving and/or transmitting networking traffic." | exact, hardware level | IETF |
| VLAN of a port | outer-tag, inner-tag, encapsulation-type vlan | RFC 8944 section 4, grouping l2-termination-point-attributes | "The outermost VLAN tag. It may include a list of VLAN Ids or nonoverlapping VLAN ranges." | partial: VLAN IDs on a termination point. No tagged/untagged membership, no PVID | IETF for the ID |
| VLAN of a port | VLANId, VLANEnable | Redfish VLanNetworkInterface | "The ID for this VLAN." | partial: per NIC, no tagged flag found | Redfish (alternative) |
| VLAN of a port | member set, untagged set (per VID), `pvid`, `vlan-transmitted` tagged / untagged, `acceptable-frame` | IEEE 802.1Q YANG (`ieee802-dot1q-bridge`, `-types`, rev. 2023-10-26; complements §8) | `pvid`: "The primary (default) VID assigned to a specific Bridge Port." `untagged-ports`: "The set of ports in the untagged set for this VID." `vlan-transmitted`: "Whether frames are to be VLAN-tagged or untagged when transmitted." | supported by the IEEE YANG terms (which cite clauses 12.10.1, 12.10.2.1.3, 8.8.2 of IEEE Std 802.1Q); the standard's own text (and its ISO adoption 8802-1Q) still unread | IEEE (YANG) now; ISO 8802-1Q if its text confirms the same words |
| physical link | link | RFC 8345 4.2, YANG | "A network link connects a local (source) node and a remote (destination) node via a set of the respective node's termination points. ... Note that a link models a point-to-point link, not a multipoint link." | exact. Links are unidirectional (4.4.5) | IETF |
| physical link | ConnectedPorts, Cables | Redfish Port Links | "An array of links to the remote device ports at the other end of the link." | partial: a reference, no link object | Redfish (alternative) |

### 2.2 Relationships and operations

| Portulan | Candidate | Source, section | Defining sentence | Fit and why | Winner |
|---|---|---|---|---|---|
| merge | "Representing the Same Device in Multiple Networks" with supporting-node | RFC 8345 4.4.9, 4.1 | "One common requirement concerns the ability to indicate that the same device can be part of multiple networks and topologies. However, the data model defines a node as relative to the network that contains it." | partial and different: one node per network tied by a supporting relation. No merge operation. RFC 8944 section 1 uses "reconcile" for a controller comparing views | no standard term; "reconcile" is a candidate |
| link (relation) | relationship / requirement | TOSCA 2.0 3.2, 7.3 | "A requirement defined in one node template is fulfilled by establishing a relationship to a corresponding capability defined in a second node template." / "A *relationship type* is a reusable entity that defines the structure of observable properties and attributes of a relationship..." | exact for "relationship". Portulan "link" collides with RFC 8345 "link" | OASIS TOSCA |
| link (relation) | supporting-* | RFC 8345 4.1 | "a node can be supported by other nodes" | partial: vertical layering only | IETF |
| link (relation) | Links object; dependency | Redfish Resource; CycloneDX | Redfish: "links to resources that are related to but are not contained by, or subordinate to, this resource." | partial | other bodies |
| managed by | Links.ManagedBy to Manager | Redfish ComputerSystem, Chassis | "An array of links to the managers responsible for this system." / "...resources of type `Manager` that represent the resources with management responsibility for this resource." | exact in meaning and word | Redfish (ISO) |
| strong / weak identifier | serial-num, uuid, mfg-name, model-name, asset-id | RFC 8348 section 7 | serial-num: "The vendor-specific serial number string for the component. The preferred value is the serial number string actually printed on the component itself (if present)." uuid: "A Universally Unique Identifier of the component." | exact for which fields; no strength notion | IETF field names |
| strong / weak identifier | UUID, SerialNumber; MACAddress vs PermanentMACAddress | Redfish | MACAddress: "the effective current MAC address of this interface." UUID: "The value should be considered to be opaque." | partial: permanent vs current MAC is the nearest analogue to a weak MAC | Redfish |
| strong / weak identifier | strong / weak validator | RFC 9110 8.8.1 | n/a | FALSE FRIEND (same representation, not same entity) | do not use |
| strong / weak identifier | strength as an entity-resolution term | none found | n/a | none | Portulan term |
| role | hardware-class identities | RFC 8348 section 7 | sensor: "some sort of sensor, such as a temperature sensor within a router chassis." | none for network roles (hardware class) | n/a |
| role | capability | TOSCA 2.0 3.2, 8.1 | "Capabilities represent features exposed by components that can be targeted by requirements of other components." | partial: what an entity offers; no standard actions | OASIS TOSCA |
| role | firewall | RFC 4949 | "(I) An internetwork gateway that restricts data communication traffic to and from one of the connected networks (the one said to be "inside" the firewall) and thus protects that network's system resources against threats from the other network..." | exact word | IETF |
| role | reverse proxy | RFC 9110 3.7 | "A "gateway" (a.k.a. "reverse proxy") is an intermediary that acts as an origin server for the outbound connection but translates received requests and forwards them inbound to another server or servers." | exact (HTTP) | IETF |
| role | DNS authoritative server, recursive resolver | RFC 9499 section 6 (obsoletes RFC 8499, which this row cited before the review) | "Authoritative server: 'A server that knows the content of a DNS zone from local knowledge, and thus can answer queries about that zone without needing to query other servers.' (Quoted from [RFC2182], Section 2)"; "Recursive resolver: A resolver that acts in recursive mode." (also defines "Stub resolver" and "Forwarder") | exact for DNS sub-roles | IETF |
| role | tunnel | RFC 4949 | see network | exact word | IETF |
| role | switch | Redfish Switch; 802.1Q "Bridge" | Redfish: "contains properties that describe a fabric switch." | partial: Redfish Switch is a fabric switch; 802.1Q says Bridge (unverified) | ISO 8802-1Q "Bridge", if accepted |
| role | hypervisor | none read | n/a | none | open-source usage |
| network placement | supporting-network / -node / -termination-point, network-types, node-id | RFC 8345 4.1-4.2 | "a node does not exist independently of a network; instead, it is a part of the network that contains it." | exact structure; the word "placement" is absent | IETF |
| network placement | ip-address, prefix | RFC 8346 section 6 | "Each prefix includes an IP prefix, a metric, and a prefix-specific set of flags." | exact for L3 attributes | IETF |
| coverage degree | origin: intended / learned | RFC 8342 5.3.4 (quoted in RFC 8345 4.1) | "intended for data that was configured by a client application and learned for data that is discovered." | partial analogue for declared vs seen; not observation quality | IETF, if the words are reused |
| coverage degree | aggregateType complete / incomplete / unknown | CycloneDX 1.6 | unknown: "The relationship may be complete or incomplete. This usually signifies a 'best-effort' to obtain constituent components, services, or dependencies but the completeness is inconclusive." | partial analogue, BOM only | other body |
| coverage degree | the four-level scale | none | n/a | none | Portulan term |
| operation | operation (of an interface) | TOSCA 2.0 11.4 | operations are defined on interfaces of nodes and relationships | partial: low-level (create, configure); Portulan's are intentions | OASIS TOSCA (word) |
| operation | workflow (imperative, steps) | TOSCA 2.0 13.2, 13.2.2 | "A *workflow definition* defines an imperative workflow..." and 13.1: "Declarative workflows are subject to further study." | partial: ordered steps (the plan) | OASIS TOSCA |
| operation | runbook, playbook | not a standard | n/a | open-source usage only | open source |
| manual step | none | n/a | n/a | none found | Portulan term |
| unknown | unknown | RFC 8348 section 7 identity `unknown` | "applicable if the hardware class is unknown to the server." | partial: the word only, different meaning | IETF (word), flagged semantics |
| unknown | unknown | CycloneDX aggregateType | see above | partial | other body |

## 3. No standard found: candidates for a flagged Portulan term

All are proposals.

| Need | What was checked | Proposal |
|---|---|---|
| merge (operation) | RFC 8345 keeps one node per network; RFC 8944 section 1 says "reconcile" | Keep "merge" (open-source usage) or use "reconcile". |
| strong / weak identifier | only RFC 9110 strong/weak validator (false friend) | Portulan term, flagged. Field names can use RFC 8348 (serial-num, uuid). |
| coverage degree | RFC 8342 intended/learned and CycloneDX complete/incomplete/unknown are analogues only | Portulan term, flagged. Levels 1 and 2 might borrow intended / learned if the maintainer agrees. |
| manual step | TOSCA 13 has no manual activity | Portulan term, flagged. |
| unknown (opaque device on a path) | only unrelated `unknown` enum values | Reuse the word, flag the semantics. |
| standard actions per role | TOSCA 2.0 has no normative role types | Portulan term. |
| hypervisor, guest, container as entity words | Redfish SystemType has Virtual only; ISO/IEC 17788 not read | Open-source usage. |
| network placement (word) | RFC 8345 has the structure, not the word | Portulan word over RFC 8345 structure, flagged. |
| "service exposed through a tunnel" | see 4.5 | Compose from existing terms. |

## 4. Specific needs

### 4.1 Hardware health measures
- Health: Redfish Status.Health = OK / Warning / Critical ("OK: Normal." / "Warning: A condition requires attention." / "Critical: A critical condition requires immediate attention."). Exact. Winner: Redfish.
- Sensor: Redfish Sensor Reading, ReadingType (Temperature (C), Voltage, Rotational (RPM), Power (W), Percent, Frequency (Hz), Humidity...), ReadingUnits: "The units of the reading, thresholds, and other reading-related properties in UCUM c/s format." Exact.
- IETF alternative: RFC 8348 section 7 sensor-data (value, value-type celsius / volts-DC / rpm / watts / percent-RH, value-scale, value-precision, oper-status, units-display). Partial: units are an enum, not UCUM.

### 4.2 Firmware and software inventory
- Redfish SoftwareInventory (Version, SoftwareId, Updateable, Manufacturer, LowestSupportedVersion): "contains an inventory of software components. This can include software components such as BIOS, BMC firmware, firmware for other devices, system drivers, or provider software." Exact for device firmware.
- IETF alternative: RFC 8348 hardware-rev, firmware-rev ("The vendor-specific firmware revision string for the component."), software-rev.
- Installed software on a guest: no Redfish term. See 4.3.

### 4.3 Software identification

| Scheme | Source | What it is | Fit for Portulan |
|---|---|---|---|
| purl | ECMA-427 (purl-spec README) | "A PURL is a URL composed of seven components: scheme:type/namespace/name@version?qualifiers#subpath" | Best cheap fit for "what package is installed" (deb, rpm, apk, docker, npm, cargo). One string. |
| CPE 2.3 | NIST IR 7695 | "defines the logical structure of names for IT product classes" | Fits hardware and firmware products and CVE matching. Heavier. |
| SWID tag | ISO/IEC 19770-2:2015 | "establishes specifications for tagging software to optimize its identification and management." | ISO, but the tag is shipped by the producer. Most equipment ships none. |
| CycloneDX | ECMA-424 (OWASP) | SBOM format. A component carries purl, cpe, swid and a type (application, firmware, device, operating-system, container...). | Useful component-type vocabulary. |
| SPDX | ISO/IEC 5962:2021 (v2.2.1) | "a standard data format for communicating the component and metadata information associated with software packages." | Licensing and packages. Heavier than CycloneDX for inventory. |

ISO formally wins (SWID, SPDX). Practically only purl is a cheap subset. The maintainer decides.

### 4.4 Firewall rule models
- RFC 8519 section 1: "An ACL is a user-ordered set of rules that is used to filter traffic on a networking device. Each rule is represented by an Access Control Entry (ACE)." Terms: acl, ace, matches, actions. Forwarding actions: accept, drop, reject. No term for stateful sessions or zones.
- NAT / port forwarding: RFC 8512 mapping-entry, type static ("The mapping entry is explicitly configured (e.g., via a command-line interface)."), dynamic-implicit, dynamic-explicit. The phrase "port forwarding" does not appear in RFC 8512, 2663 or 4787. Static mapping is the closest term. Partial.

### 4.5 "This service is exposed through a tunnel"
No standard term or relation. Pieces that exist: tunnel (RFC 4949; interface type tunnel in RFC 8343 / 4087; tunnel as a link in RFC 8345 4.4.2), reverse proxy (RFC 9110 3.7), static NAT mapping (RFC 8512), CycloneDX service endpoints and x-trust-boundary. Proposal: a relationship between a service and a network of type tunnel, with the word "relationship" or "requirement" from TOSCA. The composite is flagged as a Portulan concept.

### 4.6 Units (UCUM)
- Section 1: "The purpose is to facilitate unambiguous electronic communication of quantities together with their units." Expressions use 7-bit US-ASCII (section 3).
- Atoms confirmed in the tables: Cel, By ("amount of information"), %, Hz, W, [ppm], /s.
- rpm: no atom found. It can be written /min with an annotation such as {rpm} (annotations "do not contribute to the semantics of the unit").
- Redfish itself uses UCUM, which is consistent.
- Fit: exact for the glossary line "Measures use UCUM unit codes". ISO 80000 / SI as an ISO alternative was not checked.

## 5. Better-fitting standards found

| Standard | For what | Note |
|---|---|---|
| ISO/IEC/IEEE 8802-1Q:2024 (= IEEE 802.1Q) | VLAN, Bridge; member set, untagged set, PVID | ISO adoption, so it outranks IEEE. Normative text unread; the IEEE 802.1Q YANG modules were read (complements §8). |
| RFC 8348 | serial number, firmware rev, uuid, port, chassis, sensors | IETF names for equipment fields. |
| RFC 8512 | NAT static mappings | closest to "expose". |
| RFC 8519 | ACL | as asked. |
| RFC 4949, RFC 9110 3.7, RFC 9499 (obsoletes RFC 8499) | role words: firewall, tunnel, reverse proxy, DNS server types | IETF definitions. |
| RFC 8342 5.3.4 | origin intended / learned | analogue for coverage. |
| ISO/IEC 19770-2, ISO/IEC 5962 | software identification | ISO, heavy. |

## 6. Cautions

1. TOSCA "Service" differs from Portulan "service" (TOSCA 1.3.1).
2. Portulan "link" (relationship) collides with RFC 8345 "link" (physical point-to-point). Consider renaming one.
3. RFC 8345 links are unidirectional (4.4.5).
4. The ISO Redfish edition (v1.13.0) lags the DMTF schemas. Verify before citing ISO for Sensor / Port terms.
5. ISO and IEEE texts (8802-1Q, SWID, SPDX) were not read. Anything attributed to them comes from catalogue abstracts, except the 802.1Q VLAN membership terms, which come from the IEEE-published YANG modules (complements §8), not from the standard's text.

## 7. Verdict per glossary term

| Term | Verdict |
|---|---|
| equipment | partial: Redfish Chassis / ComputerSystem; RFC 8345 node |
| guest | partial: Redfish ComputerSystem Virtual; no container term |
| service | partial: CycloneDX service; not TOSCA |
| network | partial: RFC 8345 network; VLAN from ISO 8802-1Q |
| port | exact: Redfish Port (ISO); RFC 8345 termination point |
| VLAN of a port | partial: RFC 8944 outer-tag for the ID; member set / untagged set / PVID / acceptable-frame supported by the IEEE 802.1Q YANG (complements §8); standard text unread |
| physical link | exact: RFC 8345 link |
| merge | none |
| link | exact word "relationship" (TOSCA), with a collision |
| managed by | exact: Redfish ManagedBy / Manager |
| strong / weak identifier | none; fields from RFC 8348 / Redfish |
| role | partial: TOSCA capability; role words from RFC 4949, 9110, 9499 |
| network placement | partial: RFC 8345 structure, no word |
| coverage degree | none; analogues in RFC 8342 and CycloneDX |
| operation | partial: TOSCA operation / workflow |
| manual step | none |
| unknown | none (word only) |

---

## Changes after review (9 Dec 2026)

Applied from `docs/drafts/review-of-drafts.md` (F35, section 3.3) and `docs/research/complements.md` section 8. Nothing here is a decision.

1. RFC 8499 replaced by RFC 9499 (DNS Terminology, BCP 219, March 2024, "Obsoletes: 8499") in sections 0, 2.2, 5 and 7. RFC 9499 section 6 was re-read on 9 December 2026: "Authoritative server" (quoting RFC 2182 section 2) and "Recursive resolver" are defined there.
2. "VLAN of a port": the UNVERIFIED row for tagged / untagged / PVID now cites the IEEE 802.1Q YANG terms (member set, untagged set, `pvid`, `vlan-transmitted`, `acceptable-frame`), with the caveat that the standard's text is still unread. Sections 0, 1, 5, 6 and 7 updated to match.
