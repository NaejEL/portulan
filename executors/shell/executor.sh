#!/bin/sh
# portulan-executor-sh: reference minimal executor, base level.
# The rules it implements are written in docs/protocol/executor-base.md (rule IDs EB-n).
# POSIX sh plus awk. Newline-delimited JSON on stdin and stdout. It never evaluates
# request data and never passes request data to a shell.
#
# Usage: executor.sh [--policy PATH] [--log PATH] [--max-request BYTES] [--once]
#   (no --once)  stream mode: a hello first, then one answer per input line, until EOF
#   --once       one-request mode: stdin is the whole request, one answer, no hello
# The configuration comes only from these options, never from the environment (EB-62).

LC_ALL=C; export LC_ALL
PATH=/usr/sbin:/usr/bin:/sbin:/bin; export PATH
set -f
umask 077
VERSION=0.1.0
CV=0.1
NL='
'
TAB=$(printf '\t')
IFS=" $TAB$NL"
POL=/etc/portulan/policy.json
LOGOPT=
MAXREQ=65536
ONCE=0
RN=0

usage() {
  echo "usage: executor.sh [--policy PATH] [--log PATH] [--max-request BYTES] [--once]" >&2
  exit 64
}
while [ $# -gt 0 ]; do
  case $1 in
    --policy) [ $# -ge 2 ] || usage; POL=$2; shift 2 ;;
    --log) [ $# -ge 2 ] || usage; LOGOPT=$2; shift 2 ;;
    --max-request)
      [ $# -ge 2 ] || usage
      case $2 in ''|*[!0-9]*) usage ;; esac
      [ ${#2} -le 9 ] || usage
      MAXREQ=$2; shift 2
      # leading zeros would make $((MAXREQ + 1)) read the value as octal
      while :; do case $MAXREQ in 0?*) MAXREQ=${MAXREQ#0} ;; *) break ;; esac; done ;;
    --once) ONCE=1; shift ;;
    *) usage ;;
  esac
done
[ "$MAXREQ" -ge 65536 ] || MAXREQ=65536

# ---------------------------------------------------------------- awk programs
# JSON string escaper and UTF-8 validator. Needs an awk with byte semantics (LC_ALL=C).
AWK_JESC='
function initord(  k) { for (k = 1; k < 256; k++) ORD[sprintf("%c", k)] = k }
function mlen(b) {  # number of continuation bytes of a lead byte, 0 if b is not a lead byte
  if (b >= 194 && b <= 223) { LO = 128; HI = 191; return 1 }
  if (b == 224) { LO = 160; HI = 191; return 2 }
  if ((b >= 225 && b <= 236) || b == 238 || b == 239) { LO = 128; HI = 191; return 2 }
  if (b == 237) { LO = 128; HI = 159; return 2 }
  if (b == 240) { LO = 144; HI = 191; return 3 }
  if (b >= 241 && b <= 243) { LO = 128; HI = 191; return 3 }
  if (b == 244) { LO = 128; HI = 143; return 3 }
  return 0
}
function seqok(s, i, n, m,   k, t) {
  if (i + m > n) return 0
  t = ORD[substr(s, i + 1, 1)]
  if (t < LO || t > HI) return 0
  for (k = 2; k <= m; k++) { t = ORD[substr(s, i + k, 1)]; if (t < 128 || t > 191) return 0 }
  return 1
}
# jbody prints the escaped body of a JSON string. It never concatenates the whole value: it
# prints each run of plain characters with one substr, so its cost is linear in the length.
function jbody(s,   i, n, st, c, b, m) {
  n = length(s); st = 1; i = 1
  while (i <= n) {
    c = substr(s, i, 1); b = ORD[c]
    if (b >= 32 && b < 127 && b != 34 && b != 92) { i++; continue }
    if (b >= 194) {
      m = mlen(b)
      if (m > 0 && seqok(s, i, n, m)) { i += m + 1; continue }
    }
    if (i > st) printf "%s", substr(s, st, i - st)
    if (b == 34) printf "%s", "\\\""
    else if (b == 92) printf "%s", "\\\\"
    else if (b == 10) printf "%s", "\\n"
    else if (b == 13) printf "%s", "\\r"
    else if (b == 9) printf "%s", "\\t"
    else if (b == 8) printf "%s", "\\b"
    else if (b == 12) printf "%s", "\\f"
    else if (b < 32 || b == 127) printf "\\u%04x", b
    else printf "%s", "\\ufffd"
    i++; st = i
  }
  if (n >= st) printf "%s", substr(s, st, n - st + 1)
}
# jesc returns the escaped string as a value: for short strings only (a path of the policy).
function jesc(s,   out, i, n, c, b, m) {
  if (s !~ /[^ -~]/ && index(s, "\"") == 0 && index(s, "\\") == 0) return "\"" s "\""
  out = ""; n = length(s); i = 1
  while (i <= n) {
    c = substr(s, i, 1); b = ORD[c]
    if (c == "\"") out = out "\\\""
    else if (c == "\\") out = out "\\\\"
    else if (b == 10) out = out "\\n"
    else if (b == 13) out = out "\\r"
    else if (b == 9) out = out "\\t"
    else if (b == 8) out = out "\\b"
    else if (b == 12) out = out "\\f"
    else if (b < 32 || b == 127) out = out sprintf("\\u%04x", b)
    else if (b < 127) out = out c
    else {
      m = mlen(b)
      if (m > 0 && seqok(s, i, n, m)) { out = out substr(s, i, m + 1); i += m }
      else out = out "\\ufffd"
    }
    i++
  }
  return "\"" out "\""
}
'
# Extractors: whole | line | field | key_value. Prints one JSON item per extracted value.
# Environment: EX_KIND EX_N EX_SEP EX_SKIP EX_KEY, EX_HASPATH (1 for a file read), EX_PATH,
# EX_PRE ("," when items already exist).
AWK_EXT='
function lsplit(s, sep, arr,   n, p) {
  n = 0
  while ((p = index(s, sep)) > 0) { arr[++n] = substr(s, 1, p - 1); s = substr(s, p + length(sep)) }
  arr[++n] = s
  return n
}
function trim(x) { sub(/^[ \t]+/, "", x); sub(/[ \t]+$/, "", x); return x }
function emit(v) {
  estart(); jbody(v); eend()
}
function estart() {
  printf "%s{", PRE; PRE = ","
  if (HASP) printf "\"path\":%s,", PJ
  printf "\"value\":\""
}
function eend() { printf "\"}" }
BEGIN {
  initord(); kind = ENVIRON["EX_KIND"]; N = ENVIRON["EX_N"] + 0; SEP = ENVIRON["EX_SEP"]
  SKIP = ENVIRON["EX_SKIP"] + 0; KEY = ENVIRON["EX_KEY"]; PRE = ENVIRON["EX_PRE"]
  HASP = (ENVIRON["EX_HASPATH"] == "1"); if (HASP) PJ = jesc(ENVIRON["EX_PATH"])
}
{ L[NR] = $0 }
END {
  if (kind == "whole") {
    estart()
    for (k = 1; k <= NR; k++) { jbody(L[k]); printf "%s", "\\n" }
    if (NR == 0) printf "%s", "\\n"
    eend()
  } else if (kind == "line") {
    if (N >= 1 && SKIP + N <= NR) emit(L[SKIP + N])
  } else if (kind == "field") {
    for (k = SKIP + 1; k <= NR; k++) {
      if (SEP == "whitespace") m = split(L[k], P, " "); else m = lsplit(L[k], SEP, P)
      if (N >= 1 && N <= m) emit(P[N])
    }
  } else if (kind == "key_value") {
    for (k = 1; k <= NR; k++) {
      if (SEP == "whitespace") {
        m = split(L[k], P, " "); if (m < 1) continue
        key = P[1]; v = L[k]; sub(/^[ \t]*[^ \t]+[ \t]*/, "", v); v = trim(v)
      } else {
        p = index(L[k], SEP); if (p == 0) continue
        key = trim(substr(L[k], 1, p - 1)); v = trim(substr(L[k], p + length(SEP)))
      }
      if (key == KEY) { emit(v); break }
    }
  }
}
'
# Strict JSON validator and flattener (EB-10 to EB-16). Output lines: path TAB kind TAB value.
# kind: o object, a array, s string, n number, l literal, U string with an escaped control
# character or an escaped non-ASCII character (the value is not usable). Exit 2 if invalid.
AWK_FLAT='
function bad(m) { return 0 }
function initord(  k) { for (k = 1; k < 256; k++) ORD[sprintf("%c", k)] = k }
function mlen(b) {
  if (b >= 194 && b <= 223) { LO = 128; HI = 191; return 1 }
  if (b == 224) { LO = 160; HI = 191; return 2 }
  if ((b >= 225 && b <= 236) || b == 238 || b == 239) { LO = 128; HI = 191; return 2 }
  if (b == 237) { LO = 128; HI = 159; return 2 }
  if (b == 240) { LO = 144; HI = 191; return 3 }
  if (b >= 241 && b <= 243) { LO = 128; HI = 191; return 3 }
  if (b == 244) { LO = 128; HI = 143; return 3 }
  return 0
}
function utf8ok(t,   n, i, b, m, k, x) {
  n = length(t); i = 1
  while (i <= n) {
    b = ORD[substr(t, i, 1)]
    if (b >= 128) {
      m = mlen(b)
      if (m == 0 || i + m > n) return 0
      x = ORD[substr(t, i + 1, 1)]; if (x < LO || x > HI) return 0
      for (k = 2; k <= m; k++) { x = ORD[substr(t, i + k, 1)]; if (x < 128 || x > 191) return 0 }
      i += m
    }
    i++
  }
  return 1
}
function ws() { while (i <= n) { c = substr(s, i, 1); if (c == " " || c == "\t" || c == "\n" || c == "\r") i++; else break } }
function hex(h,  k, v) { h = tolower(h); v = 0; for (k = 1; k <= 4; k++) v = v * 16 + index("0123456789abcdef", substr(h, k, 1)) - 1; return v }
# pstr parses a string. Linear: a run of plain characters is copied with one substr, and
# once more than 4096 characters have been decoded after an escape the rest is not stored
# (the string is then marked unsafe, so it is never used as a value).
function pstr(  o, c, e, h, code, st) {
  i++; o = ""; unsafe = 0; st = i
  while (1) {
    if (i > n) return bad("eos")
    c = substr(s, i, 1)
    if (c == "\"") {
      if (i > st && !unsafe) o = o substr(s, st, i - st)
      i++; STR = o; return 1
    }
    if (c < " ") return bad("ctl")
    if (c == "\\") {
      if (i > st && !unsafe) o = o substr(s, st, i - st)
      e = substr(s, i + 1, 1)
      if (e == "\"") { if (!unsafe) o = o "\"" }
      else if (e == "\\") { if (!unsafe) o = o "\\" }
      else if (e == "/") { if (!unsafe) o = o "/" }
      else if (e == "n" || e == "t" || e == "r" || e == "b" || e == "f") { unsafe = 1; o = "?" }
      else if (e == "u") {
        h = substr(s, i + 2, 4)
        if (h !~ /^[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]$/) return bad("u")
        code = hex(h)
        if (code == 0) return bad("nul")
        if (code >= 32 && code < 127) { if (!unsafe) o = o sprintf("%c", code) } else { unsafe = 1; o = "?" }
        i += 4
      } else return bad("esc")
      i += 2; st = i
      if (length(o) > 4096) { unsafe = 1; o = "?" }
      continue
    }
    i++
  }
}
function emit(p, k, v) { print p "\t" k "\t" v }
function pval(path, d,   c, key, np, idx, rest) {
  ws(); c = substr(s, i, 1)
  if (c == "{") {
    if (d + 1 > 20) return bad("depth")
    i++; emit(path, "o", ""); ws()
    if (substr(s, i, 1) == "}") { i++; return 1 }
    while (1) {
      ws(); if (substr(s, i, 1) != "\"") return bad("key")
      if (!pstr()) return 0
      if (unsafe || STR !~ /^[A-Za-z0-9_-]+$/) return bad("keyname")
      key = STR; ws(); if (substr(s, i, 1) != ":") return bad("colon"); i++
      np = (path == "" ? key : path "." key)
      if (np in SEEN) return bad("dup"); SEEN[np] = 1
      if (!pval(np, d + 1)) return 0
      ws(); c = substr(s, i, 1)
      if (c == ",") { i++; continue }
      if (c == "}") { i++; return 1 }
      return bad("obj")
    }
  }
  if (c == "[") {
    if (d + 1 > 20) return bad("depth")
    i++; emit(path, "a", ""); ws(); idx = 0
    if (substr(s, i, 1) == "]") { i++; return 1 }
    while (1) {
      if (!pval(path "." idx, d + 1)) return 0
      idx++; ws(); c = substr(s, i, 1)
      if (c == ",") { i++; continue }
      if (c == "]") { i++; return 1 }
      return bad("arr")
    }
  }
  if (path == "") return bad("root")
  if (c == "\"") { if (!pstr()) return 0; emit(path, unsafe ? "U" : "s", STR); return 1 }
  if (substr(s, i, 4) == "true") { emit(path, "l", "true"); i += 4; return 1 }
  if (substr(s, i, 5) == "false") { emit(path, "l", "false"); i += 5; return 1 }
  if (substr(s, i, 4) == "null") { emit(path, "l", "null"); i += 4; return 1 }
  if (match(substr(s, i), /^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?/)) { emit(path, "n", substr(s, i, RLENGTH)); i += RLENGTH; return 1 }
  return bad("value")
}
{ doc = (NR > 1 ? doc "\n" : "") $0 }
END {
  initord()
  s = doc; n = length(s); i = 1
  if (s ~ /[^\t\n\r -~]/ && !utf8ok(s)) exit 2
  ws(); if (substr(s, i, 1) != "{") exit 2
  if (!pval("", 0)) exit 2
  ws(); if (i <= n) exit 2
}
'
# Shape of a policy (EB-57): every path of the flattened policy must be a known key with the
# expected kind. Exit 3 if not.
AWK_SHAPE='
BEGIN { FS = "\t" }
function ok(p, k, v) {
  if (p == "policy_version" || p == "generated_at" || p == "posture" || p == "log.path") return k == "s"
  if (p == "limits" || p == "log") return k == "o"
  if (p == "limits.max_output_bytes" || p == "limits.timeout_s" || p == "log.max_bytes" || p == "log.keep") return k == "n"
  if (p == "capabilities") return k == "a"
  if (p ~ /^capabilities\.[0-9]+$/) return k == "o"
  if (p ~ /^capabilities\.[0-9]+\.(name|kind)$/) return k == "s" || k == "U"
  if (p ~ /^capabilities\.[0-9]+\.(params|steps)$/) return k == "a"
  if (p ~ /^capabilities\.[0-9]+\.(params|steps)\.[0-9]+$/) return k == "o"
  if (p ~ /^capabilities\.[0-9]+\.params\.[0-9]+\.(name|type|pattern)$/) return k == "s" || k == "U"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.run$/) return k == "a"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.run\.[0-9]+$/) return k == "s" || k == "U" || k == "o"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.run\.[0-9]+\.param$/) return k == "s" || k == "U"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.read_file$/) return k == "s" || k == "U"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.glob$/) return k == "l" && (v == "true" || v == "false")
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.extract$/) return k == "o"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.extract\.(kind|separator|key)$/) return k == "s" || k == "U"
  if (p ~ /^capabilities\.[0-9]+\.steps\.[0-9]+\.extract\.(n|skip_lines)$/) return k == "n"
  return 0
}
$1 == "" { next }
{ H[$1] = 1; if (!ok($1, $2, $3)) exit 3 }
END {
  if (!("policy_version" in H) || !("capabilities" in H)) exit 3
  for (p in H) {
    if (p ~ /^capabilities\.[0-9]+$/ && (!((p ".name") in H) || !((p ".kind") in H) || !((p ".steps") in H))) exit 3
    if (p ~ /^capabilities\.[0-9]+\.params\.[0-9]+$/ && (!((p ".name") in H) || !((p ".type") in H))) exit 3
  }
}
'
# Resolves a collection name in the flattened policy and prints the capability in a form the
# shell reads with read(1). First line: S TAB notfound | notcollect | invalid | ok.
# Then D (declared parameter), R (argument: a literal or p for a parameter), F (file), G (glob),
# X (extractor). Environment: CNAME.
AWK_CAP='
function isint(x) { return x ~ /^[0-9]+$/ && length(x) <= 4 }
# erebad: 1 if a pattern is outside the subset of EB-31: literals, bracket expressions, ".", "*",
# "+", "?", "{m,n}" with bounds below 256, "|" and balanced groups. No backslash, no anchor.
function erebad(p,   i, n, c, d, depth, j, q, b) {
  n = length(p); i = 1; depth = 0
  while (i <= n) {
    c = substr(p, i, 1)
    if (c == "\\" || c == "^" || c == "$") return 1
    if (c == "(") depth++
    else if (c == ")") { depth--; if (depth < 0) return 1 }
    else if (c == "[") {
      i++
      if (substr(p, i, 1) == "^") i++
      if (substr(p, i, 1) == "]") i++
      while (1) {
        if (i > n) return 1
        d = substr(p, i, 1)
        if (d == "]") break
        if (d == "[" && substr(p, i + 1, 1) == ":") {
          j = index(substr(p, i + 2), ":]")
          if (j == 0) return 1
          i += j + 3; continue
        }
        i++
      }
    } else if (c == "{") {
      q = substr(p, i)
      if (!match(q, /^\{[0-9]+(,[0-9]*)?\}/)) return 1
      split(substr(q, 2, RLENGTH - 2), b, ",")
      if (length(b[1]) > 3 || b[1] + 0 > 255 || length(b[2]) > 3 || b[2] + 0 > 255) return 1
      i += RLENGTH - 1
    }
    i++
  }
  return depth != 0
}
function inv() { print "S\tinvalid"; exit }
BEGIN { FS = "\t"; CN = ENVIRON["CNAME"] }
{ K[$1] = $2; v = $0; sub(/^[^\t]*\t[^\t]*\t/, "", v); V[$1] = v }
END {
  f = -1
  for (c = 0; ("capabilities." c ".name") in K; c++)
    if (K["capabilities." c ".name"] == "s" && V["capabilities." c ".name"] == CN) { f = c; break }
  if (f < 0) { print "S\tnotfound"; exit }
  b = "capabilities." f "."
  if (K[b "kind"] != "s" || V[b "kind"] != "collect") { print "S\tnotcollect"; exit }
  out = ""
  for (j = 0; (b "params." j) in K; j++) {
    q = b "params." j "."
    nm = V[q "name"]; ty = V[q "type"]
    if (K[q "name"] != "s" || nm !~ /^[A-Za-z0-9_-]+$/ || (nm in PN)) inv()
    if (K[q "type"] != "s" || (ty != "integer" && ty != "string")) inv()
    pat = ""
    if ((q "pattern") in K) { if (K[q "pattern"] != "s" || erebad(V[q "pattern"])) inv(); pat = V[q "pattern"] }
    PN[nm] = 1
    out = out "D\t" nm "\t" ty "\t" pat "\n"
  }
  s = b "steps."
  ns = 0; while ((s ns) in K) ns++
  if (ns < 1 || ns > 2) inv()
  s0 = s "0."
  hr = ((s0 "run") in K); hf = ((s0 "read_file") in K)
  if (hr == hf || ((s0 "extract") in K)) inv()
  if (hr) {
    if ((s0 "glob") in K) inv()
    for (a = 0; (s0 "run." a) in K; a++) {
      e = s0 "run." a
      if (a >= 64) inv()
      if (K[e] == "s") { if (a == 0 && (V[e] == "" || V[e] ~ /^-/)) inv(); out = out "R\ta\t" V[e] "\n" }
      else if (K[e] == "o") {
        if (a == 0 || !((e ".param") in K) || K[e ".param"] != "s" || !(V[e ".param"] in PN)) inv()
        out = out "R\tp\t" V[e ".param"] "\n"
      } else inv()
    }
    if (a < 1) inv()
  } else {
    if (K[s0 "read_file"] != "s" || V[s0 "read_file"] == "") inv()
    g = 0
    if ((s0 "glob") in K) { if (K[s0 "glob"] != "l") inv(); g = (V[s0 "glob"] == "true") ? 1 : 0 }
    if (g && (index(V[s0 "read_file"], " ") || index(V[s0 "read_file"], "\t"))) inv()
    out = out "F\t" V[s0 "read_file"] "\nG\t" g "\n"
  }
  X = "whole"; XN = 1; XS = "whitespace"; XK = 0; XKEY = ""
  if (ns == 2) {
    s1 = s "1."
    if (!((s1 "extract") in K) || ((s1 "run") in K) || ((s1 "read_file") in K) || ((s1 "glob") in K)) inv()
    x = s1 "extract."
    if (K[s1 "extract"] != "o" || !((x "kind") in K) || K[x "kind"] != "s") inv()
    X = V[x "kind"]
    hn = ((x "n") in K); hs = ((x "separator") in K); hk = ((x "skip_lines") in K); hy = ((x "key") in K)
    if (X == "whole") { if (hn || hs || hk || hy) inv() }
    else if (X == "line") { if (hs || hy) inv() }
    else if (X == "field") { if (hy) inv() }
    else if (X == "key_value") { if (hn || hk || !hs || !hy) inv() }
    else inv()
    if (hn) { if (K[x "n"] != "n" || !isint(V[x "n"]) || V[x "n"] + 0 < 1) inv(); XN = V[x "n"] + 0 }
    if (hk) { if (K[x "skip_lines"] != "n" || !isint(V[x "skip_lines"])) inv(); XK = V[x "skip_lines"] + 0 }
    if (hs) { if (K[x "separator"] != "s" || V[x "separator"] == "") inv(); XS = V[x "separator"] }
    if (hy) { if (K[x "key"] != "s" || V[x "key"] == "") inv(); XKEY = V[x "key"] }
  }
  printf "S\tok\n%sX\t%s\t%d\t%s\t%d\t%s\n", out, X, XN, XS, XK, XKEY
}
'

# ---------------------------------------------------------------- helpers
now() { date -u +%Y-%m-%dT%H:%M:%SZ; }

reply() { # TYPE RE_JSON BODY_JSON
  RN=$((RN + 1))
  printf '{"v":"%s","id":"e-%04d","type":"%s","re":%s,"body":%s}\n' "$CV" "$RN" "$1" "$2" "$3"
}

setmsg() { # constant message of a code (EB-9: no request data)
  case $1 in
    protocol.malformed) MSG='request is not one valid message' ;;
    protocol.too_large) MSG='request too large' ;;
    protocol.unsupported_version) MSG='unsupported contract version' ;;
    protocol.unsupported_capability) MSG='capability not supported' ;;
    policy.action_not_permitted) MSG='collection not permitted' ;;
    policy.param_invalid) MSG='parameter refused' ;;
    executor.policy_unavailable) MSG='policy unavailable' ;;
    executor.policy_invalid) MSG='policy invalid' ;;
    *) MSG='refused' ;;
  esac
}
refuse() { # CODE
  setmsg "$1"
  reply refused "$RE_J" "{\"code\":\"$1\",\"message\":\"$MSG\"}"
  log_line refused "\"$1\""
}
fail() { # CODE
  setmsg "$1"
  reply error "$RE_J" "{\"code\":\"$1\",\"message\":\"$MSG\"}"
  log_line error "\"$1\""
}

log_line() { # OUTCOME CODE_JSON   (EB-67: a failure to write is silent)
  [ -n "$LOGP" ] || return 0
  if [ -f "$LOGP" ]; then
    _sz=$(wc -c <"$LOGP" 2>/dev/null)
    if [ "${_sz:-0}" -ge "$LOGMAX" ]; then
      if [ "$LOGKEEP" -eq 0 ]; then
        rm -f "$LOGP" 2>/dev/null
      else
        _k=$LOGKEEP
        while [ "$_k" -gt 1 ]; do
          [ -f "$LOGP.$((_k - 1))" ] && mv -f "$LOGP.$((_k - 1))" "$LOGP.$_k" 2>/dev/null
          _k=$((_k - 1))
        done
        mv -f "$LOGP" "$LOGP.1" 2>/dev/null
      fi
    fi
  fi
  printf '{"at":"%s","id":%s,"capability":%s,"outcome":"%s","code":%s}\n' \
    "$NOW" "$RE_J" "$CAPN" "$1" "$2" 2>/dev/null >>"$LOGP"
  return 0
}

valid_name() { # VALUE MAXLEN: shape of ids and collection names
  case $1 in ''|*[!A-Za-z0-9._:/-]*) return 1 ;; esac
  [ ${#1} -le "$2" ]
}

# ---------------------------------------------------------------- policy
digits() { # VALUE MIN MAX : 1 to 9 ASCII digits within bounds
  case $1 in ''|*[!0-9]*) return 1 ;; esac
  [ ${#1} -le 9 ] && [ "$1" -ge "$2" ] && [ "$1" -le "$3" ]
}

load_policy() {
  POLSTATE=ok; DIGEST=null; POSTURE=null; CAP=65536; TMO=10; LOGMAX=65536; LOGKEEP=2
  LOGP=$LOGOPT; PF=$T/pol.doc
  if [ ! -f "$POL" ] || [ ! -r "$POL" ]; then POLSTATE=missing; return; fi
  if command -v sha256sum >/dev/null 2>&1; then
    _dg=$(sha256sum <"$POL" 2>/dev/null); _dg=${_dg%% *}
    case $_dg in ''|*[!0-9a-f]*) ;; *) [ ${#_dg} -eq 64 ] && DIGEST="\"sha256:$_dg\"" ;; esac
  fi
  if tr '\000' '\001' <"$POL" >"$T/pol.raw" 2>/dev/null && awk "$AWK_FLAT" "$T/pol.raw" >"$PF" 2>/dev/null \
     && awk "$AWK_SHAPE" "$PF" >/dev/null 2>&1; then :; else POLSTATE=invalid; return; fi
  _pv=; _post=; _hpost=; _plog=; _cap=; _tmo=; _lmax=; _lkeep=
  while IFS=$TAB read -r _p _k _v; do
    case $_p in
      policy_version) _pv=$_v ;;
      posture) _post=$_v; _hpost=1 ;;
      log.path) _plog=$_v ;;
      log.max_bytes) _lmax=$_v ;;
      log.keep) _lkeep=$_v ;;
      limits.max_output_bytes) _cap=$_v ;;
      limits.timeout_s) _tmo=$_v ;;
    esac
  done <"$PF"
  if [ "$_pv" != "$CV" ]; then POLSTATE=invalid; return; fi
  if [ -n "$_cap" ]; then digits "$_cap" 1 1048576 && CAP=$_cap || { POLSTATE=invalid; return; }; fi
  if [ -n "$_tmo" ]; then digits "$_tmo" 1 3600 && TMO=$_tmo || { POLSTATE=invalid; return; }; fi
  if [ -n "$_lmax" ]; then digits "$_lmax" 1 1073741824 && LOGMAX=$_lmax || { POLSTATE=invalid; return; }; fi
  if [ -n "$_lkeep" ]; then digits "$_lkeep" 0 9 && LOGKEEP=$_lkeep || { POLSTATE=invalid; return; }; fi
  if [ -n "$_hpost" ]; then
    case $_post in ''|*[!a-z_]*) POLSTATE=invalid; return ;; esac
    [ ${#_post} -le 32 ] || { POLSTATE=invalid; return; }
    POSTURE="\"$_post\""
  fi
  if [ -n "$_plog" ] && [ -z "$LOGOPT" ]; then LOGP=$_plog; fi
}

send_hello() { # RE_JSON
  reply hello "$1" "{\"executor\":{\"name\":\"portulan-executor-sh\",\"version\":\"$VERSION\",\"implementation\":\"posix-sh\"},\"contract_versions\":[\"$CV\"],\"capabilities\":[\"base\"],\"posture\":$POSTURE,\"policy\":{\"state\":\"$POLSTATE\",\"digest\":$DIGEST},\"platform\":{\"os\":\"$PLAT_OS\",\"arch\":\"$PLAT_ARCH\"}}"
}

# ---------------------------------------------------------------- collection
pv_get() { # NAME -> PVAL (validated parameter values, from $T/pv)
  PVAL=
  while IFS=$TAB read -r _n _x; do
    if [ "$_n" = "$1" ]; then PVAL=$_x; return 0; fi
  done <"$T/pv"
  return 1
}

req_param() { # NAME -> PK PVV : the parameter as sent in the request
  PK=; PVV=
  while IFS=$TAB read -r _n _k _x; do
    if [ "$_n" = "$1" ]; then PK=$_k; PVV=$_x; return 0; fi
  done <"$T/params"
  return 1
}

check_param() { # NAME TYPE PATTERN : returns 1 if refused; appends to $T/pv
  req_param "$1" || return 1
  [ "$PK" = s ] || return 1
  case $PVV in -*) return 1 ;; esac
  case $2 in
    integer) case $PVV in ''|*[!0-9]*) return 1 ;; esac
             [ ${#PVV} -le 9 ] || return 1 ;;
    string) [ -n "$3" ] || return 1
            [ ${#PVV} -le 256 ] || return 1
            printf '%s\n' "$PVV" | grep -Eq -- "^($3)\$" || return 1 ;;
    *) return 1 ;;
  esac
  printf '%s\t%s\n' "$1" "$PVV" >>"$T/pv"
  return 0
}

emit_items() { # extractor in EXK EXN EXS EXSK EXKEY ; reads $T/raw ; PATHV empty or the path
  if [ -s "$T/items" ]; then _pre=,; else _pre=; fi
  if [ -n "$PATHV" ]; then _hp=1; else _hp=0; fi
  EX_KIND=$EXK EX_N=$EXN EX_SEP=$EXS EX_SKIP=$EXSK EX_KEY=$EXKEY EX_HASPATH=$_hp EX_PATH=$PATHV EX_PRE=$_pre \
    awk "$AWK_JESC$AWK_EXT" "$T/raw" >>"$T/items" 2>/dev/null
}

# run_step ARGV... : runs the argv with its output capped to LIM bytes into $T/raw and a
# deadline of TMO seconds on the direct child (EB-54), without timeout(1).
run_step() {
  rm -f "$T/rc" "$T/cpid" "$T/to"
  ( ( ( exec "$@" ) </dev/null 2>/dev/null & echo $! >"$T/cpid"; wait $!; echo $? >"$T/rc" ) \
      | tr '\000' '\001' | head -c "$LIM" >"$T/raw" ) 2>/dev/null &
  _job=$!
  ( trap 'kill "$_s" 2>/dev/null; exit 0' TERM
    sleep "$TMO" & _s=$!
    wait "$_s"
    read -r _p <"$T/cpid" 2>/dev/null && kill -0 "$_p" 2>/dev/null && { : >"$T/to"; kill -9 "$_p" 2>/dev/null; }
  ) >/dev/null 2>&1 </dev/null &
  _wd=$!
  wait "$_job"
  kill "$_wd" 2>/dev/null
  TOUT=false; [ -f "$T/to" ] && TOUT=true
  RC=; read -r RC 2>/dev/null <"$T/rc"
  case $RC in ''|*[!0-9]*) RC=255 ;; esac
  [ "$TOUT" = true ] && RC=null
  EXIT_J=$RC
}

truncate_raw() { # cuts $T/raw to REM bytes ; sets SZ and TRUNC
  SZ=$(wc -c <"$T/raw")
  if [ "$SZ" -gt "$REM" ]; then
    TRUNC=true
    head -c "$REM" "$T/raw" >"$T/raw2" && mv -f "$T/raw2" "$T/raw"
    SZ=$REM
  fi
}

do_collect() { # the capability is in $T/cap.out
  : >"$T/decl"; : >"$T/argv.in"; : >"$T/pv"; : >"$T/items"
  EXIT_J=null; TRUNC=false; TOUT=false; REM=$CAP
  CS=; STEP=run; FILE=; GLOB=0; EXK=whole; EXN=1; EXS=whitespace; EXSK=0; EXKEY=
  while IFS=$TAB read -r _t _a _b _c _d _e; do
    case $_t in
      S) CS=$_a ;;
      D) printf '%s\t%s\t%s\n' "$_a" "$_b" "$_c" >>"$T/decl" ;;
      R) printf '%s\t%s\n' "$_a" "$_b" >>"$T/argv.in" ;;
      F) STEP=file; FILE=$_a ;;
      G) GLOB=$_a ;;
      X) EXK=$_a; EXN=$_b; EXS=$_c; EXSK=$_d; EXKEY=$_e ;;
    esac
  done <"$T/cap.out"
  if [ "$CS" != ok ]; then fail executor.policy_invalid; return; fi
  # parameters (EB-30 to EB-34)
  while IFS=$TAB read -r _n _ty _pat; do
    check_param "$_n" "$_ty" "$_pat" || { refuse policy.param_invalid; return; }
  done <"$T/decl"
  while IFS=$TAB read -r _n _k _x; do
    _found=0
    while IFS=$TAB read -r _dn _dt _dp; do [ "$_dn" = "$_n" ] && _found=1; done <"$T/decl"
    [ $_found -eq 1 ] || { refuse policy.param_invalid; return; }
  done <"$T/params"
  if [ "$R_PARK" != "" ] && [ "$R_PARK" != o ]; then refuse policy.param_invalid; return; fi
  STARTED=$NOW
  if [ "$STEP" = run ]; then
    set --
    while IFS=$TAB read -r _a _b; do
      if [ "$_a" = a ]; then set -- "$@" "$_b"
      else pv_get "$_b"; set -- "$@" "$PVAL"; fi
    done <"$T/argv.in"
    LIM=$((CAP + 1))
    run_step "$@"
    truncate_raw
    PATHV=
    emit_items
  else
    if [ "$GLOB" = 1 ]; then set +f; set -- $FILE; set -f; else set -- "$FILE"; fi
    _cnt=0
    for _f in "$@"; do
      [ -f "$_f" ] && [ -r "$_f" ] || continue
      _cnt=$((_cnt + 1))
      if [ $_cnt -gt 64 ]; then TRUNC=true; break; fi
      head -c $((REM + 1)) <"$_f" 2>/dev/null | tr '\000' '\001' >"$T/raw"
      _sz=$(wc -c <"$T/raw")
      if [ "$_sz" -gt "$REM" ]; then
        if [ "$REM" -le 0 ]; then TRUNC=true; break; fi
        truncate_raw
      else
        SZ=$_sz
      fi
      PATHV=$_f
      emit_items
      REM=$((REM - SZ))
    done
  fi
  RN=$((RN + 1))
  printf '{"v":"%s","id":"e-%04d","type":"collected","re":%s,"body":{"items":[' "$CV" "$RN" "$RE_J"
  cat "$T/items"
  printf '],"exit_code":%s,"truncated":%s,"timed_out":%s,"started_at":"%s","duration_ms":null}}\n' \
    "$EXIT_J" "$TRUNC" "$TOUT" "$STARTED"
  log_line ok null
}

# ---------------------------------------------------------------- request handling
handle() { # one request line
  RE_J=null; CAPN=null
  NOW=$(now)
  if [ ${#1} -gt "$MAXREQ" ]; then refuse protocol.too_large; return; fi          # EB-19
  printf '%s\n' "$1" >"$T/req.json"
  REQDOC=$T/req.doc
  if ! awk "$AWK_FLAT" "$T/req.json" >"$REQDOC" 2>/dev/null; then refuse protocol.malformed; return; fi
  R_IDK=; R_ID=; R_VK=; R_V=; R_TK=; R_T=; R_CK=; R_C=; R_PARK=
  : >"$T/params"
  while IFS=$TAB read -r _p _k _x; do
    case $_p in
      id) R_IDK=$_k; R_ID=$_x ;;
      v) R_VK=$_k; R_V=$_x ;;
      type) R_TK=$_k; R_T=$_x ;;
      body.collection) R_CK=$_k; R_C=$_x ;;
      body.params) R_PARK=$_k ;;
      body.params.*.*) ;;
      body.params.*) printf '%s\t%s\t%s\n' "${_p#body.params.}" "$_k" "$_x" >>"$T/params" ;;
    esac
  done <"$REQDOC"
  if [ "$R_IDK" = s ] && valid_name "$R_ID" 64; then RE_J="\"$R_ID\""; else refuse protocol.malformed; return; fi
  [ "$R_VK" = s ] || { refuse protocol.malformed; return; }
  [ "$R_V" = "$CV" ] || { refuse protocol.unsupported_version; return; }          # EB-21
  [ "$R_TK" = s ] || { refuse protocol.malformed; return; }
  case $R_T in
    hello) send_hello "$RE_J"; log_line ok null; return ;;
    act|script|http|stream) refuse protocol.unsupported_capability; return ;;   # EB-22
    collect) ;;
    *) refuse protocol.malformed; return ;;
  esac
  if [ "$POLSTATE" != ok ]; then fail executor.policy_unavailable; return; fi    # EB-60
  if [ "$R_CK" = s ] && valid_name "$R_C" 128; then CAPN="\"$R_C\""; else refuse protocol.malformed; return; fi
  CNAME=$R_C awk "$AWK_CAP" "$PF" >"$T/cap.out" 2>/dev/null
  read -r _st <"$T/cap.out"
  case $_st in
    "S${TAB}notfound"|"S${TAB}notcollect") refuse policy.action_not_permitted; return ;;   # EB-29
  esac
  do_collect
}

# ---------------------------------------------------------------- main
T=$(mktemp -d /tmp/portulan.XXXXXX) || exit 70
trap 'rm -rf "$T"' EXIT
trap 'exit 143' INT TERM HUP
PLAT_OS=$(uname -s 2>/dev/null | tr 'A-Z' 'a-z' | tr -cd 'a-z0-9_')
PLAT_ARCH=$(uname -m 2>/dev/null | tr -cd 'A-Za-z0-9_')
load_policy

if [ "$ONCE" = 1 ]; then                                                          # EB-3
  req=$(head -c $((MAXREQ + 1)) | tr '\000' '\001')
  case $req in
    *"$NL"*)
      if [ ${#req} -gt "$MAXREQ" ]; then handle "$req"
      else RE_J=null; CAPN=null; NOW=$(now); refuse protocol.malformed; fi ;;
    *) handle "$req" ;;
  esac
  exit 0
fi
RE_J=null; CAPN=null
send_hello null                                                                   # EB-2
# The input is read by one dd(1) per chunk, not by read(1): read drops raw NUL bytes on some shells,
# so a NUL in a string would pass unseen (EB-13). tr turns each NUL into U+0001 inside the same
# command substitution, so nothing is buffered between two requests. The marker x keeps the
# trailing newlines that the substitution would strip. A line longer than the request limit is
# kept only as its first MAXREQ+1 characters or more (enough for handle to refuse it as too large)
# and the rest of it is dropped chunk by chunk until its LF, so that no huge string is scanned.
BUF=; EOFIN=0; SKIP=0
next_line() {
  while :; do
    case $BUF in
      *"$NL"*) line=${BUF%%"$NL"*}; BUF=${BUF#*"$NL"}; return 0 ;;
    esac
    [ ${#BUF} -gt "$MAXREQ" ] && SKIP=1
    if [ "$EOFIN" = 1 ]; then
      [ -n "$BUF" ] || return 1
      line=$BUF; BUF=; SKIP=0; return 0
    fi
    _chunk=$(dd bs=65536 count=1 2>/dev/null | tr '\000' '\001'; echo x)
    _chunk=${_chunk%x}
    [ -n "$_chunk" ] || EOFIN=1
    if [ "$SKIP" = 1 ]; then
      case $_chunk in
        *"$NL"*) line=$BUF; BUF=${_chunk#*"$NL"}; SKIP=0; return 0 ;;
      esac
    else
      BUF=$BUF$_chunk
    fi
  done
}
while next_line; do
  handle "$line"
done
exit 0
