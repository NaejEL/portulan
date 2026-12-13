# opnsense_netflow

Receives the NetFlow version 9 flow records that an OPNsense firewall pushes to Portulan, and reads the firewall's capture settings. Portulan changes nothing on the firewall; the module sends `GET` requests only.

## What to switch on in OPNsense

Everything is done in OPNsense's own pages. Portulan writes nothing to the firewall.

In *Reporting > NetFlow*:

- the interfaces to capture;
- the version: `v9`. Version `v5` (and IPFIX, which OPNsense does not offer here) is not read: such an export is counted in `netflow.packets_not_version_9` and gives no record;
- the destination `address:port`: the host and port chosen when listening was enabled in Portulan (the module proposes port 2055).

OPNsense sends its templates again every 600 seconds or 500 packets. After Portulan starts, or after the saved templates are lost, the records that arrive before the next templates cannot be read. They are counted in `netflow.flowsets_without_template`, not recovered.

## What it reports

- `flow_record`, an event dataset kept for 7 days: for each flow the first and last instants (to the second), the two addresses, the ports, the protocol, the TCP flags, the octets, the packets, the exporter, the observation domain (what RFC 3954 calls the Source ID) and the two interface indexes as sent. When the firewall's interfaces can be read, each index also gets a role (`interface`, `no_receiving_interface`, `local_delivery`, `unmapped`) and, for an interface, its identifier and device.
- `netflow.packets_not_version_9`, `netflow.flowsets_without_template` and `netflow.packets_malformed`: what was not decoded in the batch, said and never hidden.
- The capture settings: the version selected (`netflow.version`), the two timeouts, and for each captured interface whether it is captured on ingress and on egress, whether it exports anything of its own and, for a VLAN, its parent device.

Every text taken from the firewall or from a datagram is untrusted text: it is wrapped, and never read as an instruction.

## Privileges

Receiving flows needs no privilege: nothing is requested. Two more privileges are options, each of which can be left out. Without them the flow records are still returned, with their raw interface indexes.

- **Status: Interfaces** lets the module read the interface names and the kernel indexes (`/api/interfaces/overview/interfaces_info/1`). WARNING: this privilege also admits `reloadInterface`, an action that changes the firewall.
- **Diagnostics: Netflow configuration** lets the module read the capture settings (`/api/diagnostics/netflow/getconfig`). WARNING: this privilege also admits `setconfig` and `reconfigure`, actions that change the firewall.

The module sends `GET` requests only and never calls these actions. Only the declared methods keep it from calling them: the key itself can.

## Things to know

- The streams travel in clear. NetFlow over UDP is not encrypted, and the check on the sender's address is not authentication.
- Octets summed over flow records over-count. With every interface captured, a translated packet is exported twice (once as it arrived and once translated), and a VLAN's packet is exported again by its parent interface. Nothing in the data marks which records are copies. Do not read a sum as a volume.
- The records carry no direction, no sampling rate and no application.
- Kernel interface indexes can change when the firewall restarts or its interfaces change. The map is read once for each batch that holds records, so a record is mapped with the map in force about when it arrived.
- An interface with no Ethernet address (a tunnel, for example) exports nothing of its own.

## Not verified

UNVERIFIED: the shapes of `interfaces_info` and of `getconfig` are read in the OPNsense source and not all observed live. The module's decoder is written from RFC 3954 and from the templates observed on one firewall; a template with more than 128 fields, or with a field of length 0, is not read.

Recorded answers in `testdata/` are written from the specification, with documentation addresses and invented names. None is a capture.

## Tests

```sh
portulan module test modules/opnsense_netflow
```
