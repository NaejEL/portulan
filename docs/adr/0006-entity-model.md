# 0006. Entity model: entities, links, roles

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Amended by: ADR 0019 (coverage degree for every entity)

## Context

Several modules see the same things from different angles: a hypervisor sees a guest, the guest's own collector sees itself, a firewall sees its address. The model must tell kinds of entity apart, combine the views, and describe infrastructures it cannot fully see.

## Decision

### Entity types

Four types, not to be confused (see `docs/glossary.md`):

- **equipment**: physical equipment (a hypervisor node, a router, a firewall);
- **guest**: a virtual machine or a container, hosted by an equipment;
- **service**: an application running in a guest or on an equipment;
- **network**: a VLAN, a tunnel.

### Merging and linking

- These are two different operations:
  - **merging**: two modules see the same entity;
  - **linking**: two different entities are related (a service runs in a guest), with no merge.
- Both are **automatic**, based on identifiers the modules supply (MAC address, IP address, host name, machine identifier, serial number). The user only corrects them.
- A **strong** identifier is enough on its own to merge. **Weak** identifiers merge only when there is no ambiguity.
  - Strong: machine identifier, serial number.
  - Weak: MAC address (can be cloned or virtual), IP address (changes, NAT), host name (duplicates).
- One module may describe many entities it does not run on, linked to it by **managed by** (e.g. a controller managing access points, a cluster API managing nodes).

### Roles and placement

- From the first version on, the contract carries:
  - common **roles** (firewall, hypervisor, DNS, reverse proxy, tunnel, switch…), with standard actions per role;
  - the **network placement** of entities.

  This holds even if the first version does not act.
- **Operations** (e.g. "expose a service") are written against roles, never against a module.
- The contract assumes nothing about how a module reaches its target: HTTP, SSH command line, SNMP or anything else.
- The vocabulary covers switching: ports, the VLAN of each port, and physical links between ports.

### Partial knowledge

- Entities can be **deduced** from what machines see (their gateway, where their DHCP lease comes from). The product must be useful to someone whose main network node is an ISP box with no module.
- Each equipment has a **coverage degree**, one of:
  1. declared;
  2. seen from outside;
  3. module in read;
  4. module with roles.
- A **manual step** is a step like any other in an operation's plan.
- **"Unknown" is a valid answer** when an opaque device sits on a path.

### Reference topologies

A bench of reference topologies guards against "it works on my topology". It holds at least:

- a flat network behind an ISP box;
- a firewall with VLANs;
- two sites linked by a tunnel;
- no hypervisor;
- an all-UniFi network;
- a managed network of a closed brand.

The list can grow.

## Consequences

- Every feature is checked against the reference topologies, not only against one installation.
- The vocabulary for these terms follows ADR 0010.
