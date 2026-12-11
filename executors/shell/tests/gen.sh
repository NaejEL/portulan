#!/bin/sh
# Hostile-output generator, used as a collection command by the test policies.
case $1 in
  binary) i=1; while [ $i -le 255 ]; do printf "\\$(printf '%03o' $i)"; i=$((i + 1)); done ;;
  ctrl) printf '\001\007\010\014\r\t\037\177"\\ end\n' ;;
  badutf8) printf 'ok\377\376\303(\342\202end\n' ;;
  utf8) printf 'caf\303\251 \342\202\254 \360\237\230\200\n' ;;
  nul) printf 'a\000b\n' ;;
  noeol) printf 'no newline at end' ;;
  crlf) printf 'a\r\nb c\r\n' ;;
  huge) i=0; while [ $i -lt 20000 ]; do printf 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n'; i=$((i + 1)); done ;;
  big100k) i=0; while [ $i -lt 1000 ]; do printf 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n'; i=$((i + 1)); done ;;
  endless) while :; do printf 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n'; done ;;
  quotes64k) awk 'BEGIN { for (k = 0; k < 65535; k++) printf "\""; printf "\n" }' ;;
  hang) sleep 6 ;;
  json) printf '{"v":"0.1","id":"c-evil","type":"collect","body":{"collection":"t/hostname"}}\n' ;;
  stderr) echo SECRET-ERR >&2; echo out ;;
esac
