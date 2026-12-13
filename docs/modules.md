# Writing a module

A module teaches Portulan to read one kind of equipment or application (ADR 0004). It is a directory of plain files: a manifest, an optional script and its tests. A module holds no Rust code. The core knows no module and no name that a module reports: the manifest declares them, and the loader checks names for their form only (ADR 0030). The example `core/tests/modules/example_appliance/` is the reference; its appliance is fictional.

The runtime is the `portulan-core` crate (`core/`): the manifest loader, the declarative mappings, a bounded JavaScript engine (QuickJS through the `rquickjs` crate, ADR 0030) and the `portulan module test` subcommand.

## Directory

```text
<module>/
  manifest.yaml | manifest.json   exactly one of the two
  script.js                       optional, named by the manifest's `script` key
  testdata/                       recorded answers, one JSON file each
  tests/                          *.test.js files
```

- The directory name is the module name.
- Every file is a plain file. A symbolic link, a directory in place of a file and a special file are refused. A `testdata/` or `tests/` folder that is a symbolic link is not followed: it counts as empty.
- Size caps: manifest 256 KiB, script 1 MiB, each file of `testdata/` 8 MiB.
- The `script` value is a plain file name: no `/`, no `\`, no `..`.
- A manifest that is not UTF-8 is refused. A module directory holds no file named `*.rs`, `Cargo.toml` or `Cargo.lock`.
- Loading sends nothing: it starts no executor, no request and no schedule.
- A shipped module and a third-party module have the same format. When both claim one name, the shipped module loads and the other is refused with `name_collision` (ADR 0032).

## Manifest

The manifest is YAML or JSON and is read strictly: an unknown key, a duplicate key, a missing required key, a value of the wrong type and any data after the JSON value are refused with `manifest_invalid`. YAML is read as YAML 1.2 plain scalars (`no` is a string). Anchors, aliases, tags, the merge key `<<` and several documents are refused.

Top-level keys: `manifest_version` (the integer `1`), `name`, `version`, `description`, `script`, `coverage`, `touches` and `collections`.

- `name` is lower case letters, digits and underscores, starting with a letter, and equals the directory name.
- `coverage` maps an entity type to the degree of coverage that this module claims for it (SPEC-core-model-and-collector-output). A script cannot report another degree.
- `touches` declares everything the module touches, so that the user can see it before activating the module (ADR 0004):
  - `files_read`: absolute paths;
  - `commands_run`: argument vectors;
  - `http`: `{method, path}` pairs, with the optional `destination` and `stream` of the request;
  - `listens`: `{transports, framing, as}` entries, what the module makes the host listen for;
  - `credentials`: `{kind, read_only, header}`. `read_only` is a boolean and is `true` when absent. `header` is `{name, prefix, form}` where `name` is an RFC 9110 field name and `form` is `value` or `basic`;
  - `internet`: `{name, base_url}` destinations, with `base_url` starting with `https://`;
  - `installs`: `{path, content}` entries that the enrolment writes on a target.
- Each request of a collection must appear in `touches`, or the module is refused with `touches_incomplete`.
- The loader judges nothing about `touches`. It sends nothing, and it holds no list of accepted request methods: the executor decides (ADR 0034). The listing shows the declared methods and `opt_in_methods`, the methods other than `GET`, which the user must accept explicitly (ADR 0037).

## Collections

A collection is one request and what comes back from it. Keys:

- `name`, in the grammar of module names;
- `capability`: `base`, `http` or `streams` (ADR 0025). `streams` is for a collection that listens, and only for it;
- `request`: exactly one of `read_file` (an absolute path), `run` (an argument vector), `http` (`{method, path}` with an upper case `method` of 1 to 16 letters, and the optional `destination` and `stream`) or `listen` (see "Pushed streams and events");
- `extract`: `whole`, `line`, `field` or `key_value`, with arguments checked for type only;
- `decode`: `json` or `text`;
- `interval` and `stale_after`: a positive integer and one of `s`, `min`, `h`, `d`, from 10 s to 7 d;
- `parameters`: a list of `{name, type}` where `type` is `integer`, or `string` with an anchored `pattern`;
- `returns`: what the collection may report: `measures` (name and unit), `states` (name, type, and the words of a `word`), `datasets` (name and fields, and `event` for a dataset of events), `links` (types), `identifier_schemes` (those beyond the five of ADR 0006) and `software` (levels);
- exactly one of `map`, a script function of the same name, or `request_only: true`.

### What the scheduler does with `interval` and `stale_after`

The core's scheduler (see [`collection-and-storage.md`](collection-and-storage.md)) runs every collection that is not `request_only`, for each enabled source of an active module, every `interval`. A collection that declares no `interval` runs every 15 minutes. A source may override the interval of one of its collections, with the same grammar and bounds; the manifest's value then stays in force for the other sources.

`stale_after` says how old the data of a collection may be while its source still answers. It is compared with the `data_time` of the output (below): when the age exceeds `stale_after`, the collection is `stale` (ADR 0020). A collection with no `stale_after`, or an output with no `data_time`, is never stale.

### `data_time`

A script may add one top-level key beside `entities` and `links`: `data_time`, an RFC 3339 UTC timestamp saying when the data itself was produced, for a source that reports its own data time. The core compares it with the instant the answer arrived. A `data_time` later than that instant ends the run in an error, with the code `data_time_in_future`. A module that has no such timestamp leaves it out.

### The target's address: `target` and `target_admin`

A script does not know the address of its target. The core adds it when it stores a document, through two document-local entity keys (Portulan terms, proposed):

- an `equipment` entity with the key `target` is the equipment the source reads. The core adds to it the identifier `ip_address` or `hostname` that the source's address gives;
- a `service` entity with the key `target_admin` is the service served at the address the source reads. The core stores the source's base URL as its administration address.

The `target` entities of one source are one entity, whichever collection reported them. The core reads no other key.

A `request_only` collection has no `returns`, no `map` and no script function: only a script reaches it, through `host.collect` (ADR 0032). A `stream` read is a server-sent event stream with `events` from 1 to 64, `within_seconds` from 1 to 30 and `discard` from 0 to 8; such a collection has `decode: text` and the extractor `whole`.

## Mapping forms

A collection with `map` is served with no script. The set of forms is fixed: adding one takes a change to the specification, so that it never becomes a query language (ADR 0027). A mapping produces exactly one entity and requires `decode: json`. Each `from` is an RFC 6901 JSON Pointer into the decoded answer. A value that the pointer does not reach is absent and is listed in `not_provided`; a value of the wrong JSON type ends the call in `input_invalid`.

The keys, by level:

- `entity_type` and `name` of `map`; `name` is `{from}`;
- `identifiers`: a list of `{scheme, from}`;
- `measures`: a list of `{name, from, unit}`;
- `states`: a list of `{name, type, from}`, plus `words` for a `word`;
- `software`: a list of `{level, name, installed_version, latest_version}`;
- `from` reads a pointer;
- `scheme` names an identifier scheme;
- `unit` repeats the declared unit;
- `type` is the declared value type;
- `words` maps a raw value to a declared word;
- `level` is a software level;
- `value` is a constant string, only for a software `name`;
- `installed_version` and `latest_version` are `{from}`.

The list above is the whole set:

- `entity_type`
- `name`
- `identifiers`
- `measures`
- `states`
- `software`
- `from`
- `scheme`
- `unit`
- `type`
- `words`
- `level`
- `installed_version`
- `latest_version`
- `value`

An expression, a sum, a condition, an iteration, a template or a function is refused with `mapping_invalid`. So is a pointer without a leading `/` or with `~` before anything but `0` and `1`, a measure or state that `returns` does not declare, and a `words` entry that targets an undeclared word.

## Script

A script assigns one function per script-served collection:

```js
exports.memory = function (host, input) {
  return { entities: [ /* ... */ ] };
};
```

- `input` holds the answer of the collection's own request: `items` (each `{value}`, plus `path` for a file read), `text` and, for `decode: json`, `json` when there is exactly one item, `exit_code` when the executor reported one, `sample` for a stream read, and `parameters`, the checked values of the collection (`{}` when it declares none). Every `value`, `path` and `text` is untrusted text, wrapped as an envelope (ADR 0028).
- An answer that was truncated or timed out never reaches the function: the call ends in `answer_truncated` or `answer_timed_out`.
- The function returns `{entities, links}` synchronously. A Promise is refused. Every text it reports is an envelope that comes from `host.untrusted`, with the provenance of the collection that the function serves.
- The runtime sets `module`, `collection` and `collected_at`, and checks the document against what this collection declares in `returns` and `coverage`. A document that does not pass is refused whole, with `output_invalid`.
- A returned value must be plain data: `undefined`, a function, `NaN`, `Infinity`, a BigInt, a cycle and a class instance are refused.
- No state survives a call: each call runs in a fresh engine. A collection that listens is the one exception, and only through the `state` it returns (see "Pushed streams and events"); its `input` is not the one described above.

## Host API

`host` is frozen and holds exactly:

- `untrusted`
- `collect`
- `collected_at`
- `module`
- `collection`

`host.untrusted(text)` returns `{untrusted_text, provenance: {module, collection}}`. `host.collected_at` is an RFC 3339 UTC string. There is no logging function.

`host.collect(name, parameters)` requests another collection of the same manifest, through the caller's `CollectionRunner`, and returns synchronously one of:

- `{outcome: "collected", text, items}` plus `json` when that collection has `decode: json`, plus `exit_code` and `sample` when the executor gave them;
- `{outcome: "refused", code}` when the executor's policy refuses;
- `{outcome: "failed", code}` when the executor reports an error or the answer does not pass the runtime's checks (`input_invalid`, `answer_too_large`, `answer_invalid`, `answer_truncated`, `answer_timed_out`).

A refusal and a failure are data: the script decides what is not provided. Three faults are not data and end the call, whatever a `try`/`catch` does: a name the manifest does not declare (`request_undeclared`), parameters that do not match the declaration (`request_parameters_invalid`) and a request beyond the limit (`request_limit_exceeded`). Once a fault has happened, every later `host.collect` call of that call is refused at once and reaches no runner. The checks of the parameters (the patterns) run in the script's own time, not in the waiting time. Requesting a collection never runs its script, so there is no recursion.

## Globals

A script sees the ECMAScript built-ins that QuickJS defines, without `Math.random` and without QuickJS's own `InternalError` (which is not ECMAScript, and which the host uses to tell an exhausted heap from a thrown message), plus `exports`. `Date.now()` and an argument-less `new Date()` return `host.collected_at`. `eval` and `Function` stay, since they do no I/O. There is no `require`, `import`, `std`, `os`, `print`, `console`, `fetch` or timer, and a dynamic `import()` loads nothing. The exact list of `Object.getOwnPropertyNames(globalThis)`:

- `AggregateError`
- `Array`
- `ArrayBuffer`
- `AsyncDisposableStack`
- `Atomics`
- `BigInt`
- `BigInt64Array`
- `BigUint64Array`
- `Boolean`
- `DataView`
- `Date`
- `DisposableStack`
- `Error`
- `EvalError`
- `FinalizationRegistry`
- `Float16Array`
- `Float32Array`
- `Float64Array`
- `Function`
- `Infinity`
- `Int16Array`
- `Int32Array`
- `Int8Array`
- `Iterator`
- `JSON`
- `Map`
- `Math`
- `NaN`
- `Number`
- `Object`
- `Promise`
- `Proxy`
- `RangeError`
- `ReferenceError`
- `Reflect`
- `RegExp`
- `Set`
- `SharedArrayBuffer`
- `String`
- `SuppressedError`
- `Symbol`
- `SyntaxError`
- `TypeError`
- `URIError`
- `Uint16Array`
- `Uint32Array`
- `Uint8Array`
- `Uint8ClampedArray`
- `WeakMap`
- `WeakRef`
- `WeakSet`
- `decodeURI`
- `decodeURIComponent`
- `encodeURI`
- `encodeURIComponent`
- `escape`
- `eval`
- `exports`
- `globalThis`
- `isFinite`
- `isNaN`
- `parseFloat`
- `parseInt`
- `queueMicrotask`
- `undefined`
- `unescape`

`queueMicrotask` runs its callback before the call ends, within the same bounds. A test file sees these names and `test`.

## Bounds

Every call, and the load of a script, runs in the same process with these bounds:

- 32 MiB of heap;
- 512 KiB of stack;
- 2 s of the script's own time. The time that `host.collect` spends waiting for an answer is not counted;
- 100 requests per call;
- 8 MiB for each requested answer;
- 10 s for each test of `portulan module test`.

The engine runs inside the core's process. A call that exceeds a bound ends in an outcome; the next call on the same module is not affected.

## Outcomes

A call ends in exactly one outcome:

- `ok`
- `input_invalid`
- `output_invalid`
- `script_failed`
- `script_timeout`
- `script_memory_exceeded`
- `request_undeclared`
- `request_parameters_invalid`
- `request_limit_exceeded`
- `answer_truncated`
- `answer_timed_out`

## Refusals

A module that fails to load is refused with one code, and the other modules still load:

- `manifest_missing`
- `manifest_ambiguous`
- `manifest_unreadable`
- `manifest_invalid`
- `unsupported_manifest_version`
- `name_invalid`
- `name_mismatch`
- `name_collision`
- `coverage_invalid`
- `collection_invalid`
- `touches_incomplete`
- `returns_invalid`
- `mapping_invalid`
- `script_missing`
- `script_does_not_compile`
- `script_missing_function`

A refusal detail is a short text with its control characters removed. It can quote what the module's own files say: a name, an unknown key, or the message of an error that the script raised while loading. All of this is untrusted text. A file that is refused because it is a symbolic link, is too large or is not a plain file is never read for the detail, so its content is never quoted.

## Pushed streams and events

Some equipment pushes messages to the host instead of answering a request: log lines, flow records, datagrams. A module reads such messages with a collection that listens (ADR 0004, ADR 0042). Neither the core nor the receiver that listens decodes a message: the receiver cuts the bytes into messages and hands each one over as it came, and the module's script decodes it. What is specific to a protocol or a product stays in the module. The example `core/tests/modules/example_receiver/` is the reference; its appliance is fictional.

The terms below are taken from ADR 0004 (pushed streams, listen), from RFC 5424 ("event message") and from common open-source usage (event, state). They are proposed under ADR 0010 and are not in `docs/glossary.md`.

### The `listen` request

A collection that listens has `request: {listen: {transports, framing, as, proposed_port}}`:

- `transports`: a non-empty list of words, each `[a-z][a-z0-9_]{0,31}`, with no repeated word;
- `framing`: optional, one word of the same form;
- `as`: `text` or `base64`, how the receiver gives each message to the script;
- `proposed_port`: optional, an integer from 1024 to 65535. It is a suggestion shown to the user, not a setting.

The loader checks the form of these words and nothing else. The words that an executor accepts are that executor's: the core holds no list of transports, framings or protocols. A collection that listens has `capability: streams`, `decode: text`, the extractor `whole` and no `parameters`, and it is served by the script function of its name. A `map` or `request_only` is refused with `collection_invalid`, and so is `capability: streams` on any other kind of request. It may have `interval`, which is how often the core asks the receiver for what arrived, and `stale_after`.

### `touches.listens`

`touches.listens` is a list of `{transports, framing, as}` entries. Every `listen` request must appear in it and every entry must be used by a request, or the module is refused with `touches_incomplete`. An entry matches a request when the transports (as a set), the framing and `as` are the same. The listing of a loaded module gives, for each request, its transports (sorted), framing, `as` and proposed port, so that what a module makes the host listen for is shown before the user activates it.

### Datasets of events

A dataset that holds things that happen (a logged packet, a flow record, one traffic sample) declares `event: {time, keep_for}` beside its `fields`:

- `time` names a field of the dataset whose type is `timestamp`: the instant of each record;
- `keep_for` is optional, a span written like `interval` (`<n>h` or `<n>d`), from `1h` to `400d`.

Anything else is refused with `returns_invalid`. A record of an event dataset must carry its time field: a record without it is refused with `output_invalid`, and the detail names the dataset and the field. Any collection may return an event dataset, whatever its request kind. This section only declares them: keeping events and deleting them after `keep_for` belong to the ingestion of streams.

### What the script receives

- `input.items`: one item for each message the receiver returned, in order. Each is `{value}`, and `value` is a plain string: the message as JSON text, with `text` or `data` (Base64) according to `as`, and `listener`, `transport`, `sender` and `received_at`. The script parses it itself. The runtime reads nothing in it. `input.text` and `input.json` are absent, even with one item.
- `input.stream`: `{epoch, first, last}`, copied from the receiver's `stream` object, when the receiver gave one.
- `input.state`: what the function returned as `state` at its previous successful call for the same source and collection, or `null`.
- `input.parameters`: an empty object.

The function runs even with no item. It returns an ordinary collector output. A message it cannot decode is its own matter: it skips the item, or throws and the call ends in `script_failed`. The runtime never drops an item on its own.

Every string taken from a message is untrusted text, and it is wrapped with `host.untrusted` before the function returns it (ADR 0028). Unlike the items of other collections, an item here is not wrapped for the script: the value is a plain string that the script parses.

### State

A function of a collection that listens may return, beside `entities`, a member `state`: any JSON value whose serialised form is at most 256 KiB. The runtime removes it from the output before the validation and hands it back to its caller with the outcome. The caller keeps it and gives it back at the next call as `input.state`. The runtime does not read, check or change it. A `state` over the bound or that is not plain JSON data ends the call with `output_invalid`, and so does a `state` returned by a collection that does not listen: state serves the decoding of a stream, it is not a general memory. A function that returns no `state` leaves none, and `input.state` is `null` the next time.

A decoder needs this when a message cannot be read alone, for instance a data message whose layout was sent earlier in another message. A call that fails keeps the previous state. A module must decode correctly from `null`, which is what it gets after a first start.

### Decoding Base64 in a script

The runtime offers no decoder: the module carries its own. This function turns Base64 with padding (RFC 4648 section 4) into a `Uint8Array`, or into `null` when the text is not Base64:

```js
const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
// One entry for each UTF-16 code unit: -1 marks what is not in the alphabet.
const SEXTET = new Int8Array(65536).fill(-1);
for (let i = 0; i < ALPHABET.length; i++) {
  SEXTET[ALPHABET.charCodeAt(i)] = i;
}

// Four characters make three octets. A group that holds a character outside the
// alphabet makes a negative number, since -1 has every bit set.
function decodeBase64(text) {
  const padding = text.endsWith("==") ? 2 : text.endsWith("=") ? 1 : 0;
  const length = text.length - padding;
  if (length % 4 === 1) {
    return null;
  }
  const bytes = new Uint8Array(Math.floor((length * 3) / 4));
  const whole = length - (length % 4);
  let at = 0;
  let i = 0;
  for (; i < whole; i += 4) {
    const group =
      (SEXTET[text.charCodeAt(i)] << 18) |
      (SEXTET[text.charCodeAt(i + 1)] << 12) |
      (SEXTET[text.charCodeAt(i + 2)] << 6) |
      SEXTET[text.charCodeAt(i + 3)];
    if (group < 0) {
      return null;
    }
    bytes[at++] = group >> 16;
    bytes[at++] = (group >> 8) & 0xff;
    bytes[at++] = group & 0xff;
  }
  if (length - whole > 1) {
    const rest = (SEXTET[text.charCodeAt(i)] << 6) | SEXTET[text.charCodeAt(i + 1)];
    if (rest < 0) {
      return null;
    }
    if (length - whole === 2) {
      bytes[at++] = rest >> 4;
    } else {
      const third = SEXTET[text.charCodeAt(i + 2)];
      if (third < 0) {
        return null;
      }
      const group = (rest << 6) | third;
      bytes[at++] = group >> 10;
      bytes[at++] = (group >> 2) & 0xff;
    }
  }
  return bytes;
}
```

### A complete manifest

```yaml manifest: example_receiver_doc
manifest_version: 1
name: example_receiver_doc
version: "1.0.0"
description: "A fictional appliance that pushes log lines, to show the manifest of a module that listens."
script: script.js
coverage:
  equipment: module_in_read
touches:
  listens:
    - transports: [tcp, udp]
      framing: lines
      as: text
collections:
  - name: log_lines
    capability: streams
    request:
      listen:
        transports: [tcp, udp]
        framing: lines
        as: text
        proposed_port: 5514
    interval: 1min
    stale_after: 10min
    returns:
      datasets:
        - name: example_event
          event:
            time: time
            keep_for: 30d
          fields:
            - name: time
              type: timestamp
            - name: text
              type: text
            - name: level
              type: word
              words: [info, warning, error, other]
```

### Testing

`t.collect(collection, input)` accepts, for a collection that listens, a recorded answer or an inline `{items: [...]}`, with an optional `stream` (an object) and an optional `state`. Its result has one more member, `state`: what the function returned (`null` when nothing). A test replays two batches in order by giving the second the `state` of the first. A recorded answer of such a collection has `items` and may have `stream`. The example module's tests do both.

### Bounds a batch must fit in

A batch is what the receiver returns for one request: at most 500 messages and 4 MiB (the limits of its policy). The script decodes it within the bounds of every call: 32 MiB of heap and 2 s of its own time. The state is at most 256 KiB. The example module's test `full_batch_within_bounds` runs a batch of 500 messages of 1 400 octets in Base64 through the function that decodes Base64 above.

## How the manifest becomes policy entries

The core generates the local policies from the manifests; a module never ships a policy (ADR 0017, ADR 0040). The rules are in [`enrolment.md`](enrolment.md). This section says how the keys that the http executor needs become entries of its policy (ADR 0023, ADR 0034, ADR 0038).

| Manifest | Policy entry |
|---|---|
| `touches.credentials[].header` `{name, prefix, form}` | the `credential_header` of each appliance target where the module is active. Modules active on one appliance share its credential, so their headers must be equal; otherwise the module is refused for that target (`module_kind_mismatch`). |
| `touches.internet[]` `{name, base_url}` | one target named `<module>.<name>` with `tls.trust` `public_roots` and no `credential_header`. |
| `http` request `destination` | the capability allows that internet target only, in place of the appliance targets. |
| `http` request `path` | the path template. When it contains `?`, what precedes is the template and what follows becomes the `query` list. |
| `http` request `stream` | copied unchanged into the `http_request` step. |
| `http` request `method` other than `GET` | the capability is in the policy only after the user accepts that method for the module (ADR 0037). |

A query entry is `{name, value}` for a constant, or `{name, param}` when the whole value is a `{parameter}` slot of the collection. A path with the query `?detail=1&who={node}` therefore gives the template and two entries, `{"name":"detail","value":"1"}` and `{"name":"who","param":"node"}`.

The generator reads these keys as the loader checked them. It adds no key and checks nothing the loader does not.

## Testing a module

```sh
portulan module test <module directory>
```

The command loads the module, runs the static checks, runs every `tests/*.test.js` file in the same engine, with the same bounds and the same collection path as production, and prints `PASS <name>` or `FAIL <name>: <reason>` for each test, then `module test: PASS (<n> tests)` or `module test: FAIL (...)`. It exits 0 only when at least one test ran and all passed. A refused module prints `REFUSED <code>`. Tests are fully offline: the command has no path to an executor, a network or a policy file, and it writes nothing in the module directory.

The static checks apply to every module:

- the manifest loads;
- every collection has a recorded answer, and every recorded answer names a declared collection and states its origin (`about.source`, `about.synthesised`);
- recorded answers hold only documentation addresses and reserved names (RFC 5737, RFC 3849, RFC 2606, and MAC addresses under `00:00:5e:00:53:`);
- every string parameter has an anchored pattern that refuses `..`, a path separator trick, an absolute path, the empty string and control characters.

A recorded answer in `testdata/` is JSON: `{"about": {"collection", "synthesised", "source"}}` plus one of `text`, `json` or `items`, and an optional `exit_code`, `sample` or `stream`.

A test file calls the global `test(name, fn)`. The function receives `t`, which holds exactly:

- `collect(collection, input)`: runs the collection on `input`, which is `{testdata}`, `{text}`, `{json}` or `{items}`, with an optional `parameters`, `exit_code`, `sample`, `stream`, `state` and `collected_at`, and returns `{outcome, output, error, state}`;
- `answer(collection, parameters, answer)`: arranges what `host.collect` returns during this test. `answer` is `{testdata}`, `{text}`, `{json}`, `{items}`, `{refused: <code>}` or `{failed: <code>}`;
- `requests()`: the requests made since the test began, each `{collection, parameters}`;
- `manifest()`: a copy of the loaded manifest as plain data;
- `equal(got, want, message)`: deep JSON equality;
- `assert(condition, message)`;
- `fail(message)`.

A request that no `t.answer` arranged fails the test (`answer_not_arranged`). Arranged answers do not survive a test. A recorded answer is a plain file name of `testdata/`; another name fails the test with `testdata_name_invalid` or `testdata_missing`.
