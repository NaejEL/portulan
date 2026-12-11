#!/usr/bin/env python3
"""Host-side verifier of one label of the shell executor bench. Run by run.sh with python3 -I.

Reads the output of suite.sh on stdin and, for every answer line (RESP) and every log line
(LOGL), applies a strict JSON parse independent of the executor: valid UTF-8, no raw control
character, no duplicate key, no NaN or Infinity (AC5). It then checks the message frame (AC9),
the exact decoded values of AC19, AC20 and AC23, the examples of the protocol document (AC30)
and the coverage of the rules of the document by the passing checks (AC29).

Usage: verify.py --label LABEL --doc PATH
Exit status 0 if there is no problem and no failed check."""
import json
import re
import sys


def strict_pairs(pairs):
    d = {}
    for k, v in pairs:
        if k in d:
            raise ValueError("duplicate key " + k)
        d[k] = v
    return d


def refuse_const(x):
    raise ValueError("bad constant " + x)


def strict_loads(raw):
    """raw: bytes of one JSON text."""
    txt = raw.decode("utf-8", errors="strict")
    for ch in txt:
        if ord(ch) < 32:
            raise ValueError("raw control character U+%04X" % ord(ch))
    return json.loads(txt, object_pairs_hook=strict_pairs, parse_constant=refuse_const)


def strict_loads_doc(text):
    """A JSON example of the document: whitespace between tokens is allowed."""
    return json.loads(text, object_pairs_hook=strict_pairs, parse_constant=refuse_const)


ID_RE = re.compile(r"^[A-Za-z0-9._:/-]{1,64}$")
REFUSED = {"protocol.malformed", "protocol.too_large", "protocol.unsupported_version",
           "protocol.unsupported_capability", "policy.action_not_permitted", "policy.param_invalid"}
ERRORS = {"executor.policy_unavailable", "executor.policy_invalid"}
COLLECTED_KEYS = {"items", "exit_code", "truncated", "timed_out", "started_at", "duration_ms"}
TS_RE = re.compile(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")


def main():
    args = sys.argv[1:]
    label = args[args.index("--label") + 1]
    doc_path = args[args.index("--doc") + 1]
    raw = sys.stdin.buffer.read()

    problems = []
    fails = set()
    passes = []
    covers = []  # (name, ids)
    resp = {}  # session -> [objects]
    nparsed = 0
    out = []

    def problem(msg):
        problems.append(msg)
        out.append("PROBLEM|%s|%s" % (label, msg))

    for ln in raw.split(b"\n"):
        if not ln.strip():
            continue
        if ln.startswith((b"PASS|", b"FAIL|", b"INFO|", b"SUMMARY|")):
            text = ln.decode("utf-8", errors="replace")
            out.append(text)
            if ln.startswith(b"FAIL|"):
                fails.add(text.split("|")[1])
            if ln.startswith(b"PASS|"):
                passes.append(text.split("|", 1)[1])
            continue
        if ln.startswith(b"COVER|"):
            _, name, ids = ln.decode("utf-8", errors="replace").split("|", 2)
            covers.append((name, ids.split()))
            continue
        if ln.startswith((b"RESP|", b"LOGL|")):
            kind, sess, body = ln.split(b"|", 2)
            sess = sess.decode("utf-8", errors="replace")
            try:
                obj = strict_loads(body)
            except Exception as e:  # noqa: BLE001
                problem("invalid JSON line in %s %s: %s %r" % (kind.decode(), sess, e, body[:100]))
                continue
            nparsed += 1
            if kind == b"RESP":
                resp.setdefault(sess, []).append(obj)
            else:
                check_log(sess, obj, problem)
            continue
        problem("unexpected line %r" % ln[:120])

    # ---- frame and bodies (AC9)
    for sess, objs in resp.items():
        seen = set()
        for o in objs:
            if not isinstance(o, dict) or set(o) != {"v", "id", "type", "re", "body"}:
                problem("frame keys in %s: %r" % (sess, o if not isinstance(o, dict) else sorted(o)))
                continue
            if o["v"] != "0.1":
                problem("v in %s" % sess)
            if not isinstance(o["id"], str) or not ID_RE.match(o["id"]):
                problem("id pattern in %s" % sess)
            elif o["id"] in seen:
                problem("duplicate id %s in %s" % (o["id"], sess))
            else:
                seen.add(o["id"])
            if o["re"] is not None and (not isinstance(o["re"], str) or not ID_RE.match(o["re"])):
                problem("re in %s" % sess)
            body = o["body"]
            t = o["type"]
            if t not in ("hello", "collected", "refused", "error") or not isinstance(body, dict):
                problem("type or body in %s: %r" % (sess, t))
            elif t == "collected":
                check_collected(sess, body, problem)
            elif t == "refused":
                if set(body) != {"code", "message"} or body["code"] not in REFUSED:
                    problem("refused body in %s: %r" % (sess, body))
            elif t == "error":
                if set(body) != {"code", "message"} or body["code"] not in ERRORS:
                    problem("error body in %s: %r" % (sess, body))
            elif t == "hello":
                if not {"executor", "contract_versions", "capabilities", "posture", "policy", "platform"} <= set(body):
                    problem("hello body in %s" % sess)

    def values(sess, re_id):
        for o in resp.get(sess, []):
            if o.get("re") == re_id and o.get("type") == "collected":
                return [i["value"] for i in o["body"]["items"]], o["body"]
        return None, None

    def verdict(name, ok, ids, why=""):
        if ok:
            out.append("PASS|" + name)
            passes.append(name)
            covers.append((name, ids))
        else:
            problem("%s: %s" % (name, why))
            out.append("FAIL|%s|%s" % (name, why))
            fails.add(name)

    # ---- exact decoded values (AC20)
    binary = "".join(chr(b) if b < 128 else "\ufffd" for b in range(1, 256)) + "\n"
    exact = [
        ("h-1", "all bytes 1-255 round-trip, bytes >= 128 as U+FFFD, final LF", binary, "EB-47 EB-48"),
        ("h-2", "control bytes, quote and backslash round-trip", "\x01\x07\x08\x0c\r\t\x1f\x7f\"\\ end\n", "EB-45 EB-48"),
        ("h-3", "each invalid UTF-8 byte becomes one U+FFFD", "ok" + "\ufffd" * 3 + "(" + "\ufffd" * 2 + "end\n", "EB-47"),
        ("h-4", "valid UTF-8 with a 4-byte character is preserved", "caf\u00e9 \u20ac \U0001F600\n", "EB-48"),
        ("h-5", "NUL becomes U+0001", "a\x01b\n", "EB-46"),
        ("h-6", "whole ends with exactly one LF, added if missing", "no newline at end\n", "EB-40"),
        ("h-7", "CR is kept, lines split on LF only", "a\r\nb c\r\n", "EB-45"),
        ("h-8", "line keeps the CR of its line", "a\r", "EB-45"),
    ]
    for rid, what, want, ids in exact:
        vals, _ = values("hostile", rid)
        ok = vals is not None and len(vals) == 1 and vals[0] == want
        verdict("SH-AC20 exact value %s: %s" % (rid, what), ok, ids.split(),
                "got %r want %r" % (None if vals is None else [v[:60] for v in vals], want[:60]))
    vals, _ = values("valid", "c-5")
    verdict("SH-AC20 exact value of whole on a file", vals == ["line one\nMemTotal:   123 kB\nline three\n"], ["EB-40"], repr(vals))
    vals, _ = values("valid", "c-4")
    verdict("SH-AC20 exact values of field whitespace n=2", vals == ["b", "e"], ["EB-42"], repr(vals))
    vals, _ = values("valid", "c-2")
    verdict("SH-AC20 exact value of key_value", vals == ["123 kB"], ["EB-43"], repr(vals))
    vals, _ = values("evil", "m-3")
    verdict("SH-AC19 the injection payload comes back literally",
            vals == ["$(touch PWN) ; `touch PWN` | \"' \\ * ?\n"], ["EB-35"], repr(vals))
    vals, body = values("huge", "h-20")
    verdict("SH-AC23 2 MB of output: value of at most 4097 characters, truncated",
            bool(vals) and len(vals[0]) <= 4097 and body["truncated"] is True, ["EB-52"],
            repr(None if not vals else (len(vals[0]), body["truncated"])))
    vals, body = values("to1", "t-1")
    verdict("SH-AC24 a timed-out step reports timed_out true and exit_code null",
            body is not None and body["timed_out"] is True and body["exit_code"] is None, ["EB-54"], repr(body))

    # ---- the protocol document (AC28 to AC31)
    try:
        with open(doc_path, "rb") as f:
            doc = f.read().decode("utf-8", errors="strict")
    except Exception as e:  # noqa: BLE001
        problem("cannot read the protocol document %s: %s" % (doc_path, e))
        doc = ""
    rules = {}
    for m in re.finditer(r"^- \*\*(EB-\d+)\*\*(.*)$", doc, re.M):
        if m.group(1) in rules:
            problem("rule %s defined twice" % m.group(1))
        rules[m.group(1)] = "(not testable in containers)" in m.group(2)
    if not rules:
        problem("no rule EB-n in the protocol document")
    types = set()
    nblocks = 0
    for m in re.finditer(r"```json\n(.*?)\n```", doc, re.S):
        nblocks += 1
        try:
            obj = strict_loads_doc(m.group(1))
        except Exception as e:  # noqa: BLE001
            problem("json example %d of the document: %s" % (nblocks, e))
            continue
        if isinstance(obj, dict):
            if "policy_version" in obj:
                types.add("policy")
            elif obj.get("type") == "collect":
                types.add("collect")
            elif obj.get("type") in ("hello", "collected", "refused", "error"):
                types.add(obj["type"])
    need = {"hello", "collect", "collected", "refused", "error", "policy"}
    verdict("SH-AC30 the %d json examples of the document parse strictly and include %s" % (nblocks, ", ".join(sorted(need))),
            need <= types, [], "missing examples: %s" % ", ".join(sorted(need - types)))
    cited = [a for a in ("0008", "0011", "0017", "0025", "0029", "0036") if "ADR " + a in doc]
    verdict("SH-AC31 the document cites the ADRs it rests on", len(cited) == 6, [], "cited: %s" % cited)

    # ---- coverage (AC29)
    covered = set()
    for name, ids in covers:
        if name in fails:
            continue
        covered.update(ids)
    unmarked = sorted((i for i, nt in rules.items() if not nt and i not in covered), key=lambda s: int(s[3:]))
    marked = sorted((i for i, nt in rules.items() if nt), key=lambda s: int(s[3:]))
    out.append("INFO|-|%d rules, %d covered by a passing check, %d marked (not testable in containers): %s"
               % (len(rules), len(covered & set(rules)), len(marked), " ".join(marked)))
    if unmarked:
        out.append("UNCOVERED|%s|%s" % (label, " ".join(unmarked)))
        problem("rules covered by no passing check: %s" % " ".join(unmarked))
    unknown = sorted(i for i in covered if i not in rules)
    if unknown:
        problem("checks cite rules that the document does not define: %s" % " ".join(unknown))
    if not passes:
        problem("no check passed")

    sys.stdout.write("\n".join(out) + "\n")
    print("verify: %s: %d lines parsed strictly, %d problems, %d failed checks"
          % (label, nparsed, len(problems), len(fails)))
    return 1 if problems or fails else 0


def check_log(sess, obj, problem):
    if not isinstance(obj, dict) or set(obj) != {"at", "id", "capability", "outcome", "code"}:
        problem("log keys in %s: %r" % (sess, obj))
        return
    if obj["outcome"] not in ("ok", "refused", "error"):
        problem("log outcome in %s" % sess)
    if not isinstance(obj["at"], str) or not TS_RE.match(obj["at"]):
        problem("log at in %s" % sess)
    if obj["id"] is not None and not (isinstance(obj["id"], str) and ID_RE.match(obj["id"])):
        problem("log id in %s" % sess)
    if obj["capability"] is not None and not isinstance(obj["capability"], str):
        problem("log capability in %s" % sess)
    if obj["code"] is not None and obj["code"] not in REFUSED | ERRORS:
        problem("log code in %s" % sess)


def check_collected(sess, body, problem):
    if set(body) != COLLECTED_KEYS:
        problem("collected body keys in %s: %r" % (sess, sorted(body)))
        return
    if not isinstance(body["items"], list):
        problem("items in %s" % sess)
    else:
        for it in body["items"]:
            if not isinstance(it, dict) or set(it) not in ({"value"}, {"path", "value"}) or not isinstance(it["value"], str):
                problem("item in %s: %r" % (sess, it))
    if body["exit_code"] is not None and not isinstance(body["exit_code"], int):
        problem("exit_code in %s" % sess)
    if not isinstance(body["truncated"], bool) or not isinstance(body["timed_out"], bool):
        problem("truncated or timed_out in %s" % sess)
    if not isinstance(body["started_at"], str) or not TS_RE.match(body["started_at"]):
        problem("started_at in %s" % sess)
    d = body["duration_ms"]
    if d is not None and (isinstance(d, bool) or not isinstance(d, int)):
        problem("duration_ms in %s" % sess)


if __name__ == "__main__":
    sys.exit(main())
