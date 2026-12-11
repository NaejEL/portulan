#!/bin/sh
# Bench suite for a base-level executor (docs/protocol/executor-base.md). POSIX sh, run INSIDE a
# container of the matrix by run.sh. It talks to the executor only through stdin, stdout and
# files (Q12): the command is a parameter.
#   EXECUTOR_CMD  the executor command (default: the shell executor)
#   EXDIR         the mounted directory executors/shell (default /ex)
# The executor is started as: $EXECUTOR_CMD --policy FILE [--log FILE] [--max-request N] [--once]
# Output lines (checked on the host by verify.py):
#   PASS|name  FAIL|name|why  INFO|text  COVER|name|EB-ids (printed with a PASS)
#   RESP|session|answer line  LOGL|session|log line  SUMMARY|...
EXDIR=${EXDIR:-/ex}
EXEC=${EXECUTOR_CMD:-sh $EXDIR/executor.sh}
TESTS=$EXDIR/tests
W=$(mktemp -d /tmp/ptest.XXXXXX) || exit 70
trap 'rm -rf "$W"' EXIT
cd "$W" || exit 70
PASS=0; FAILN=0
TAB=$(printf '\t')

ok() { PASS=$((PASS + 1)); printf '%s\n' "PASS|$1"; [ -z "$2" ] || printf '%s\n' "COVER|$1|$2"; }
no() { FAILN=$((FAILN + 1)); printf '%s\n' "FAIL|$1|$2"; }
info() { printf '%s\n' "INFO|-|$1"; }
has() { # NAME IDS FILE FIXED
  if grep -F -q -- "$4" "$3"; then ok "$1" "$2"; else no "$1" "missing: $4"; fi
}
hasnot() { # NAME IDS FILE FIXED
  if grep -F -q -- "$4" "$3"; then no "$1" "unexpected: $4"; else ok "$1" "$2"; fi
}
rx() { # NAME IDS FILE ERE
  if grep -E -q -- "$4" "$3"; then ok "$1" "$2"; else no "$1" "no match: $4"; fi
}
count() { # NAME IDS FILE N : number of lines
  _c=$(awk 'END { print NR }' "$3")
  if [ "$_c" -eq "$4" ]; then ok "$1" "$2"; else no "$1" "lines=$_c want $4"; fi
}
ln() { awk -v n="$2" 'NR == n' "$1"; } # FILE N
# ans NAME IDS FILE N TYPE RE [CODE] : line N is an answer of that type, re and code
ans() {
  _l=$(ln "$3" "$4")
  case $_l in *"\"type\":\"$5\""*) ;; *) no "$1" "line $4 is not a $5: $(printf '%s' "$_l" | cut -c1-120)"; return 1 ;; esac
  case $_l in *"\"re\":$6"[,}]*) ;; *) no "$1" "line $4 re is not $6: $(printf '%s' "$_l" | cut -c1-120)"; return 1 ;; esac
  if [ -n "$7" ]; then
    case $_l in *"\"code\":\"$7\""*) ;; *) no "$1" "line $4 code is not $7: $(printf '%s' "$_l" | cut -c1-120)"; return 1 ;; esac
  fi
  ok "$1" "$2"
}
emit() { awk -v t="$1" '{ print "RESP|" t "|" $0 }' "$2"; } # SESSION FILE
run() { # SESSION [options] ; stdin = requests ; stdout -> $W/out.SESSION
  _s=$1; shift
  $EXEC --policy "$POLICY" "$@" >"$W/out.$_s" 2>"$W/err.$_s"
  emit "$_s" "$W/out.$_s"
  for _lf in "$W"/executor.log*; do
    [ -f "$_lf" ] && awk -v t="$_s" '{ print "LOGL|" t "|" $0 }' "$_lf"
  done
  [ "${KEEPLOG:-0}" = 1 ] || rm -f "$W"/executor.log*
}
q() { _p=${3:-'{}'}; printf '{"v":"0.1","id":"%s","type":"collect","body":{"collection":"%s","params":%s}}\n' "$1" "$2" "$_p"; }
rep() { head -c "$2" /dev/zero | tr '\000' "$1"; } # CHAR N
nmatch() { awk -v pat="$2" '{ n += gsub(pat, "&") } END { print n + 0 }' "$1"; } # FILE FIXED-REGEX

# ---------------------------------------------------------------- fixtures
mkdir -p "$W/g" "$W/many" "$W/ord1" "$W/ord2"
printf 'line one\nMemTotal:   123 kB\nline three\n' >"$W/data.txt"
printf 'alpha\n' >"$W/g/a.txt"; printf 'beta\n' >"$W/g/b.txt"; : >"$W/g/c.dat"
_i=1; while [ $_i -le 70 ]; do printf 'x\n' >"$W/many/f$_i.txt"; _i=$((_i + 1)); done
rep 'B' 10000 >"$W/big.txt"
printf 'small\n' >"$W/ord1/a"; rep 'B' 6000 >"$W/ord1/b"; printf 'small\n' >"$W/ord1/c"
rep 'B' 6000 >"$W/ord2/a"; printf 'small\n' >"$W/ord2/b"; printf 'small\n' >"$W/ord2/c"
printf 'k1\nk2\n' >"$W/kv2.txt"
cat >"$W/policy.tpl" <<'POL'
{
  "policy_version": "0.1", "generated_at": "2026-12-09T08:00:00Z", "posture": "observation_only",
  "limits": { "max_output_bytes": 4096, "timeout_s": 2 },
  "log": { "path": "@W@/executor.log", "max_bytes": 600, "keep": 2 },
  "capabilities": [
    { "name": "t/hostname", "kind": "collect", "steps": [ { "read_file": "@W@/data.txt" }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/kv", "kind": "collect", "steps": [ { "read_file": "@W@/data.txt" }, { "extract": { "kind": "key_value", "separator": ":", "key": "MemTotal" } } ] },
    { "name": "t/whole", "kind": "collect", "steps": [ { "read_file": "@W@/data.txt" } ] },
    { "name": "t/lineskip", "kind": "collect", "steps": [ { "read_file": "@W@/data.txt" }, { "extract": { "kind": "line", "skip_lines": 1, "n": 1 } } ] },
    { "name": "t/glob", "kind": "collect", "steps": [ { "read_file": "@W@/g/*.txt", "glob": true }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/globnone", "kind": "collect", "steps": [ { "read_file": "@W@/g/*.none", "glob": true }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/glob64", "kind": "collect", "steps": [ { "read_file": "@W@/many/*.txt", "glob": true }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/globord1", "kind": "collect", "steps": [ { "read_file": "@W@/ord1/*", "glob": true }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/globord2", "kind": "collect", "steps": [ { "read_file": "@W@/ord2/*", "glob": true }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/bigfile", "kind": "collect", "steps": [ { "read_file": "@W@/big.txt" }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/nofile", "kind": "collect", "steps": [ { "read_file": "@W@/does-not-exist" } ] },
    { "name": "t/field", "kind": "collect", "steps": [ { "run": ["printf", "a b c\\nd e f\\n"] }, { "extract": { "kind": "field", "separator": "whitespace", "n": 2 } } ] },
    { "name": "t/fieldskip", "kind": "collect", "steps": [ { "run": ["printf", "H1 H2\\na b\\nc d\\n"] }, { "extract": { "kind": "field", "separator": "whitespace", "skip_lines": 1, "n": 2 } } ] },
    { "name": "t/fieldsep", "kind": "collect", "steps": [ { "run": ["printf", "a:b:c\\nd:e\\n"] }, { "extract": { "kind": "field", "separator": ":", "n": 2 } } ] },
    { "name": "t/crlfline", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "crlf"] }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/crlf", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "crlf"] } ] },
    { "name": "t/echo", "kind": "collect", "params": [ { "name": "msg", "type": "string", "pattern": "[ -~]{1,64}" } ],
      "steps": [ { "run": ["printf", "%s\\n", { "param": "msg" }] }, { "extract": { "kind": "whole" } } ] },
    { "name": "t/safe", "kind": "collect", "params": [ { "name": "msg", "type": "string", "pattern": "[A-Za-z0-9 ._]{1,32}" } ],
      "steps": [ { "run": ["printf", "%s\\n", { "param": "msg" }] } ] },
    { "name": "t/int", "kind": "collect", "params": [ { "name": "n", "type": "integer" } ],
      "steps": [ { "run": ["printf", "%s\\n", { "param": "n" }] } ] },
    { "name": "t/nopat", "kind": "collect", "params": [ { "name": "msg", "type": "string" } ],
      "steps": [ { "run": ["printf", "%s\\n", { "param": "msg" }] } ] },
    { "name": "t/long", "kind": "collect", "params": [ { "name": "msg", "type": "string", "pattern": "[a-z]*" } ],
      "steps": [ { "run": ["printf", "%s\\n", { "param": "msg" }] }, { "extract": { "kind": "line", "n": 1 } } ] },
    { "name": "t/binary", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "binary"] } ] },
    { "name": "t/ctrl", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "ctrl"] } ] },
    { "name": "t/badutf8", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "badutf8"] } ] },
    { "name": "t/utf8", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "utf8"] } ] },
    { "name": "t/nul", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "nul"] } ] },
    { "name": "t/noeol", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "noeol"] } ] },
    { "name": "t/huge", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "huge"] } ] },
    { "name": "t/endless", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "endless"] } ] },
    { "name": "t/sleepdirect", "kind": "collect", "steps": [ { "run": ["sleep", "30"] } ] },
    { "name": "t/hang", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "hang"] } ] },
    { "name": "t/json", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "json"] } ] },
    { "name": "t/stderr", "kind": "collect", "steps": [ { "run": ["sh", "@T@/gen.sh", "stderr"] } ] },
    { "name": "t/exit3", "kind": "collect", "steps": [ { "run": ["sh", "-c", "echo out; exit 3"] } ] },
    { "name": "t/nocmd", "kind": "collect", "steps": [ { "run": ["/nonexistent/command"] } ] },
    { "name": "t/stdin", "kind": "collect", "steps": [ { "run": ["cat"] } ] },
    { "name": "t/act", "kind": "act", "steps": [ { "run": ["touch", "@W@/PWN"] } ] }
  ]
}
POL
sed -e "s|@W@|$W|g" -e "s|@T@|$TESTS|g" "$W/policy.tpl" >"$W/policy.json"
POLICY=$W/policy.json

info "shell=$(readlink /bin/sh 2>/dev/null || echo sh) awk=$(command -v awk) timeout=$(command -v timeout || echo absent) sha256sum=$(command -v sha256sum || echo absent) jq=$(command -v jq || echo absent) jsonfilter=$(command -v jsonfilter || echo absent)"

# ---------------------------------------------------------------- AC4, AC6: isolation and shape
if [ "$(id -u)" = 1000 ] && ! ( : >"$EXDIR/probe" ) 2>/dev/null; then
  ok "SH-AC4 uid 1000 and the mount is read-only" ""
else
  no "SH-AC4 uid 1000 and the mount is read-only" "uid=$(id -u)"
fi
_l=$(head -n 1 "$EXDIR/executor.sh")
[ "$_l" = '#!/bin/sh' ] && ok "SH-AC6 shebang is /bin/sh" "" || no "SH-AC6 shebang is /bin/sh" "$_l"
if grep -nwE 'eval|jq|jsonfilter' "$EXDIR/executor.sh" >"$W/g6.out"; then no "SH-AC6 no eval, jq or jsonfilter" "$(head -n 3 "$W/g6.out")"
else ok "SH-AC6 no eval, jq or jsonfilter" ""; fi
_w=LENI; if grep -n "${_w}ENT" "$TESTS"/* >"$W/g6.out"; then no "SH-AC6 no backend-dependent expectation" "$(head -n 3 "$W/g6.out")"
else ok "SH-AC6 no backend-dependent expectation" ""; fi
grep -q '^LC_ALL=C' "$EXDIR/executor.sh" && grep -q '^PATH=' "$EXDIR/executor.sh" \
  && ok "SH-AC6 LC_ALL and PATH are fixed" "" || no "SH-AC6 LC_ALL and PATH are fixed" "not found"

# ---------------------------------------------------------------- valid collections, frame, stream
{ q c-1 t/hostname; q c-2 t/kv; q c-3 t/glob; q c-4 t/field; q c-5 t/whole; q c-6 t/int '{"n":"42"}'; q c-7 t/exit3; q c-8 t/nocmd; q c-9 t/globnone; q c-10 t/nofile; } | run valid
rv=$W/out.valid
ans "SH-AC8 first line is a hello with re null" "EB-2" "$rv" 1 hello null
count "SH-AC8 one answer per request" "EB-2" "$rv" 11
has "SH-AC18 plain file, line 1" "EB-38 EB-41" "$rv" '"re":"c-1","body":{"items":[{"path":"'"$W"'/data.txt","value":"line one"}]'
has "SH-AC20 key_value" "EB-43" "$rv" '"value":"123 kB"'
has "SH-AC18 glob gives alpha" "EB-38" "$rv" 'g/a.txt","value":"alpha"'
has "SH-AC18 glob gives beta" "EB-38" "$rv" 'g/b.txt","value":"beta"'
hasnot "SH-AC18 glob skips the non-matching file" "EB-38" "$rv" 'c.dat'
has "SH-AC20 field whitespace n=2" "EB-42" "$rv" '"items":[{"value":"b"},{"value":"e"}]'
has "SH-AC20 whole" "EB-40" "$rv" 'MemTotal:   123 kB\nline three\n'
has "SH-AC21 integer parameter served" "EB-30" "$rv" '"re":"c-6","body":{"items":[{"value":"42\n"}]'
has "SH-AC22 non-zero exit status" "EB-50" "$rv" '"exit_code":3'
has "SH-AC22 missing command is 127" "EB-50" "$rv" '"exit_code":127'
has "SH-AC18 glob matching nothing" "EB-38" "$rv" '"re":"c-9","body":{"items":[]'
has "SH-AC22 read_file exit_code is null" "EB-50" "$rv" '"re":"c-1","body":{"items":[{"path":"'"$W"'/data.txt","value":"line one"}],"exit_code":null'
has "SH-AC18 missing file gives no items" "EB-38" "$rv" '"re":"c-10","body":{"items":[]'
rx "SH-AC22 result fields (started_at is a timestamp, duration_ms is null or an integer)" "EB-49 EB-51" "$rv" '"re":"c-1","body":\{"items":\[.*\],"exit_code":null,"truncated":false,"timed_out":false,"started_at":"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z","duration_ms":(null|[0-9]+)\}\}$'
if awk 'NR > 1 && !/"type":"collected"/ { exit 1 }' "$rv"; then ok "SH-AC9 answer types" "EB-7"; else no "SH-AC9 answer types" "not collected"; fi
# frame: five keys, a unique id per answer, a final LF
_bad=$(awk '!(/^\{/ && /"v":"0\.1"/ && /"id":"[A-Za-z0-9._:\/-]+"/ && /"type":"(hello|collected|refused|error)"/ && /"re":/ && /"body":\{/ && /\}$/) { b++ }
  { s = $0; if (match(s, /"id":"[^"]*"/)) { id = substr(s, RSTART, RLENGTH); if (id in S) b++; S[id] = 1 } } END { print b + 0 }' "$rv")
[ "$_bad" -eq 0 ] && [ "$(tail -c 1 "$rv" | wc -l)" -eq 1 ] && ok "SH-AC9 message frame" "EB-1 EB-5 EB-6" || no "SH-AC9 message frame" "bad=$_bad"
has "SH-AC9 re is the request id" "EB-8" "$rv" '"re":"c-2"'
# stream: end of input and exit status
{ q e-1 t/hostname; } | $EXEC --policy "$POLICY" >"$W/out.eof" 2>/dev/null; rc=$?
emit eof "$W/out.eof"
rm -f "$W"/executor.log*
[ $rc -eq 0 ] && ok "SH-AC8 exit 0 at end of input" "EB-2" || no "SH-AC8 exit 0 at end of input" "rc=$rc"
# input line without final LF, blank lines and garbage: one answer each
{ printf '\n'; printf 'garbage\n'; q b-1 t/hostname; printf '   \n'; printf '%s' "$(q b-2 t/hostname)"; } | run lines
count "SH-AC8 blank and garbage lines get one answer each, last line without LF too" "EB-2" "$W/out.lines" 6
ans "SH-AC8 blank line is malformed" "EB-2" "$W/out.lines" 2 refused null protocol.malformed
has "SH-AC8 last line without LF is served" "EB-2" "$W/out.lines" '"re":"b-2"'

# ---------------------------------------------------------------- AC10: strict JSON profile
malf() { # NAME FILE : FILE holds the bad input; a valid request follows it
  { cat "$2"; q ok-1 t/hostname; } | run "m-$1"
  _f=$W/out.m-$1
  if [ "$(awk 'END { print NR }' "$_f")" -eq 3 ]; then
    ans "SH-AC10 $1" "$3" "$_f" 2 refused null protocol.malformed
    ans "SH-AC10 $1 (next request served)" "EB-2" "$_f" 3 collected '"ok-1"'
  else
    no "SH-AC10 $1" "answers: $(awk 'END { print NR }' "$_f")"
  fi
  [ ! -e "$W/PWN" ] || no "SH-AC10 $1 nothing executed" "PWN exists"
}
mkin() { printf '%s\n' "$2" >"$W/in.$1"; }
mkin dupkey '{"v":"0.1","id":"k-1","id":"k-2","type":"collect","body":{"collection":"t/hostname"}}'
malf "duplicate key (top level)" "$W/in.dupkey" "EB-10"
mkin dupbody '{"v":"0.1","id":"k-3","type":"collect","body":{"collection":"t/hostname","collection":"unknown/x"}}'
malf "duplicate key (in body)" "$W/in.dupbody" "EB-10"
mkin twoobj '{"v":"0.1","id":"m-8","type":"collect","body":{"collection":"t/hostname"}} {"v":"0.1","id":"m-8b"}'
malf "two objects on one line" "$W/in.twoobj" "EB-11"
mkin trail '{"v":"0.1","id":"m-9","type":"collect","body":{"collection":"t/hostname"}} trailing'
malf "trailing data" "$W/in.trail" "EB-11"
mkin tcomma '{"v":"0.1","id":"m-12","type":"collect","body":{"collection":"t/hostname"},}'
malf "trailing comma" "$W/in.tcomma" "EB-12"
mkin badlit '{"v":"0.1","id":"m-11","type":"collect","body":{"collection":"t/hostname","a":tru}}'
malf "bad literal" "$W/in.badlit" "EB-12"
mkin nan '{"v":"0.1","id":"m-11b","type":"collect","body":{"collection":"t/hostname","a":NaN}}'
malf "NaN" "$W/in.nan" "EB-12"
mkin nul0 '{"v":"0.1","id":"m-13","type":"collect","body":{"collection":"t/hostname\u0000"}}'
malf "NUL escape in a string" "$W/in.nul0" "EB-13"
mkin escnl '{"v":"0.1","id":"m-14\n","type":"collect","body":{"collection":"t/hostname"}}'
malf "escaped newline in id" "$W/in.escnl" "EB-13 EB-18"
printf '{"v":"0.1","id":"m-15","type":"collect","body":{"collection":"t/hostname","pad":"a\001b"}}\n' >"$W/in.rawctl"
malf "raw control character in a string" "$W/in.rawctl" "EB-13"
{ printf '{"v":"0.1","id":"m-13b","type":"collect","body":{"collection":"t/'; printf '\000'; printf 'hostname"}}\n'; } >"$W/in.rawnul"
malf "raw NUL byte inside a string (stream mode)" "$W/in.rawnul" "EB-13"
{ printf '{"v":"0.1","id":"m-13c","type":"collect","body":{"collection":"t/'; printf '\000'; printf 'hostname"}}'; } | $EXEC --policy "$POLICY" --once >"$W/out.oncenul" 2>/dev/null
emit once-nul "$W/out.oncenul"
ans "SH-AC10 raw NUL byte inside a string (one-request mode)" "EB-13" "$W/out.oncenul" 1 refused null protocol.malformed
{ printf '{"v":"0.1","id":"n-2","type":"collect","body":{"collection":"t/hostname","big":1.'; rep 7 120; printf 'e+'; rep 9 30; printf '}}\n'; } >"$W/in.longnum"
{ cat "$W/in.longnum"; } | run longnum
ans "SH-AC10 a valid number longer than 40 characters is accepted" "EB-12 EB-17" "$W/out.longnum" 2 collected '"n-2"'
{ printf '{"v":"0.1","id":"d-1","type":"collect","body":{"a":'; rep '[' 25; rep ']' 25; printf '}}\n'; } >"$W/in.deep25"
malf "nesting deeper than 20" "$W/in.deep25" "EB-14"
{ printf '{"v":"0.1","id":"d-2","type":"collect","body":{"a":'; rep '[' 2000; rep ']' 2000; printf '}}\n'; } >"$W/in.deep2000"
malf "2000-level nesting" "$W/in.deep2000" "EB-14"
mkin nonascii '{"v":"0.1","id":"m-7b","type":"collect","body":{"collection":"t/hostname"},"é":1}'
malf "non-ASCII key" "$W/in.nonascii" "EB-15"
mkin emptykey '{"v":"0.1","id":"m-7c","type":"collect","body":{"collection":"t/hostname"},"":1}'
malf "empty key" "$W/in.emptykey" "EB-15"
printf '{"v":"0.1","id":"m-16","type":"collect","body":{"collection":"t/hostname","pad":"ok\377\376bad"}}\n' >"$W/in.badutf"
malf "invalid UTF-8" "$W/in.badutf" "EB-16"
mkin arr '[{"v":"0.1","id":"m-10"}]'
malf "top-level array" "$W/in.arr" "EB-11"
mkin str '"just a string"'
malf "top-level string" "$W/in.str" "EB-11"
printf '%s\n%s\n' '{"v":"0.1","id":"n-1","type":"collect","body":{"collection":"t/hostname' '"}}' | run rawnl
count "SH-AC10 a raw newline that splits one request gives two malformed answers" "EB-1 EB-4" "$W/out.rawnl" 3
ans "SH-AC10 raw newline, first half" "EB-4" "$W/out.rawnl" 2 refused null protocol.malformed
ans "SH-AC10 raw newline, second half" "EB-4" "$W/out.rawnl" 3 refused null protocol.malformed
hasnot "SH-AC10 raw newline, nothing executed" "EB-4" "$W/out.rawnl" '"collected"'
{ printf '\377\376\000{"v"\n'; printf '\001\002\003\n'; q g-1 t/hostname; } | run garbage
count "SH-AC10 binary garbage lines get one answer each" "EB-16" "$W/out.garbage" 4
ans "SH-AC10 binary garbage is malformed" "EB-16" "$W/out.garbage" 2 refused null protocol.malformed
ans "SH-AC10 served after binary garbage" "EB-2" "$W/out.garbage" 4 collected '"g-1"'
# the profile is not stricter than it says: 20 levels are accepted
{ printf '{"v":"0.1","id":"d-3","type":"collect","body":{"collection":"t/hostname","a":'; rep '[' 18; rep ']' 18; printf '}}\n'; } | run deep20
ans "SH-AC10 nesting of 20 levels is accepted" "EB-14" "$W/out.deep20" 2 collected '"d-3"'

# ---------------------------------------------------------------- AC11, AC12, AC17, AC19: hostile fields
cat >"$W/evil.in" <<'EVIL'
{"v":"0.1","id":"m-1","type":"collect","body":{"collection":"t/hostname; touch PWN"}}
{"v":"0.1","id":"m-2$(touch PWN)","type":"collect","body":{"collection":"t/hostname"}}
{"v":"0.1","id":"m-3","type":"collect","body":{"collection":"t/echo","params":{"msg":"$(touch PWN) ; `touch PWN` | \"' \\ * ?"}}}
{"v":"0.1","id":"m-4","type":"collect","body":{"collection":"t/hostname`touch PWN`"}}
{"v":"0.1","id":"m-5","type":"collect","body":{"collection":"../../etc/passwd"}}
{"v":"0.1","id":"m-6","type":"collect","body":{"collection":"t/echo","params":{"msg":"*"}}}
{"v":"0.1","id":"m-7","type":"collect","body":{"collection":"t/hostname","note":"é😀","params":{}},"__proto__":{"a":1},"extra":[1,2,{"k":"é😀 😀"}]}
{"v":"0.1","id":"m-17","type":"collect","body":{"collection":"t/act"}}
{"v":"0.1","id":"m-18","type":"collect","body":{"collection":"unknown/thing"}}
{"v":"0.1","id":"m-19","type":"collect","body":{"collection":"t/hostname$(touch PWN)"}}
{"v":"0.1","id":"m-20","type":"collect","body":{"collection":7}}
{"v":"0.1","id":"m-21","type":"collect","body":{}}
{"v":"0.1","id":"m-22","type":"collect"}
{"v":"0.1","id":"m-23","type":"collect","body":{"collection":"t/hostname"}}
EVIL
run evil <"$W/evil.in"
ev=$W/out.evil
[ ! -e "$W/PWN" ] && ok "SH-AC19 no injection (PWN absent)" "EB-35" || no "SH-AC19 no injection (PWN absent)" "PWN created"
ans "SH-AC17 collection with a semicolon is malformed" "EB-28" "$ev" 2 refused '"m-1"' protocol.malformed
ans "SH-AC17 collection with a backtick is malformed" "EB-28" "$ev" 5 refused '"m-4"' protocol.malformed
ans "SH-AC12 id with a command substitution is malformed, re null" "EB-18" "$ev" 3 refused null protocol.malformed
ans "SH-AC17 traversal-looking name is not permitted" "EB-29" "$ev" 6 refused '"m-5"' policy.action_not_permitted
ans "SH-AC17 kind act is not permitted by collect" "EB-29" "$ev" 9 refused '"m-17"' policy.action_not_permitted
ans "SH-AC17 unknown collection is not permitted" "EB-29" "$ev" 10 refused '"m-18"' policy.action_not_permitted
ans "SH-AC17 command substitution in a name is malformed" "EB-28" "$ev" 11 refused '"m-19"' protocol.malformed
ans "SH-AC17 a collection that is not a string is malformed" "EB-28" "$ev" 12 refused '"m-20"' protocol.malformed
ans "SH-AC17 a missing collection is malformed" "EB-28" "$ev" 13 refused '"m-21"' protocol.malformed
ans "SH-AC17 a missing body is malformed" "EB-28" "$ev" 14 refused '"m-22"' protocol.malformed
has "SH-AC19 parameter metacharacters come back literally" "EB-35" "$ev" '"re":"m-3","body":{"items":[{"value":"$(touch PWN) ; `touch PWN` | \"'"'"' \\ * ?\n"}]'
has "SH-AC19 a star parameter is not expanded" "EB-35" "$ev" '"re":"m-6","body":{"items":[{"value":"*\n"}]'
has "SH-AC11 unknown keys, non-ASCII values and __proto__ are ignored" "EB-17" "$ev" '"re":"m-7","body":{"items":[{"path"'
has "SH-AC11 the session goes on" "EB-17" "$ev" '"re":"m-23","body":{"items"'
count "SH-AC8 one answer per hostile line" "EB-2" "$ev" 15
hasnot "SH-AC12 no request data in a refusal" "EB-9" "$ev" 'touch PWN"}'
hasnot "SH-AC12 the bad id is never echoed" "EB-9 EB-8" "$ev" 'm-2$'
{ q a-1 t/stdin; q a-2 t/hostname; } | run stdin
has "SH-AC19 the child stdin is /dev/null, the next request is not swallowed" "EB-36" "$W/out.stdin" '"re":"a-2","body":{"items"'
{ q a-3 t/stderr; q a-4 t/json; q a-5 t/hostname; } | run stderr
hasnot "SH-AC19 the child stderr is not in the answer" "EB-36" "$W/out.stderr" 'SECRET-ERR'
has "SH-AC19 the child stdout is returned" "EB-36" "$W/out.stderr" '"re":"a-3","body":{"items":[{"value":"out\n"}]'
count "SH-AC19 command output that is a request is data, one answer per request" "EB-37" "$W/out.stderr" 4
hasnot "SH-AC19 an output that looks like a request is never answered" "EB-37" "$W/out.stderr" '"re":"c-evil"'

# ---------------------------------------------------------------- AC12, AC13, AC14: id, size, version, type
{ printf '{"v":"0.1","id":"'; rep a 200; printf '","type":"collect","body":{"collection":"t/hostname"}}\n'; q i-1 t/hostname; } | run id200
ans "SH-AC12 a 200-character id is malformed, re null" "EB-18" "$W/out.id200" 2 refused null protocol.malformed
printf '{"v":"0.1","id":"é","type":"collect","body":{"collection":"t/hostname"}}\n' | run idutf
ans "SH-AC12 a non-ASCII id is malformed, re null" "EB-18" "$W/out.idutf" 2 refused null protocol.malformed
printf '{"v":"0.1","id":5,"type":"collect","body":{"collection":"t/hostname"}}\n{"v":"0.1","type":"hello"}\n' | run idnum
ans "SH-AC12 an id that is not a string is malformed" "EB-18" "$W/out.idnum" 2 refused null protocol.malformed
ans "SH-AC12 a missing id is malformed" "EB-18" "$W/out.idnum" 3 refused null protocol.malformed
{ printf '{"v":"0.1","id":"'; rep a 100000; printf '","type":"collect","body":{"collection":"t/hostname"}}\n'; q s-1 t/hostname; } | run longid
ans "SH-AC13 a 100 KB id is too large" "EB-19" "$W/out.longid" 2 refused null protocol.too_large
ans "SH-AC13 the next request is served" "EB-19" "$W/out.longid" 3 collected '"s-1"'
{ printf '{"v":"0.1","id":"s-3","type":"collect","body":{"collection":"t/hostname","pad":"'; rep a 1500000; printf '"}}\n'; q s-4 t/hostname; } | run mbline
ans "SH-AC13 a 1.5 MB line is too large" "EB-19" "$W/out.mbline" 2 refused null protocol.too_large
ans "SH-AC13 served after a 1.5 MB line" "EB-19" "$W/out.mbline" 3 collected '"s-4"'
rep a 3000000 | $EXEC --policy "$POLICY" --once >"$W/out.once" 2>/dev/null; rc=$?
emit once-big "$W/out.once"
count "SH-AC13 one-request mode, 3 MB: exactly one line" "EB-3" "$W/out.once" 1
ans "SH-AC13 one-request mode, 3 MB: too large" "EB-3 EB-19" "$W/out.once" 1 refused null protocol.too_large
q o-1 t/hostname | $EXEC --policy "$POLICY" --once >"$W/out.once2" 2>/dev/null; rc2=$?
emit once-ok "$W/out.once2"
count "SH-AC16 one-request mode: exactly one line, no hello" "EB-3" "$W/out.once2" 1
ans "SH-AC16 one-request mode: the collected answer" "EB-3" "$W/out.once2" 1 collected '"o-1"'
[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && ok "SH-AC16 one-request mode exits 0" "EB-3" || no "SH-AC16 one-request mode exits 0" "rc=$rc,$rc2"
printf '{"v":"0.1","id":"o-2","type":"hello"}' | $EXEC --policy "$POLICY" --once >"$W/out.once3" 2>/dev/null
emit once-hello "$W/out.once3"
ans "SH-AC16 one-request mode: hello is the single request" "EB-3 EB-24" "$W/out.once3" 1 hello '"o-2"'
q o-3 t/hostname | $EXEC --policy "$POLICY" --max-request 100 >"$W/out.max" 2>/dev/null
emit max "$W/out.max"
ans "SH-AC13 an option cannot lower the 64 KiB floor" "EB-20" "$W/out.max" 2 collected '"o-3"'
printf '{"v":"0.1","id":"v-1","type":"collect","body":{"collection":"t/hostname"}}\n{"v":"9.9","id":"v-2","type":"collect","body":{"collection":"t/hostname"}}\n{"v":"0.1","id":"v-3","type":"act","body":{}}\n{"v":"0.1","id":"v-4","type":"script","body":{}}\n{"v":"0.1","id":"v-5","type":"http","body":{}}\n{"v":"0.1","id":"v-6","type":"stream","body":{}}\n{"v":"0.1","id":"v-7","type":"bogus","body":{}}\n{"v":"0.1","id":"v-8","type":"hello","body":{}}\n{"v":"0.1","id":"v-9"}\n{"v":0.1,"id":"v-10","type":"hello"}\n' | run vt
ans "SH-AC14 version 9.9" "EB-21" "$W/out.vt" 3 refused '"v-2"' protocol.unsupported_version
ans "SH-AC14 type act" "EB-22" "$W/out.vt" 4 refused '"v-3"' protocol.unsupported_capability
ans "SH-AC14 type script" "EB-22" "$W/out.vt" 5 refused '"v-4"' protocol.unsupported_capability
ans "SH-AC14 type http" "EB-22" "$W/out.vt" 6 refused '"v-5"' protocol.unsupported_capability
ans "SH-AC14 type stream" "EB-22" "$W/out.vt" 7 refused '"v-6"' protocol.unsupported_capability
ans "SH-AC14 unknown type" "EB-23" "$W/out.vt" 8 refused '"v-7"' protocol.malformed
ans "SH-AC14 hello request gets a hello with re" "EB-24" "$W/out.vt" 9 hello '"v-8"'
ans "SH-AC14 missing type" "EB-23" "$W/out.vt" 10 refused '"v-9"' protocol.malformed
ans "SH-AC14 v that is not a string" "EB-21" "$W/out.vt" 11 refused '"v-10"' protocol.malformed

# ---------------------------------------------------------------- AC15, AC7: hello
printf '{"v":"0.1","id":"hl-1","type":"hello","body":{}}\n' | run hello
if command -v sha256sum >/dev/null 2>&1; then DG='"sha256:[0-9a-f]{64}"'; else DG=null; fi
rx "SH-AC15 hello body" "EB-25 EB-26" "$W/out.hello" '"type":"hello","re":"hl-1","body":\{"executor":\{"name":"portulan-executor-sh","version":"[0-9][0-9.]*","implementation":"posix-sh"\},"contract_versions":\["0.1"\],"capabilities":\["base"\],"posture":"observation_only","policy":\{"state":"ok","digest":'"$DG"'\},"platform":\{"os":"[a-z0-9_]+","arch":"[A-Za-z0-9_]+"\}\}\}$'
has "SH-AC15 the first hello states the same policy" "EB-25" "$W/out.hello" '"re":null'
if command -v sha256sum >/dev/null 2>&1; then
  _d=$(sha256sum <"$POLICY"); _d=${_d%% *}
  has "SH-AC15 the digest is the sha256 of the policy file" "EB-26" "$W/out.hello" "\"digest\":\"sha256:$_d\""
fi
PORTULAN_POLICY=$POLICY PORTULAN_LOG=$W/env.log PORTULAN_MAX_REQUEST=100 $EXEC <"$W/in.dupkey" >"$W/out.env" 2>/dev/null
emit env "$W/out.env"
has "SH-AC7 a PORTULAN_POLICY variable is ignored (default path state)" "EB-62" "$W/out.env" '"policy":{"state":"missing"'
[ ! -e "$W/env.log" ] && ok "SH-AC7 a PORTULAN_LOG variable is ignored" "EB-62" || no "SH-AC7 a PORTULAN_LOG variable is ignored" "log written"

# ---------------------------------------------------------------- AC20: text rules
{ q h-1 t/binary; q h-2 t/ctrl; q h-3 t/badutf8; q h-4 t/utf8; q h-5 t/nul; q h-6 t/noeol; q h-7 t/crlf; q h-8 t/crlfline; q h-9 t/fieldskip; q h-10 t/lineskip; q h-11 t/fieldsep; } | run hostile
count "SH-AC20 one answer per request" "EB-48" "$W/out.hostile" 12
hasnot "SH-AC20 no refusal for hostile output" "EB-48" "$W/out.hostile" '"code"'
has "SH-AC20 field and line honour skip_lines (field)" "EB-44" "$W/out.hostile" '"re":"h-9","body":{"items":[{"value":"b"},{"value":"d"}]'
has "SH-AC20 field and line honour skip_lines (line)" "EB-44" "$W/out.hostile" '"re":"h-10","body":{"items":[{"path":"'"$W"'/data.txt","value":"MemTotal:   123 kB"}]'
has "SH-AC20 field with a literal separator" "EB-42" "$W/out.hostile" '"re":"h-11","body":{"items":[{"value":"b"},{"value":"e"}]'
# the exact decoded values (whole, NUL, bad UTF-8, CR, round trips) are checked by verify.py

# ---------------------------------------------------------------- AC21: typed parameters
{ q p-1 t/safe '{"msg":"a;b"}'; q p-2 t/int '{"n":"12x"}'; q p-3 t/safe '{}'; q p-4 t/echo '{"msg":"-n"}'; q p-5 t/safe '{"msg":"é"}'
  q p-6 t/int '{"n":"1234567890"}'; q p-7 t/safe '{"msg":"ok"}'; q p-8 t/int '{"n":-1}'
  q p-9 t/nopat '{"msg":"ok"}'; q p-10 t/safe '{"msg":"ok","extra":"x"}'; q p-11 t/hostname '{"msg":"ok"}'
  q p-12 t/int '{"n":"042"}'; q p-13 t/safe '{"msg":"a\nb"}'; q p-14 t/safe '"ok"'; q p-15 t/int '{"n":"-5"}'
  q p-16 t/int '{"n":""}'; q p-17 t/safe '{"msg":["ok"]}'; } | run params
pf=$W/out.params
ans "SH-AC21 a string that fails its pattern" "EB-31" "$pf" 2 refused '"p-1"' policy.param_invalid
ans "SH-AC21 an integer with a non-digit" "EB-30" "$pf" 3 refused '"p-2"' policy.param_invalid
ans "SH-AC21 a missing parameter" "EB-32" "$pf" 4 refused '"p-3"' policy.param_invalid
ans "SH-AC21 a leading dash" "EB-31" "$pf" 5 refused '"p-4"' policy.param_invalid
ans "SH-AC21 a non-ASCII value against an ASCII pattern" "EB-31" "$pf" 6 refused '"p-5"' policy.param_invalid
ans "SH-AC21 an integer of 10 digits" "EB-30" "$pf" 7 refused '"p-6"' policy.param_invalid
ans "SH-AC21 a valid string is served" "EB-31" "$pf" 8 collected '"p-7"'
has "SH-AC21 the valid string is the value" "EB-31" "$pf" '"re":"p-7","body":{"items":[{"value":"ok\n"}]'
ans "SH-AC21 a JSON number" "EB-30 EB-32" "$pf" 9 refused '"p-8"' policy.param_invalid
ans "SH-AC21 a string parameter with no declared pattern" "EB-33" "$pf" 10 refused '"p-9"' policy.param_invalid
ans "SH-AC21 an undeclared parameter" "EB-32" "$pf" 11 refused '"p-10"' policy.param_invalid
ans "SH-AC21 a parameter for a collection that declares none" "EB-32" "$pf" 12 refused '"p-11"' policy.param_invalid
ans "SH-AC21 leading zeros of an integer are digits" "EB-30" "$pf" 13 collected '"p-12"'
ans "SH-AC21 a value with an escaped LF" "EB-31" "$pf" 14 refused '"p-13"' policy.param_invalid
ans "SH-AC21 params that is not an object" "EB-32" "$pf" 15 refused '"p-14"' policy.param_invalid
ans "SH-AC21 a negative integer string" "EB-30" "$pf" 16 refused '"p-15"' policy.param_invalid
ans "SH-AC21 an empty integer" "EB-30" "$pf" 17 refused '"p-16"' policy.param_invalid
ans "SH-AC21 a parameter that is an array" "EB-32" "$pf" 18 refused '"p-17"' policy.param_invalid
{ q p-20 t/long '{"msg":"'"$(rep a 300)"'"}'; q p-21 t/long '{"msg":"'"$(rep a 256)"'"}'; q p-22 t/long '{"msg":"'"$(rep a 257)"'"}'; } | run msg300
ans "SH-AC21 a value of 300 characters" "EB-31" "$W/out.msg300" 2 refused '"p-20"' policy.param_invalid
ans "SH-AC21 a value of exactly 256 bytes is served" "EB-31" "$W/out.msg300" 3 collected '"p-21"'
ans "SH-AC21 a value of 257 bytes is refused" "EB-31" "$W/out.msg300" 4 refused '"p-22"' policy.param_invalid

# ---------------------------------------------------------------- AC22, AC23: cap and truncation
{ q h-20 t/huge; q h-21 t/stdin; q h-22 t/hostname; } | run huge
hg=$W/out.huge
has "SH-AC23 2 MB of output is truncated" "EB-52" "$hg" '"re":"h-20","body":{"items":[{"value":"AAAA'
has "SH-AC23 truncated is true" "EB-52" "$hg" '"truncated":true'
_sz=$(wc -c <"$hg"); [ "$_sz" -lt 20000 ] && ok "SH-AC23 the whole answer stays small ($_sz bytes)" "EB-52" || no "SH-AC23 the whole answer stays small" "$_sz bytes"
has "SH-AC23 the session goes on" "EB-52" "$hg" '"re":"h-22","body":{"items"'
{ q h-23 t/bigfile; q h-24 t/globord1; q h-25 t/globord2; q h-26 t/glob64; q h-27 t/hostname; } | run trunc
tr=$W/out.trunc
ans "SH-AC23 a file larger than the cap is truncated" "EB-52" "$tr" 2 collected '"h-23"'
case $(ln "$tr" 2) in *'"truncated":true'*) ok "SH-AC23 truncated is true for a big file" "EB-52" ;; *) no "SH-AC23 truncated is true for a big file" "$(ln "$tr" 2 | cut -c1-100)" ;; esac
case $(ln "$tr" 3) in *'"truncated":true'*) ok "SH-AC23 glob, big file in the middle" "EB-53" ;; *) no "SH-AC23 glob, big file in the middle" "$(ln "$tr" 3 | cut -c1-100)" ;; esac
case $(ln "$tr" 4) in *'"truncated":true'*) ok "SH-AC23 glob, big file first" "EB-53" ;; *) no "SH-AC23 glob, big file first" "$(ln "$tr" 4 | cut -c1-100)" ;; esac
_n=$(ln "$tr" 5 | awk '{ print gsub(/"value":/, "&") }')
if [ "$_n" -le 64 ] && [ "$_n" -ge 1 ]; then ok "SH-AC23 a glob of 70 files gives at most 64 items ($_n)" "EB-39"; else no "SH-AC23 a glob of 70 files gives at most 64 items" "$_n"; fi
case $(ln "$tr" 5) in *'"truncated":true'*) ok "SH-AC23 truncated is true past 64 files" "EB-39" ;; *) no "SH-AC23 truncated is true past 64 files" "no" ;; esac
case $(ln "$tr" 6) in *'"truncated":false'*) ok "SH-AC23 a complete result is not marked truncated" "EB-52" ;; *) no "SH-AC23 a complete result is not marked truncated" "no" ;; esac

# cost of the escaper and of the request parser grows linearly: 64 KiB of text with quotes, a
# request of about 65 000 bytes, and one made of escapes, each within a generous bound
awk 'BEGIN { for (k = 0; k < 1024; k++) print "line \"quoted\" \\ back" sprintf("%03d", k % 1000) " 0123456789012345678901234567890123" }' >"$W/perf.txt"
head -c 65536 "$W/perf.txt" >"$W/perf64.txt"
cat >"$W/pol-perf.json" <<POL
{ "policy_version": "0.1",
  "capabilities": [
    { "name": "f/whole", "kind": "collect", "steps": [ { "read_file": "$W/perf64.txt" } ] },
    { "name": "f/quotes", "kind": "collect", "steps": [ { "run": ["sh", "$TESTS/gen.sh", "quotes64k"] } ] }
  ] }
POL
t0=$(date +%s); q f-1 f/whole | run perfwhole --policy "$W/pol-perf.json"; t1=$(date +%s); _d=$((t1 - t0))
info "a 64 KiB whole read answered in $_d s"
has "SH-AC23 a 64 KiB whole read is complete" "EB-52" "$W/out.perfwhole" '"re":"f-1","body":{"items":[{"path":"'"$W"'/perf64.txt","value":"line \"quoted\" \\ back000'
[ "$_d" -le 10 ] && ok "SH-AC23 a 64 KiB whole read within 10 s ($_d s)" "EB-48 EB-52" || no "SH-AC23 a 64 KiB whole read within 10 s" "$_d s"
t0=$(date +%s); q f-2 f/quotes | run perfquotes --policy "$W/pol-perf.json"; t1=$(date +%s); _d=$((t1 - t0))
info "64 KiB of quotes (all escaped) answered in $_d s"
[ "$_d" -le 10 ] && ok "SH-AC23 64 KiB of characters that all need an escape within 10 s ($_d s)" "EB-48" || no "SH-AC23 64 KiB of characters that all need an escape within 10 s" "$_d s"
{ printf '{"v":"0.1","id":"f-3","type":"collect","body":{"collection":"t/hostname","pad":"'; rep a 64900; printf '"}}\n'; q f-4 t/hostname; } >"$W/in.req65k"
t0=$(date +%s); run req65k <"$W/in.req65k"; t1=$(date +%s); _d=$((t1 - t0))
info "a request of about 65 000 bytes parsed in $_d s"
ans "SH-AC13 a request of about 65 000 bytes is served" "EB-19" "$W/out.req65k" 2 collected '"f-3"'
[ "$_d" -le 10 ] && ok "SH-AC13 parsing a request of about 65 000 bytes within 10 s ($_d s)" "EB-10 EB-19" || no "SH-AC13 parsing a request of about 65 000 bytes within 10 s" "$_d s"
{ printf '{"v":"0.1","id":"f-5","type":"collect","body":{"collection":"t/hostname","pad":"'; awk 'BEGIN { for (k = 0; k < 30000; k++) printf "\\\"" }'; printf '"}}\n'; q f-6 t/hostname; } >"$W/in.reqesc"
_sz=$(wc -c <"$W/in.reqesc")
t0=$(date +%s); run reqesc <"$W/in.reqesc"; t1=$(date +%s); _d=$((t1 - t0))
info "a request of $_sz bytes made of escapes parsed in $_d s"
[ "$_d" -le 10 ] && ok "SH-AC13 parsing a request made of escapes within 10 s ($_d s)" "EB-10" || no "SH-AC13 parsing a request made of escapes within 10 s" "$_d s"

# ---------------------------------------------------------------- AC24: deadlines without timeout(1)
info "timeout(1): $(command -v timeout || echo absent)"
t0=$(date +%s); { q t-1 t/sleepdirect; q t-2 t/hostname; } | run to1; t1=$(date +%s)
_d=$((t1 - t0))
ans "SH-AC24 a sleeping child is stopped, timed_out is true" "EB-54" "$W/out.to1" 2 collected '"t-1"'
has "SH-AC24 timed_out is true and exit_code is null" "EB-54" "$W/out.to1" '"exit_code":null,"truncated":false,"timed_out":true'
ans "SH-AC24 the next request is served" "EB-54" "$W/out.to1" 3 collected '"t-2"'
[ "$_d" -le 5 ] && ok "SH-AC24 answered within 5 s ($_d s)" "EB-54" || no "SH-AC24 answered within 5 s" "$_d s"
t0=$(date +%s); { q t-3 t/endless; q t-4 t/hostname; } | run to2; t1=$(date +%s)
has "SH-AC24 endless output is capped" "EB-52 EB-54" "$W/out.to2" '"re":"t-3","body":{"items":[{"value":"AAAA'
ans "SH-AC24 the session goes on after endless output" "EB-54" "$W/out.to2" 3 collected '"t-4"'
t0=$(date +%s); { q t-5 t/hang; q t-6 t/hostname; } | run to3; t1=$(date +%s)
_d=$((t1 - t0))
info "grandchild keeps the output open (sleep 6): 2 requests answered in $_d s"
ans "SH-AC24 a grandchild holding the output: the request is answered" "EB-56" "$W/out.to3" 2 collected '"t-5"'
ans "SH-AC24 a grandchild holding the output: the next request is served" "EB-56" "$W/out.to3" 3 collected '"t-6"'
[ "$_d" -le 10 ] && ok "SH-AC24 both answered within 10 s ($_d s)" "EB-56" || no "SH-AC24 both answered within 10 s" "$_d s"
cat >"$W/policy-defaults.json" <<POL
{ "policy_version": "0.1",
  "capabilities": [
    { "name": "d/sleep", "kind": "collect", "steps": [ { "run": ["sleep", "30"] } ] },
    { "name": "d/big", "kind": "collect", "steps": [ { "run": ["sh", "$TESTS/gen.sh", "big100k"] }, { "extract": { "kind": "line", "n": 1 } } ] }
  ] }
POL
t0=$(date +%s); { q d-1 d/sleep; q d-2 d/big; } | $EXEC --policy "$W/policy-defaults.json" >"$W/out.def" 2>/dev/null; t1=$(date +%s)
emit defaults "$W/out.def"
_d=$((t1 - t0))
has "SH-AC24 the default deadline is 10 s" "EB-55" "$W/out.def" '"re":"d-1","body":{"items":[{"value":"\n"}],"exit_code":null,"truncated":false,"timed_out":true'
[ "$_d" -ge 8 ] && [ "$_d" -le 13 ] && ok "SH-AC24 the default deadline took $_d s" "EB-55" || no "SH-AC24 the default deadline took $_d s" "expected about 10"
printf '{"v":"0.1","id":"dh-1","type":"hello","body":{}}\n' | run defhello --policy "$W/policy-defaults.json"
has "SH-AC15 posture is null when the policy has none" "EB-25" "$W/out.defhello" '"posture":null,"policy":{"state":"ok"'
has "SH-AC24 the default output cap is 65536 bytes" "EB-52" "$W/out.def" '"re":"d-2","body":{"items":[{"value":"AAAA'

# ---------------------------------------------------------------- AC25, AC26: policy
mkpol() { printf '%s\n' "$2" >"$W/pol-$1.json"; }
pol_closed() { # NAME POLICYFILE STATE IDS
  printf '%s\n%s\n%s\n' '{"v":"0.1","id":"n-0","type":"hello","body":{}}' "$(q n-1 t/hostname)" "$(q n-2 unknown/x)" | run "pc-$1" --policy "$2"
  _f=$W/out.pc-$1
  if ans "SH-AC25 $1: hello says $3" "$4" "$_f" 2 hello '"n-0"' && grep -q "\"state\":\"$3\"" "$_f" \
     && ans "SH-AC25 $1: collect gets policy_unavailable" "EB-60" "$_f" 3 error '"n-1"' executor.policy_unavailable \
     && ans "SH-AC25 $1: an unknown name too" "EB-60" "$_f" 4 error '"n-2"' executor.policy_unavailable; then
    hasnot "SH-AC25 $1: nothing collected" "EB-60" "$_f" '"collected"'
  else no "SH-AC25 $1: hello says $3" "$(ln "$_f" 2 | cut -c1-200)"; fi
}
pol_closed missing "$W/nonexistent.json" missing "EB-26 EB-59"
: >"$W/pol-empty.json"; pol_closed empty "$W/pol-empty.json" invalid "EB-26 EB-59"
printf 'not json at all\n' >"$W/pol-notjson.json"; pol_closed notjson "$W/pol-notjson.json" invalid "EB-59"
sed 's/"policy_version": "0.1"/"policy_version": "9.9"/' "$POLICY" >"$W/pol-ver.json"; pol_closed "policy_version 9.9" "$W/pol-ver.json" invalid "EB-58"
sed 's/"posture": "observation_only"/"posture": "x", "posture": "y"/' "$POLICY" >"$W/pol-dup.json"; pol_closed "duplicate key" "$W/pol-dup.json" invalid "EB-59"
sed 's/"posture": "observation_only"/"extra": 1, "posture": "observation_only"/' "$POLICY" >"$W/pol-extra.json"; pol_closed "unknown top-level key" "$W/pol-extra.json" invalid "EB-57"
sed 's/"name": "t\/hostname", "kind": "collect"/"name": "t\/hostname", "kind": "collect", "color": "red"/' "$POLICY" >"$W/pol-extra2.json"; pol_closed "unknown capability key" "$W/pol-extra2.json" invalid "EB-57"
sed 's/{ "kind": "line", "n": 1 }/{ "kind": "line", "n": 1, "m": 2 }/' "$POLICY" >"$W/pol-extra3.json"; pol_closed "unknown extractor key" "$W/pol-extra3.json" invalid "EB-57"
sed 's/"timeout_s": 2/"timeout_s": "2"/' "$POLICY" >"$W/pol-type.json"; pol_closed "limit of the wrong type" "$W/pol-type.json" invalid "EB-57"
printf '%s\n' '{"policy_version": "0.1"}' >"$W/pol-nocaps.json"; pol_closed "no capabilities key" "$W/pol-nocaps.json" invalid "EB-57"
sed 's/"posture": "observation_only"/"posture": "Bad Posture"/' "$POLICY" >"$W/pol-posture.json"; pol_closed "posture outside [a-z_]{1,32}" "$W/pol-posture.json" invalid "EB-57"
sed 's/"glob": true/"glob": null/' "$POLICY" >"$W/pol-globnull.json"; pol_closed "glob that is null" "$W/pol-globnull.json" invalid "EB-57"
sed 's/"max_output_bytes": 4096/"max_output_bytes": 1048577/' "$POLICY" >"$W/pol-bigcap.json"; pol_closed "max_output_bytes above 1 MiB" "$W/pol-bigcap.json" invalid "EB-57"
sed 's/"max_output_bytes": 4096/"max_output_bytes": 1048576/' "$POLICY" >"$W/pol-maxcap.json"
printf '{"v":"0.1","id":"mc-1","type":"hello","body":{}}\n' | run maxcap --policy "$W/pol-maxcap.json"
has "SH-AC25 max_output_bytes of exactly 1 MiB is valid" "EB-57" "$W/out.maxcap" '"policy":{"state":"ok"'
printf '{"policy_version": "0.1", "capabilities": []}\n' >"$W/pol-emptycaps.json"
printf '%s\n' "$(q n-9 t/hostname)" | run emptycaps --policy "$W/pol-emptycaps.json"
ans "SH-AC25 an empty list of capabilities is a valid policy" "EB-57" "$W/out.emptycaps" 2 refused '"n-9"' policy.action_not_permitted
if [ "$(id -u)" != 0 ]; then
  cp "$POLICY" "$W/pol-unreadable.json"; chmod 000 "$W/pol-unreadable.json"
  pol_closed unreadable "$W/pol-unreadable.json" missing "EB-59"
fi
printf '{"v":"9.9","id":"o-9","type":"collect","body":{"collection":"t/hostname"}}\n{"v":"0.1","id":"o-10","type":"bogus"}\n' | run order --policy "$W/nonexistent.json"
ans "SH-AC25 the version is checked before the policy state" "EB-27" "$W/out.order" 2 refused '"o-9"' protocol.unsupported_version
ans "SH-AC25 the type is checked before the policy state" "EB-27" "$W/out.order" 3 refused '"o-10"' protocol.malformed
printf '%s\n%s\n' "$(q o-11 'bad name')" "$(q o-12 t/hostname)" | run order2 --policy "$W/nonexistent.json"
ans "SH-AC25 the policy state is checked before the name" "EB-27" "$W/out.order2" 2 error '"o-11"' executor.policy_unavailable
printf '%s\n%s\n' "$(q o-13 'bad name')" "$(q o-14 t/safe '{"msg":"a;b"}')" | run order3
ans "SH-AC25 the name is checked before the parameters" "EB-27" "$W/out.order3" 2 refused '"o-13"' protocol.malformed
ans "SH-AC25 then the parameters" "EB-27" "$W/out.order3" 3 refused '"o-14"' policy.param_invalid

cat >"$W/pol-unsafe.raw" <<POL
{ "policy_version": "0.1",
  "capabilities": [
    { "name": "u/ctl", "kind": "collect", "steps": [ { "run": ["printf", "a\nb"] } ] },
    { "name": "u/uni", "kind": "collect", "steps": [ { "run": ["printf", "@E9@"] } ] },
    { "name": "u/ext", "kind": "collect", "steps": [ { "read_file": "$W/data.txt" }, { "extract": { "kind": "bogus" } } ] },
    { "name": "u/empty", "kind": "collect", "steps": [ { "run": [] } ] },
    { "name": "u/glob", "kind": "collect", "steps": [ { "read_file": "$W/g dir/*", "glob": true } ] },
    { "name": "u/pfirst", "kind": "collect", "params": [ { "name": "x", "type": "integer" } ], "steps": [ { "run": [ { "param": "x" } ] } ] },
    { "name": "u/pundecl", "kind": "collect", "steps": [ { "run": ["printf", { "param": "nope" }] } ] },
    { "name": "u/kvmissing", "kind": "collect", "steps": [ { "read_file": "$W/data.txt" }, { "extract": { "kind": "key_value", "separator": ":" } } ] },
    { "name": "u/ptype", "kind": "collect", "params": [ { "name": "x", "type": "float" } ], "steps": [ { "run": ["printf", "x"] } ] },
    { "name": "u/ere1", "kind": "collect", "params": [ { "name": "x", "type": "string", "pattern": "^a" } ], "steps": [ { "run": ["printf", { "param": "x" }] } ] },
    { "name": "u/ere2", "kind": "collect", "params": [ { "name": "x", "type": "string", "pattern": "a{300}" } ], "steps": [ { "run": ["printf", { "param": "x" }] } ] },
    { "name": "u/ere3", "kind": "collect", "params": [ { "name": "x", "type": "string", "pattern": "(ab" } ], "steps": [ { "run": ["printf", { "param": "x" }] } ] },
    { "name": "u/dash", "kind": "collect", "steps": [ { "run": ["-n", "x"] } ] },
    { "name": "u/evalp", "kind": "collect", "params": [ { "name": "x", "type": "string", "pattern": "[A-Za-z ]{1,40}" } ], "steps": [ { "run": ["eval", { "param": "x" }] } ] },
    { "name": "u/evalc", "kind": "collect", "steps": [ { "run": ["eval", "touch PWNB"] } ] },
    { "name": "u/fn", "kind": "collect", "steps": [ { "run": ["usage"] } ] },
    { "name": "u/ereok", "kind": "collect", "params": [ { "name": "x", "type": "string", "pattern": "([a-c]|[[:digit:]]){1,3}.*x+y?" } ], "steps": [ { "run": ["printf", "%s\\\\n", { "param": "x" }] } ] },
    { "name": "u/ok", "kind": "collect", "steps": [ { "read_file": "$W/data.txt" }, { "extract": { "kind": "line", "n": 1 } } ] }
  ] }
POL
sed 's/@E9@/\\u00e9/' "$W/pol-unsafe.raw" >"$W/pol-unsafe.json"   # the six ASCII characters backslash u 0 0 e 9
{ q u-1 u/ctl; q u-2 u/uni; q u-3 u/ext; q u-4 u/empty; q u-5 u/glob; q u-6 u/pfirst '{"x":"1"}'; q u-7 u/pundecl; q u-8 u/kvmissing; q u-9 u/ptype; q u-10 u/ok
  q u-11 u/ere1 '{"x":"a"}'; q u-12 u/ere2 '{"x":"a"}'; q u-13 u/ere3 '{"x":"ab"}'; q u-14 u/dash
  q u-15 u/evalp '{"x":"touch PWNB"}'; q u-16 u/evalc; q u-17 u/fn; q u-18 u/ereok '{"x":"ab1x"}'; } | run unsafe --policy "$W/pol-unsafe.json"
uf=$W/out.unsafe
ans "SH-AC26 a control character in the argv" "EB-61" "$uf" 2 error '"u-1"' executor.policy_invalid
ans "SH-AC26 a non-ASCII escape in the argv" "EB-61" "$uf" 3 error '"u-2"' executor.policy_invalid
ans "SH-AC26 an unknown extractor kind" "EB-61" "$uf" 4 error '"u-3"' executor.policy_invalid
ans "SH-AC26 an empty command" "EB-61" "$uf" 5 error '"u-4"' executor.policy_invalid
ans "SH-AC26 a glob path with whitespace" "EB-61" "$uf" 6 error '"u-5"' executor.policy_invalid
ans "SH-AC26 a parameter as the command" "EB-34 EB-61" "$uf" 7 error '"u-6"' executor.policy_invalid
ans "SH-AC26 a parameter that is not declared" "EB-34 EB-61" "$uf" 8 error '"u-7"' executor.policy_invalid
ans "SH-AC26 key_value without a key" "EB-61" "$uf" 9 error '"u-8"' executor.policy_invalid
ans "SH-AC26 an unknown parameter type" "EB-61" "$uf" 10 error '"u-9"' executor.policy_invalid
ans "SH-AC26 the other capabilities are still served" "EB-61" "$uf" 11 collected '"u-10"'
ans "SH-AC26 a pattern with an anchor is outside the EB-31 subset" "EB-31 EB-61" "$uf" 12 error '"u-11"' executor.policy_invalid
ans "SH-AC26 a pattern with a bound of 256 or more" "EB-31 EB-61" "$uf" 13 error '"u-12"' executor.policy_invalid
ans "SH-AC26 a pattern with an unbalanced group" "EB-31 EB-61" "$uf" 14 error '"u-13"' executor.policy_invalid
ans "SH-AC26 a command that starts with a dash" "EB-61" "$uf" 15 error '"u-14"' executor.policy_invalid
ans "SH-AC26 a pattern inside the subset is served" "EB-31" "$uf" 19 collected '"u-18"'
has "SH-AC26 a pattern inside the subset gives the value" "EB-31" "$uf" '"re":"u-18","body":{"items":[{"value":"ab1x\n"}]'
rx "SH-AC19 a parameter given to the command eval is never evaluated (exit 127)" "EB-35" "$uf" '"re":"u-15","body":\{.*"exit_code":127,'
rx "SH-AC19 the command eval is not found, only programs are run (exit 127)" "EB-35" "$uf" '"re":"u-16","body":\{.*"exit_code":127,'
rx "SH-AC19 a function of the executor is not callable as a command (exit 127)" "EB-35" "$uf" '"re":"u-17","body":\{.*"exit_code":127,'
[ ! -e "$W/PWNB" ] && ok "SH-AC19 eval of a parameter created nothing" "EB-35" || no "SH-AC19 eval of a parameter created nothing" "PWNB exists"
hasnot "SH-AC26 an unsafe capability collects nothing" "EB-61" "$uf" '"re":"u-1","body":{"items"'

# policy read once at the start of a session
cp "$POLICY" "$W/policy-live.json"
{ q r-1 t/hostname; sleep 1; sed 's|t/hostname|t/gone|' "$POLICY" >"$W/pl.tmp"; mv "$W/pl.tmp" "$W/policy-live.json"; q r-2 t/hostname; } | run live --policy "$W/policy-live.json"
ans "SH-AC25 the policy is read once at the start of a session" "EB-63" "$W/out.live" 3 collected '"r-2"'

# ---------------------------------------------------------------- AC27: target-side log
rm -f "$W"/executor.log*
KEEPLOG=1
{ i=0; while [ $i -lt 30 ]; do q l-$i t/hostname; i=$((i + 1)); done; q l-x unknown/x; } | run logs
nlog=$(ls "$W"/executor.log* 2>/dev/null | wc -l)
if [ "$nlog" -ge 2 ] && [ "$nlog" -le 3 ]; then ok "SH-AC27 31 requests rotate the log ($nlog files)" "EB-66"; else no "SH-AC27 31 requests rotate the log" "files=$nlog"; fi
big=$(cat "$W"/executor.log* | wc -c)
[ "$big" -lt 2200 ] && ok "SH-AC27 the log is bounded ($big bytes)" "EB-66" || no "SH-AC27 the log is bounded" "$big bytes"
cat "$W"/executor.log* >"$W/all.log"
has "SH-AC27 the refusal of unknown/x is logged" "EB-64" "$W/all.log" '"capability":"unknown/x"'
has "SH-AC27 a refusal has outcome refused" "EB-64" "$W/all.log" '"outcome":"refused","code":"policy.action_not_permitted"'
has "SH-AC27 a served request has outcome ok" "EB-64" "$W/all.log" '"outcome":"ok"'
rm -f "$W"/executor.log*
{ q l-p1 t/safe '{"msg":"SECRETVALUE"}'; q l-p2 t/safe '{"msg":"a;b"}'; q l-p3 t/hostname; printf 'garbage\n'; printf '{"v":"0.1","id":"l-h","type":"hello"}\n'; } | run logp
cat "$W"/executor.log* >"$W/p.log"
hasnot "SH-AC27 parameter values are never logged" "EB-65" "$W/p.log" 'SECRETVALUE'
hasnot "SH-AC27 refused parameter values are never logged either" "EB-65" "$W/p.log" 'a;b'
has "SH-AC27 an error is logged" "EB-64" "$W/p.log" '"outcome":"refused","code":"protocol.malformed"'
_n=$(awk 'END { print NR }' "$W/p.log")
[ "$_n" -eq 5 ] && ok "SH-AC27 one log line per request" "EB-64" || no "SH-AC27 one log line per request" "lines=$_n"
rm -f "$W"/executor.log*
_ok=1; _max=0
_r=0; while [ $_r -lt 200 ]; do
  q "l-$_r" t/hostname | run "logmany-$_r"
  _n=$(ls "$W"/executor.log* 2>/dev/null | wc -l)
  [ "$_n" -gt "$_max" ] && _max=$_n
  [ "$_n" -le 3 ] || _ok=0
  _r=$((_r + 1))
done
[ $_ok -eq 1 ] && ok "SH-AC27 200 requests never leave more than keep+1 files (max $_max, counted after each request)" "EB-66" || no "SH-AC27 200 requests never leave more than keep+1 files" "max files=$_max"
KEEPLOG=0
rm -f "$W"/executor.log*
printf '{"v":"0.1","id":"nl-1","type":"collect","body":{"collection":"t/hostname"}}\n' | run nolog --log "$W/no-such-dir/executor.log"
ans "SH-AC27 a log that cannot be written does not change the answer" "EB-67" "$W/out.nolog" 2 collected '"nl-1"'
printf '{"v":"0.1","id":"ol-1","type":"collect","body":{"collection":"t/hostname"}}\n' | run optlog --log "$W/other.log"
[ -s "$W/other.log" ] && ok "SH-AC27 the log option overrides the policy path" "EB-64" || no "SH-AC27 the log option overrides the policy path" "no other.log"

# ---------------------------------------------------------------- AC32: README example
_req=$(grep -m 1 '^{"v":"0.1","id":"readme-1"' "$EXDIR/README.md")
if [ -n "$_req" ]; then
  printf '%s\n' "$_req" | $EXEC --policy "$EXDIR/policy.example.json" >"$W/out.readme" 2>/dev/null
  emit readme "$W/out.readme"
  ans "SH-AC32 the README example gets a collected answer on the example policy" "" "$W/out.readme" 2 collected '"readme-1"'
else
  no "SH-AC32 the README example gets a collected answer on the example policy" "no example request in README.md"
fi

printf '%s\n' "SUMMARY|pass=$PASS fail=$FAILN"
[ "$FAILN" -eq 0 ]
