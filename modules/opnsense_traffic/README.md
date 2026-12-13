# opnsense_traffic

Samples the traffic between pairs of addresses on the interfaces of an OPNsense firewall, read over its HTTP API. The module sends `GET` requests only. Portulan changes nothing on the firewall.

## What to switch on in OPNsense

Nothing. The module reads `/api/diagnostics/traffic/interface` to learn the interfaces and `/api/diagnostics/traffic/top/<interface>` to sample each one. Give the API key the privilege below.

## Privilege

**Reporting: Traffic.** It admits the paths under `/api/diagnostics/traffic/`, whose controller has three actions, none of which writes. Without it every request is refused and the module reports nothing.

## What it reports

Two datasets of events, kept for 7 days, one sample for each interface and run (every minute by default):

- `interface_endpoint_sample`: for each local address seen, the rates (bytes per second) and the cumulative bytes inbound and outbound.
- `interface_endpoint_pair_sample`: for each peer of a local address, the rate and the bytes the peer sent to it. The outbound figures of the local address are a total over its peers: a pair record carries them only when the address has exactly one peer.

Every record has `sample_duration` of 2 seconds and the instant the run was collected.

An interface that could not be sampled (the request failed or was refused, the answer was empty, the capture timed out) gives no record. An interface with no traffic gives no record either. No record is made of a zero that was not measured.

When no interface at all could be sampled (every request refused, failed, timed out, answered `[]`, keyed by another name or with a status other than `ok`, or no identifier to ask), the entity lists `records.interface_endpoint_pair_sample` in `not_provided`. A sampled interface that holds no traffic gives no record and is not listed.

At most 16 interfaces are sampled in a run, one request each, in sorted order.

## Things to know

- A sample covers two seconds of each interface, once a minute. Every figure describes those two seconds and nothing between two runs: this is not a count of all traffic. Bytes are never extrapolated.
- The firewall runs a capture of two seconds for each interface a request names, so a run holds the firewall for about two seconds for each interface.
- No port and no protocol is known: the samples are per pair of addresses.
- The cumulative bytes of a pair are what the peer sent to the local address during the sample.
- The names of the interfaces are identifiers (`lan`, `wan`, `opt1`), not the devices. A name that is not an identifier is never requested.

## Not verified

UNVERIFIED (not measured): whether the output of the capture stops at ten lines for each interface, whether a rate unit of `Kb` is 1000 or 1024 bits, and which end is the record's address when both ends are local. The rates may be slightly wrong and the list incomplete. The shape of `traffic/top` is read in the OPNsense source.

Recorded answers in `testdata/` are written from the specification, with documentation addresses and invented names. None is a capture.

## Tests

```sh
portulan module test modules/opnsense_traffic
```
