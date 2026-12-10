# Glossary

Terms of the entity model (ADR 0006, amended by ADR 0019).

Per ADR 0010, each term must eventually come from a standard: ISO first, then IETF, then another recognised standards body, then common open-source usage, and as a last resort a Portulan term flagged as such.

**No term below has been checked against its candidate source yet** (open question U2). The "Candidate source" column says where to look first. It is not an adoption.

## Entities

| Term (working) | Meaning in Portulan | Candidate source (unchecked) |
|---|---|---|
| equipment | Physical equipment: a hypervisor node, a router, a firewall. | Redfish / ISO/IEC 30115 (chassis, systems); RFC 8345 "node" for its network view. |
| guest | A virtual machine or container, hosted by an equipment. | TOSCA (compute node with a "hosted on" relationship); open-source usage ("guest", "domain", "instance"). |
| service | An application running in a guest or on an equipment. | TOSCA (software component); open-source usage. |
| network | A VLAN, a tunnel. | IETF RFC 8345 "network"; VLAN from IEEE 802.1Q. |
| port | A port of an equipment, in the switching sense. | IETF RFC 8345 "termination point"; Redfish "port". |
| VLAN of a port | The VLAN membership (tagged or untagged) of a port. | IEEE 802.1Q. |
| physical link | A cable or radio link between two ports. | IETF RFC 8345 "link". |

## Relationships and operations

| Term (working) | Meaning in Portulan | Candidate source (unchecked) |
|---|---|---|
| merge | Two modules see the same entity; their views become one entity. | Open-source usage in inventory tools (reconciliation, deduplication); to be checked. |
| link | A relationship between two different entities (e.g. a service runs in a guest), with no merge. | TOSCA relationships (hosted on, depends on, connects to); RFC 8345 supporting relationships. |
| managed by | A link from entities to the module or controller that describes them without running on them (e.g. a controller managing access points). | To be found; otherwise a Portulan term. |
| strong / weak identifier | An identifier that is enough on its own to merge / that merges only without ambiguity. Strong: machine identifier, serial number. Weak: MAC address, IP address, host name (ADR 0006). | To be found; otherwise a Portulan term. |
| role | A function an entity fulfils (firewall, hypervisor, DNS, reverse proxy, tunnel, switch…), with standard actions. | TOSCA capabilities. |
| network placement | Where an entity sits in the network: which networks, ports and links. | IETF RFC 8345. |
| coverage degree | How well Portulan sees an entity of any type (ADR 0019): declared; seen from outside; module in read; module with roles. Each module declares the degree it brings (ADR 0028). | Probably a Portulan term, to be flagged. |
| operation | A sequence of steps, written against roles, that carries out an intention (ADR 0007). | TOSCA workflows; open-source usage ("playbook", "runbook"). |
| manual step | A step of an operation that the user carries out by hand. | Open-source usage; to be checked. |
| unknown | A valid answer when an opaque device sits on a path. | Portulan state, to be flagged. |

## Units

Measures use a closed list of UCUM unit codes (ADR 0028). The list itself is not fixed by an ADR yet, and the codes have not been checked against the UCUM specification (open question U2).
