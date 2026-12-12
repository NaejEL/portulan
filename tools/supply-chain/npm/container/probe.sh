#!/usr/bin/env bash
# Isolation probe, sourced by build-in.sh and e2e-in.sh before anything is compiled or
# run (AC6, ADR 0016). Any failed check aborts, and so does a missing tool: it fails closed.
#   fe_probe GATEWAY EXPECTED_ENV_NAMES   (names sorted, comma separated)

probe_fail() { echo "PROBE FAIL: $*" >&2; exit 1; }

probe_need() {
  local t
  for t in "$@"; do
    command -v "$t" >/dev/null 2>&1 || probe_fail "the probe needs '$t', which is missing (a probe that cannot run is a failed probe)"
  done
}

# probe_tcp HOST PORT: passes only if the connection fails in a way that shows there is
# no network (unreachable, no route, or no answer). A refusal means a peer answered.
probe_tcp() {
  local host="$1" port="$2" out rc=0
  out="$(timeout 3 bash -c "exec 3<>/dev/tcp/$host/$port" 2>&1)" || rc=$?
  case "$rc" in
    0) probe_fail "a TCP connection to $host:$port succeeded" ;;
    124) return 0 ;;
  esac
  case "$out" in
    *"Network is unreachable"*|*"No route to host"*) return 0 ;;
    *"Connection refused"*) probe_fail "$host:$port refused the connection: a peer answered, so the network is reachable" ;;
    *) probe_fail "TCP connection to $host:$port failed in an unrecognised way (exit $rc): $out" ;;
  esac
}

fe_probe() {
  local gateway="$1" expected="$2" ifaces rc=0 port names s
  probe_need timeout getent bash awk sort paste tr cut find

  ifaces="$(awk -F: 'NR>2 {gsub(/ /, "", $1); print $1}' /proc/net/dev | sort | paste -sd,)"
  [ "$ifaces" = "lo" ] || probe_fail "(a) network interfaces are '$ifaces', expected only 'lo'"
  echo "probe (a) PASS: the only network interface is lo"

  timeout 5 getent hosts example.com >/dev/null 2>&1 || rc=$?
  # 0: resolved. 2: not found. 124: timed out. 126/127: the tool did not run.
  case "$rc" in
    0) probe_fail "(b) a public DNS name resolved" ;;
    2|124) ;;
    *) probe_fail "(b) getent failed to run properly (exit $rc)" ;;
  esac
  echo "probe (b) PASS: DNS resolution of a public name fails"

  for port in 53 80 443; do probe_tcp 1.1.1.1 "$port"; done
  echo "probe (c) PASS: TCP connection to a public IP fails"

  [[ "$gateway" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || probe_fail "(d) no gateway address given"
  for port in 22 53 80 443; do probe_tcp "$gateway" "$port"; done
  echo "probe (d) PASS: TCP connection to the host gateway ($gateway) fails"

  names="$(tr '\0' '\n' </proc/$$/environ | cut -d= -f1 | sort | paste -sd,)"
  [ "$names" = "$expected" ] || probe_fail "environment variables are '$names', expected '$expected'"
  [[ "$HOME" == /tmp/* ]] || probe_fail "HOME is not the container's own"
  for s in /var/run/docker.sock /run/docker.sock /run/podman/podman.sock; do
    [ ! -e "$s" ] || probe_fail "container runtime socket $s is present"
  done
  if [ -n "$(find /run /var/run /tmp /src /sc /policy -type s 2>/dev/null | head -n1)" ]; then
    probe_fail "a socket file is present"
  fi
  [ -z "$(find /src -name .git 2>/dev/null | head -n1)" ] || probe_fail "/src contains a .git entry"
  echo "probe (env, sockets) PASS: environment limited to $expected, no container-runtime socket, no .git"
  echo "isolation probe: PASS"
}
