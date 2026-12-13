//! The command the user pastes on a target (ADR 0008, ADR 0011, ADR 0025, ADR 0029): a
//! POSIX `sh` text to run once as root. Every byte that comes from a manifest or from the
//! user reaches the shell only as quoted heredoc data or as a single-quoted word that a
//! check has already limited (Q16).

use super::config::Config;
use super::installs::whole_mode;
use super::model::InstallPlan;
use super::texts::quote;

/// The start of the name of a heredoc delimiter. The generator takes the first number
/// for which no line of the data equals the delimiter.
pub const DELIMITER_PREFIX: &str = "PORTULAN_DATA_";

/// What a command is made of.
pub struct CommandSpec<'a> {
    pub cfg: &'a Config,
    pub target_id: &'a str,
    pub account: &'a str,
    /// The target's public key as `<type> <base64>`.
    pub public_key: &'a str,
    pub executor_script: &'a str,
    pub policy: &'a str,
    pub revision: u64,
    /// The first command of a target: the account, the executor, the key and the host
    /// keys. Otherwise only what changed is written.
    pub full: bool,
    pub writes: &'a [InstallPlan],
    /// The files that a deactivated module owned whole.
    pub removals: &'a [String],
}

const HELPERS: &str = r#"portulan_nolink() {
  for portulan_p in "$@"; do
    if [ -L "$portulan_p" ]; then
      echo "portulan: $portulan_p is a symbolic link: nothing is written through it" >&2
      return 1
    fi
  done
}
portulan_notdir() {
  for portulan_p in "$@"; do
    if [ -d "$portulan_p" ]; then
      echo "portulan: $portulan_p is a directory: nothing is written over it" >&2
      return 1
    fi
  done
}
portulan_install_file() {
  portulan_dest=$1
  portulan_mode=$2
  portulan_owner=$3
  portulan_dir=${portulan_dest%/*}
  [ -n "$portulan_dir" ] || portulan_dir=/
  mkdir -p "$portulan_dir" || return 1
  portulan_tmp="$portulan_dest.portulan-new"
  portulan_nolink "$portulan_dir" "$portulan_dest" || return 1
  portulan_notdir "$portulan_dest" || return 1
  rm -f "$portulan_tmp" || return 1
  cat >"$portulan_tmp" || return 1
  portulan_nolink "$portulan_tmp" || return 1
  chmod "$portulan_mode" "$portulan_tmp" || return 1
  chown "$portulan_owner" "$portulan_tmp" || return 1
  mv -f "$portulan_tmp" "$portulan_dest"
}
portulan_append_lines() {
  portulan_dest=$1
  portulan_dir=${portulan_dest%/*}
  [ -n "$portulan_dir" ] || portulan_dir=/
  mkdir -p "$portulan_dir" || return 1
  portulan_nolink "$portulan_dir" "$portulan_dest" || return 1
  portulan_notdir "$portulan_dest" || return 1
  [ -e "$portulan_dest" ] || : >"$portulan_dest" || return 1
  if [ -s "$portulan_dest" ]; then
    portulan_last=$(tail -c 1 "$portulan_dest") || return 1
    if [ -n "$portulan_last" ]; then
      printf '\n' >>"$portulan_dest" || return 1
    fi
  fi
  while IFS= read -r portulan_line; do
    [ -n "$portulan_line" ] || continue
    grep -qxF -- "$portulan_line" "$portulan_dest" || printf '%s\n' "$portulan_line" >>"$portulan_dest" || return 1
  done
}
"#;

const ROOT_CHECK: &str = r#"  [ "$(id -u)" = 0 ] || { echo 'portulan: this command must be run as root' >&2; exit 1; }
"#;

const ACCOUNT: &str = r#"  if ! id -u "$portulan_account" >/dev/null 2>&1; then
    if command -v useradd >/dev/null 2>&1; then
      useradd --system --create-home --home-dir HOME --shell /bin/sh "$portulan_account" || exit 1
    elif command -v adduser >/dev/null 2>&1; then
      adduser -S -D -h HOME -s /bin/sh "$portulan_account" || exit 1
    else
      echo 'portulan: neither useradd nor adduser is available' >&2
      exit 1
    fi
  fi
  portulan_db=$R/etc/pass
  portulan_actual=$(awk -F: -v a="$portulan_account" '$1 == a { print $6; exit }' "${portulan_db}wd" 2>/dev/null)
  if [ -n "$portulan_actual" ] && [ "$portulan_actual" != HOME ]; then
    echo "portulan: the account $portulan_account exists with the home $portulan_actual, not the configured HOME: nothing is written" >&2
    exit 1
  fi
"#;

const HOST_KEYS: &str = r#"  if command -v ssh-keygen >/dev/null 2>&1; then
    for portulan_f in "$R"/etc/ssh/ssh_host_*_key.pub; do
      [ -f "$portulan_f" ] || continue
      portulan_out=$(ssh-keygen -l -E sha256 -f "$portulan_f" 2>/dev/null) || continue
      portulan_fp=${portulan_out#* }
      portulan_fp=${portulan_fp%% *}
      portulan_kt=${portulan_out##*\(}
      portulan_kt=${portulan_kt%\)*}
      portulan_kt=$(printf '%s' "$portulan_kt" | tr 'A-Z' 'a-z')
      printf 'portulan-host-key: %s %s\n' "$portulan_kt" "$portulan_fp"
    done
  elif command -v dropbearkey >/dev/null 2>&1; then
    for portulan_f in "$R"/etc/dropbear/dropbear_*_host_key; do
      [ -f "$portulan_f" ] || continue
      portulan_out=$(dropbearkey -y -f "$portulan_f" 2>/dev/null) || continue
      portulan_fp=$(printf '%s\n' "$portulan_out" | sed -n 's/^Fingerprint: *\(SHA256:[^ ]*\).*/\1/p' | head -n 1)
      portulan_kt=$(printf '%s\n' "$portulan_out" | sed -n 's/^\([a-z][a-z0-9-]*\) AAAA.*/\1/p' | head -n 1)
      portulan_kt=${portulan_kt#ssh-}
      case $portulan_kt in ecdsa-*) portulan_kt=ecdsa ;; esac
      if [ -n "$portulan_fp" ] && [ -n "$portulan_kt" ]; then
        printf 'portulan-host-key: %s %s\n' "$portulan_kt" "$portulan_fp"
      fi
    done
  else
    echo 'portulan: neither ssh-keygen nor dropbearkey is available: no host key is printed' >&2
  fi
"#;

/// Appends a command line that reads its input from a heredoc made of `text`.
fn data_block(out: &mut String, header: &str, text: &str) {
    if text.is_empty() {
        out.push_str(header);
        out.push_str(" </dev/null || exit 1\n");
        return;
    }
    let mut n = 1u32;
    let delimiter = loop {
        let candidate = format!("{DELIMITER_PREFIX}{n}");
        if !text.split('\n').any(|line| line == candidate) {
            break candidate;
        }
        n += 1;
    };
    out.push_str(header);
    out.push_str(" <<'");
    out.push_str(&delimiter);
    out.push_str("' || exit 1\n");
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&delimiter);
    out.push('\n');
}

fn lines_text(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

fn parent(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((dir, _)) => dir,
    }
}

/// A path under the root prefix, as shell words: `"$R"'<path>'`.
fn under_root(path: &str) -> String {
    format!("\"$R\"{}", quote(path))
}

/// The `authorized_keys` line of a target (Q11).
pub fn authorized_key_line(cfg: &Config, target_id: &str, public_key: &str) -> String {
    format!(
        "command=\"{} --policy {}\",no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty {public_key} portulan-{target_id}",
        cfg.executor_path, cfg.policy_path
    )
}

/// The command (scope 4).
pub fn enrolment_command(spec: &CommandSpec<'_>) -> String {
    let cfg = spec.cfg;
    let mut out = String::new();
    out.push_str("# Portulan command for target ");
    out.push_str(spec.target_id);
    out.push_str(", revision ");
    out.push_str(&spec.revision.to_string());
    out.push_str(if spec.full { ", first enrolment\n" } else { ", update\n" });
    out.push_str(HELPERS);
    out.push_str("portulan_apply() (\n");
    out.push_str("  R=");
    out.push_str(&quote(&cfg.root_prefix));
    out.push('\n');
    out.push_str("  umask 022\n");
    out.push_str(ROOT_CHECK);
    if spec.full {
        let home = cfg.account_home(spec.account);
        out.push_str("  portulan_account=");
        out.push_str(&quote(spec.account));
        out.push('\n');
        out.push_str(&ACCOUNT.replace("HOME", &quote(&home)));
        out.push_str(&format!(
            "  mkdir -p {} {} {} || exit 1\n",
            under_root(parent(&cfg.executor_path)),
            under_root(parent(&cfg.policy_path)),
            under_root(&cfg.log_dir)
        ));
        out.push_str(&format!("  portulan_nolink {} || exit 1\n", under_root(&cfg.log_dir)));
        out.push_str(&format!("  chown \"$portulan_account\" {} || exit 1\n", under_root(&cfg.log_dir)));
        data_block(
            &mut out,
            &format!("  portulan_install_file {} 0755 root:root", under_root(&cfg.executor_path)),
            spec.executor_script,
        );
    }
    data_block(
        &mut out,
        &format!("  portulan_install_file {} 0644 root:root", under_root(&cfg.policy_path)),
        spec.policy,
    );
    for plan in spec.writes {
        if plan.whole {
            data_block(
                &mut out,
                &format!("  portulan_install_file {} {} root:root", under_root(&plan.path), whole_mode(&plan.path)),
                &lines_text(&plan.lines),
            );
        } else if !plan.lines.is_empty() {
            data_block(
                &mut out,
                &format!("  portulan_append_lines {}", under_root(&plan.path)),
                &lines_text(&plan.lines),
            );
        }
    }
    for path in spec.removals {
        out.push_str(&format!("  rm -f {} || exit 1\n", under_root(path)));
    }
    if spec.full {
        let ssh_dir = format!("{}/.ssh", cfg.account_home(spec.account));
        let keys = format!("{ssh_dir}/authorized_keys");
        out.push_str(&format!("  mkdir -p {} || exit 1\n", under_root(&ssh_dir)));
        out.push_str(&format!("  portulan_nolink {} || exit 1\n", under_root(&ssh_dir)));
        out.push_str(&format!("  chmod 0700 {} || exit 1\n", under_root(&ssh_dir)));
        out.push_str(&format!("  chown \"$portulan_account\" {} || exit 1\n", under_root(&ssh_dir)));
        data_block(
            &mut out,
            &format!("  portulan_append_lines {}", under_root(&keys)),
            &format!("{}\n", authorized_key_line(cfg, spec.target_id, spec.public_key)),
        );
        out.push_str(&format!("  portulan_nolink {} || exit 1\n", under_root(&keys)));
        out.push_str(&format!("  chmod 0600 {} || exit 1\n", under_root(&keys)));
        out.push_str(&format!("  chown \"$portulan_account\" {} || exit 1\n", under_root(&keys)));
        out.push_str(HOST_KEYS);
    }
    out.push_str("  exit 0\n)\nportulan_apply\n");
    out
}
