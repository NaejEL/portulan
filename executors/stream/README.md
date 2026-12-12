# Reference stream receiver (capability `streams`)

`portulan-executor-stream` is a Rust executor that runs next to the core, listens on the UDP and TCP ports that its local policy names, and hands the messages it receives to the core as they came. It decodes nothing: it holds no knowledge of any message format, protocol or product. What a message means is a module's matter (ADR 0041, ADR 0042).

It implements the base level of `docs/protocol/executor-base.md` (rules `EB-n`) and the capability described in `docs/protocol/executor-streams.md` (rules `ES-n`), which are authoritative. The core generates the policy; the user never edits it (ADR 0008).

## Usage

```sh
portulan-executor-stream [--policy PATH] [--log PATH] [--max-request BYTES]
```

| Option | Meaning |
|---|---|
| `--policy PATH` | The local policy. Default `/etc/portulan/policy.json`. |
| `--log PATH` | The log file. It overrides the policy's `log.path`. |
| `--max-request BYTES` | The request limit. Default 65 536. A smaller value is raised to 65 536 (EB-20). |

The process opens its listeners, writes a `hello`, then one answer line for each input line until its input closes. The configuration comes only from these options; the environment is not read.

## Policy

```json
{
  "policy_version": "0.1",
  "posture": "observation_only",
  "limits": { "max_buffer_messages": 50000, "max_buffer_bytes": 33554432, "max_items": 500, "max_answer_bytes": 4194304 },
  "log": { "path": "/var/log/portulan/executor-stream.log", "max_bytes": 65536, "keep": 2 },
  "listeners": [
    { "name": "push-udp", "transport": "udp", "bind": "192.0.2.10", "port": 5514, "framing": "datagram" },
    { "name": "push-tcp", "transport": "tcp", "bind": "198.51.100.10", "port": 5515, "framing": "lines_or_octet_counted" },
    { "name": "push-tcp6", "transport": "tcp", "bind": "2001:db8::10", "port": 5516, "framing": "octet_counted" }
  ],
  "senders": [
    { "name": "gateway-a", "addresses": ["192.0.2.1", "203.0.113.1", "2001:db8::1"] }
  ],
  "capabilities": [
    { "name": "example_push/messages", "kind": "collect",
      "steps": [ { "listen": { "listeners": ["push-udp", "push-tcp", "push-tcp6"], "senders": ["gateway-a"], "as": "base64" } } ] }
  ]
}
```

- `listeners`: `transport` is `udp` or `tcp`; `bind` is an IP literal; `port` is 1 to 65535; `framing` is `datagram` (UDP only), or `lines`, `octet_counted` or `lines_or_octet_counted` (TCP only).
- `senders`: the source addresses that are accepted, in named entries. A request names one entry as its `target`.
- A `listen` step names listeners and senders and says whether messages are returned as `text` or as `base64`. A `listen` capability has no other step and no `params`.
- The steps `read_file` and `run` (an argument list, never a shell) with the four extractors work as in the base.
- An unknown key, a value of the wrong type, an out-of-range value or a duplicate key makes the whole policy invalid, and the executor then fails closed and opens no socket.

## What is exposed

Each listener is a port open on the host that runs the executor. The listener takes connections and datagrams from any address that the host's network lets through; the sender check then drops everything that does not come from a declared address.

- The sender check is a source-address check. It does **not** authenticate the sender: a forged source address on the same segment passes it (ADR 0041).
- What is received travels in clear on the network. The executor offers no TLS (ADR 0011).
- The process holds no credential, has no access to the vault or the database, never connects out and never sends (ADR 0042). The stream-receiving part reads no file; the base steps `read_file` and `run` do what the base profile says.
- Everything in a message is untrusted text. The executor returns it as plain values (as `text` under the base text rules, or as Base64); the core and the module wrap what they keep (ADR 0028).

## Limits

| Limit | Default and ceiling |
|---|---|
| One UDP datagram | 65 535 octets |
| One TCP message | 64 KiB (`max_message_bytes`); a longer one closes its connection |
| TCP connections for each listener | 16 (`max_connections`); more are closed |
| Silence on a TCP connection | 10 minutes (`idle_timeout_s`) |
| One buffer (one capability, one sender) | 50 000 messages or 32 MiB (`max_buffer_messages`, `max_buffer_bytes`); a message that finds it full is dropped and counted |
| One answer | 500 items or 4 MiB (`max_items`, `max_answer_bytes`) |

Nothing is kept across a restart: a new `epoch` tells the core that the receiver restarted.

## Supply chain

The crate has no registry dependency. Sockets, threads and time come from the standard library; the strict JSON reader and writer, SHA-256 and Base64 are in the crate. `unsafe` is denied by the workspace. The tests run in the offline container with `bash tools/supply-chain/build.sh`; they bind only to loopback addresses.
