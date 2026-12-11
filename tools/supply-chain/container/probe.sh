#!/usr/bin/env bash
# Isolation probe, run inside the build container before anything is compiled
# (ADR 0016). Sourced by run.sh. Any failed check aborts the run, and so does a
# missing tool: the probe fails closed.

probe_fail() { echo "PROBE FAIL: $*" >&2; exit 1; }

probe_need() {
  local t
  for t in "$@"; do
    command -v "$t" >/dev/null 2>&1 || probe_fail "the probe needs '$t', which is missing (a probe that cannot run is a failed probe)"
  done
}

# probe_tcp HOST PORT: passes (returns 0) only if the connection fails in a way that
# shows there is no network: "network is unreachable", "no route to host", or no
# answer before the timeout. A refusal proves that a peer answered: that is a
# reachable network, so it fails. So does a successful connection, and so does any
# error that is not recognised (fail closed).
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

# Network: loopback only; no DNS; no route to a public IP or to the host gateway.
probe_network() {
  local gateway="$1" ifaces rc=0 port
  probe_need timeout getent bash awk sort paste
  ifaces="$(awk -F: 'NR>2 {gsub(/ /, "", $1); print $1}' /proc/net/dev | sort | paste -sd,)"
  [ "$ifaces" = "lo" ] || probe_fail "(a) network interfaces are '$ifaces', expected only 'lo'"
  echo "probe (a) PASS: the only network interface is lo"

  timeout 5 getent hosts example.com >/dev/null 2>&1 || rc=$?
  # 0: resolved. 2: not found. 124: timed out. 127/126: the tool did not run.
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
}

# The pseudo-filesystem mounts that Docker itself creates. Path and filesystem type are
# not enough: a host directory can be bind-mounted at an allow-listed path. So the
# mount root (field 4 of mountinfo), the mount source, the super options and the
# device number are checked too. Arguments: path root fstype source super dev dev-of-/dev.
# Only an exact match is skipped; every other mount is checked, wherever it is.
probe_standard_mount() {
  local mp="$1" root="$2" fstype="$3" source="$4" super="$5" dev="$6" devdev="$7"
  case "$mp:$fstype" in
    /proc:proc) [ "$root" = / ] ;;
    /proc/bus:proc) [ "$root" = /bus ] ;;
    /proc/fs:proc) [ "$root" = /fs ] ;;
    /proc/irq:proc) [ "$root" = /irq ] ;;
    /proc/sys:proc) [ "$root" = /sys ] ;;
    /proc/sysrq-trigger:proc) [ "$root" = /sysrq-trigger ] ;;
    # Masked files: Docker bind-mounts /dev/null, which lives in the container's /dev tmpfs.
    /proc/kcore:tmpfs|/proc/keys:tmpfs|/proc/latency_stats:tmpfs|/proc/timer_list:tmpfs|/proc/timer_stats:tmpfs|/proc/interrupts:tmpfs)
      [ "$root" = /null ] && [ "$source" = tmpfs ] && [ "$dev" = "$devdev" ] ;;
    # Masked directories: an empty read-only tmpfs of 4 KiB, a device of its own.
    /proc/acpi:tmpfs|/proc/scsi:tmpfs|/proc/asound:tmpfs|/sys/firmware:tmpfs|/sys/devices/virtual/powercap:tmpfs|/sys/devices/system/cpu/cpu[0-9]*/thermal_throttle:tmpfs)
      [ "$root" = / ] && [ "$source" = tmpfs ] && [ "$dev" != "$devdev" ] && [[ "$super" == ro,size=4k,nr_inodes=1,* ]] ;;
    /sys:sysfs|/sys/fs/cgroup:cgroup|/sys/fs/cgroup:cgroup2|/dev/pts:devpts|/dev/mqueue:mqueue) [ "$root" = / ] ;;
    /dev:tmpfs) [ "$root" = / ] && [ "$source" = tmpfs ] ;;
    /dev/shm:tmpfs) [ "$root" = / ] && [ "$source" = shm ] ;;
    *) return 1 ;;
  esac
}

# Secrets: environment, mounts, sockets, host home.
probe_secrets() {
  local host_home="$1" names expected
  probe_need tr cut sort paste find awk
  names="$(tr '\0' '\n' </proc/$$/environ | cut -d= -f1 | sort | paste -sd,)"
  expected="CARGO_HOME,CARGO_TARGET_DIR,HOME,PATH"
  [ "$names" = "$expected" ] || probe_fail "environment variables are '$names', expected '$expected'"
  echo "probe (env) PASS: environment limited to $expected"

  # (An SSH agent variable is refused by the check above: it is not one of the four.)
  [ "$HOME" != "$host_home" ] && [[ "$HOME" == /tmp/* ]] || probe_fail "HOME is not the container's own"
  [ ! -e "$host_home" ] || probe_fail "the host home directory $host_home exists in the container"

  local s
  for s in /var/run/docker.sock /run/docker.sock /run/podman/podman.sock; do
    [ ! -e "$s" ] || probe_fail "container runtime socket $s is present"
  done
  if [ -n "$(find /run /var/run /tmp /src /cache /dev /sc /policy -type s 2>/dev/null | head -n1)" ]; then
    probe_fail "a socket file is present"
  fi
  # `find -type s` can miss a socket bind-mounted over a single file; test each entry.
  for s in /run/* /var/run/* /tmp/* /src/* /cache/* /dev/* /sc/* /policy/*; do
    [ ! -S "$s" ] || probe_fail "a socket file is present: $s"
  done
  local git_found
  git_found="$(find /src -name .git 2>/dev/null | head -n1)"
  [ -z "$git_found" ] || probe_fail "/src contains a .git entry: $git_found"
  echo "probe (sockets) PASS: no container-runtime socket, no SSH agent, no .git at any depth"

  # Mounts: only the expected ones, with the expected access modes.
  local mp opts root dev fstype source super devdev seen=""
  devdev="$(awk '$5 == "/dev" {print $3}' /proc/self/mountinfo)"
  while read -r mp opts root dev fstype source super; do
    # A socket bind-mounted as a single file can be missed by `find`: test every mount point.
    [ ! -S "$mp" ] || probe_fail "mount point $mp is a socket"
    case "$mp" in
      /|/etc/hostname|/etc/hosts|/etc/resolv.conf) ;;
      *) probe_standard_mount "$mp" "$root" "$fstype" "$source" "$super" "$dev" "$devdev" && continue
         seen="$seen $mp"
         if [ "$host_home" = "$root" ] || [[ "$host_home" == "$root"/* ]]; then
           probe_fail "mount $mp exposes the host home directory (root $root)"
         fi ;;
    esac
    case "$mp" in
      /) [[ ",$opts," == *,ro,* ]] || probe_fail "the root filesystem is writable" ;;
      /src|/sc|/cache|/policy/deny.toml) [[ ",$opts," == *,ro,* ]] || probe_fail "$mp is not read-only" ;;
      /target|/tmp) [[ ",$opts," == *,rw,* ]] || probe_fail "$mp is not writable" ;;
    esac
  done < <(awk '{for (i = 7; i <= NF && $i != "-"; i++); print $5, $6, $4, $3, $(i + 1), $(i + 2), $(i + 3)}' /proc/self/mountinfo)
  seen="$(printf '%s\n' $seen | sort | paste -sd' ')"
  [ "$seen" = "/cache /policy/deny.toml /sc /src /target /tmp" ] \
    || probe_fail "unexpected mounts: '$seen'"
  echo "probe (mounts) PASS: mounts limited to /src /sc /policy/deny.toml /cache (ro), /target /tmp (rw)"
}
