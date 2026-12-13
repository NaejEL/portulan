# opnsense_syslog

Receives the syslog messages that an OPNsense firewall pushes to Portulan, and reads the filter log (`filterlog`) among them. The module sends no request to the firewall and holds no credential. Portulan changes nothing on the firewall.

## What to switch on in OPNsense

Everything is done in OPNsense's own pages. Portulan writes nothing to the firewall.

In *System > Settings > Logging*, tab *Remote*, add a destination:

- transport: TCP or UDP (the module accepts both);
- applications: `filterlog` to send the filter log only, or none to send every program's lines;
- host and port: the ones chosen when listening was enabled in Portulan (the module proposes port 5514, which needs no privilege on the host that receives);
- the `rfc5424` option **on**. With it off, which is OPNsense's default, a message is RFC 3164: it carries no year and no time zone, and the module dates it by the instant Portulan received it (`time_source` is then `received`).

For the filter log, also switch on logging in the firewall rules whose packets you want to see.

## What it reports

Two datasets of events, kept for 7 days:

- `filter_log`: one record for each `filterlog` message that holds a filter-log record: the instant, the device, the action (`pass`, `block`, `reject`, `unknown`), the direction, the IP version, the protocol, the two addresses, the two ports (TCP and UDP), the length, the reason, the rule identifier (`rid`, or the identifier appended to a record whose `rid` is `0`), and for IPv4 the packet identifier and for TCP the sequence number. A value that is empty or does not parse is absent, never 0.
- `syslog_message`: one record for every other message that has a priority: facility, severity, host name, program name, process identifier and message, with the instant.

A message with no priority gives no record. A `filterlog` message that is not a filter-log record (fewer than nine fields, an IP version other than 4 or 6, no address) gives no record at all.

Every text taken from a message is untrusted text: it is wrapped, and never read as an instruction.

## Privilege

None. The module receives; it asks the firewall for nothing, so its key needs no privilege and the module needs no key.

## Things to know

- The streams travel in clear. Syslog over TCP or UDP is not encrypted, and the check on the sender's address is not authentication: anyone who can reach the port and forge the source address can send messages. Use a network you trust.
- The filter log holds only the packets that matched a rule with logging on and crossed the firewall. It is not a record of all traffic.
- Syslog over UDP loses messages without saying so. A gap in the records is not proof that nothing happened.
- An RFC 3164 message is dated by its reception, up to one drain interval after the packet when Portulan buffers.
- With no application chosen on the firewall's destination, every program's lines are sent, decoded and stored as `syslog_message`.

## Not verified

UNVERIFIED: the remote syslog format and framing are read in the OPNsense source (`OPNsense/Syslog/Syslog.xml`), not received on a live firewall. A header or framing that differs shows as `syslog_message` records with no program name, or as no `filter_log` record at all.

Recorded answers in `testdata/` are written from the specification, with documentation addresses and invented names. None is a capture.

## Tests

```sh
portulan module test modules/opnsense_syslog
```
