//! What a module installs on a target (SPEC-policy-generation-and-enrolment scope 7, Q15,
//! Q16, Q17): the checks of the paths, the sudo rules (ADR 0026, ADR 0027) and the
//! expansion of the placeholders of an install's content.

use super::config::Config;
use super::error::{ApiError, Code, R};
use super::model::InstallPlan;
use crate::module::manifest::{Manifest, Request, is_module_name};
use std::collections::{BTreeMap, BTreeSet};

/// The placeholders that are filled from the target, not from the user.
pub const RESERVED: [&str; 4] = ["account", "account_home", "executor_path", "policy_path"];

/// The directory of the sudo rules.
const SUDOERS_DIR: &str = "/etc/sudoers.d/";

/// The characters a sudoers command line cannot carry as plain data, and the characters
/// a shell would treat in a special way. `&` and `>` are plain data for sudoers: a module
/// asks for `--log >&1` as one argument of its own `sudo -n` request.
const SPECIAL: &str = "*?[]!\\,:=()#\"'`$;|<~^%";

/// A parameter name that is one of the reserved placeholders is refused.
pub fn check_reserved_parameters(manifest: &Manifest) -> R<()> {
    let reserved = manifest
        .collections
        .iter()
        .flat_map(|c| c.parameters.iter())
        .any(|p| RESERVED.contains(&p.name.as_str()));
    if reserved {
        return Err(ApiError::new(
            Code::InstallNotAllowed,
            format!("module `{}` declares a parameter named like a reserved placeholder", manifest.name),
        ));
    }
    Ok(())
}

fn invalid(manifest: &Manifest, why: &str) -> ApiError {
    ApiError::new(Code::InstallInvalid, format!("module `{}`: {why}", manifest.name))
}

/// The rules of Q16 for the path of an install.
fn check_path(cfg: &Config, account: &str, manifest: &Manifest, path: &str) -> R<()> {
    if !path.starts_with('/') || path.len() > 4096 {
        return Err(invalid(manifest, "an install path is absolute and short"));
    }
    if !path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-')) {
        return Err(invalid(manifest, "an install path has a character outside A-Z a-z 0-9 . _ / -"));
    }
    if path.ends_with('/') || path[1..].split('/').any(|s| s.is_empty() || s == "." || s == "..") {
        return Err(invalid(manifest, "an install path is normalised"));
    }
    let ssh_dir = format!("{}/.ssh", cfg.account_home(account));
    if path == cfg.executor_path || path == cfg.policy_path {
        return Err(invalid(manifest, "an install cannot write the executor or the policy"));
    }
    if path == ssh_dir || path.starts_with(&format!("{ssh_dir}/")) {
        return Err(invalid(manifest, "an install cannot write the account's .ssh directory"));
    }
    Ok(())
}

/// The lines of a content: it is cut at each LF, and a final LF ends the last line.
pub fn content_lines(content: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = content.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

fn not_exact(manifest: &Manifest, why: &str) -> ApiError {
    ApiError::new(Code::SudoRuleNotExact, format!("module `{}`: {why}", manifest.name))
}

/// The argument lists that follow `sudo -n` in the `run` requests of a manifest, written
/// as a sudoers command line. A word with a space cannot be written exactly.
fn sudo_commands(manifest: &Manifest) -> BTreeSet<String> {
    manifest
        .collections
        .iter()
        .filter_map(|c| match &c.request {
            Request::Run(argv) if argv.len() >= 3 && argv[0] == "sudo" && argv[1] == "-n" => {
                let words = &argv[2..];
                let plain = words.iter().all(|w| !w.is_empty() && !w.chars().any(|c| c.is_whitespace() || c.is_control()));
                plain.then(|| words.join(" "))
            }
            _ => None,
        })
        .collect()
}

/// A sudo rule reads `{account} ALL=(root) NOPASSWD: <command and arguments>`, and the
/// command and arguments equal those after `sudo -n` in a request of the same manifest
/// (ADR 0026, ADR 0027). The check is lexical: no `sudo` or `visudo` is available.
fn check_sudo_rules(manifest: &Manifest, content: &str) -> R<()> {
    let allowed = sudo_commands(manifest);
    for line in content_lines(content) {
        let Some(rest) = line.strip_prefix("{account} ALL=(root) NOPASSWD: ") else {
            return Err(not_exact(manifest, "a sudo rule reads `{account} ALL=(root) NOPASSWD: <command>`"));
        };
        if !rest.starts_with('/') || rest.chars().any(|c| SPECIAL.contains(c)) {
            return Err(not_exact(manifest, "a sudo command is an absolute path with plain arguments"));
        }
        // Sudoers reads a command with no argument as "any arguments", and a path that
        // ends with `/` as "every command of the directory": neither is exact.
        let Some((command, _)) = rest.split_once(' ') else {
            return Err(not_exact(manifest, "a sudo command has the arguments of its request"));
        };
        if command.ends_with('/') {
            return Err(not_exact(manifest, "a sudo command is a file, not a directory"));
        }
        if !allowed.contains(rest) {
            return Err(not_exact(manifest, "a sudo command matches no `sudo -n` request of the module"));
        }
    }
    Ok(())
}

/// A value that goes into a sudo rule carries no space and no special character.
fn sudo_safe_value(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-' | b'@' | b'+'))
}

/// A piece of a line: literal text, or a `{name}`.
enum Piece<'a> {
    Text(&'a str),
    Slot(&'a str),
}

fn pieces(line: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open + 1..].find('}') else { break };
        if open > 0 {
            out.push(Piece::Text(&rest[..open]));
        }
        out.push(Piece::Slot(&rest[open + 1..open + 1 + len]));
        rest = &rest[open + 2 + len..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest));
    }
    out
}

/// The result of expanding the installs of one module for one target.
pub struct Expanded {
    pub plans: Vec<InstallPlan>,
    /// The parameters that an install line needs and that have no grant value.
    pub missing: BTreeSet<String>,
}

/// Expands the installs of a module for a target (scope 7).
pub fn expand(
    cfg: &Config,
    account: &str,
    manifest: &Manifest,
    grants: &BTreeMap<String, Vec<String>>,
) -> R<Expanded> {
    let parameters: BTreeSet<&str> =
        manifest.collections.iter().flat_map(|c| c.parameters.iter()).map(|p| p.name.as_str()).collect();
    let mut plans = Vec::new();
    let mut missing = BTreeSet::new();
    for install in &manifest.touches.installs {
        check_path(cfg, account, manifest, &install.path)?;
        if install.content.contains('\0') {
            return Err(invalid(manifest, "an install content has a NUL character"));
        }
        let sudoers = install.path.starts_with(SUDOERS_DIR);
        if sudoers {
            check_sudo_rules(manifest, &install.content)?;
        }
        let mut lines = Vec::new();
        for line in content_lines(&install.content) {
            let parts = pieces(line);
            let mut slot_parameter: Option<&str> = None;
            for part in &parts {
                let Piece::Slot(name) = part else { continue };
                if RESERVED.contains(name) {
                    continue;
                }
                if !is_module_name(name) || !parameters.contains(name) {
                    return Err(ApiError::new(
                        Code::InstallNotAllowed,
                        format!("module `{}`: an install line has a placeholder that is neither reserved nor a parameter", manifest.name),
                    ));
                }
                match slot_parameter {
                    Some(other) if other != *name => {
                        return Err(ApiError::new(
                            Code::InstallNotAllowed,
                            format!("module `{}`: an install line has two different parameter placeholders", manifest.name),
                        ));
                    }
                    _ => slot_parameter = Some(*name),
                }
            }
            let render = |value: Option<&str>| -> String {
                let mut text = String::new();
                for part in &parts {
                    match part {
                        Piece::Text(t) => text.push_str(t),
                        Piece::Slot("account") => text.push_str(account),
                        Piece::Slot("account_home") => text.push_str(&cfg.account_home(account)),
                        Piece::Slot("executor_path") => text.push_str(&cfg.executor_path),
                        Piece::Slot("policy_path") => text.push_str(&cfg.policy_path),
                        Piece::Slot(_) => text.push_str(value.unwrap_or_default()),
                    }
                }
                text
            };
            match slot_parameter {
                None => lines.push(render(None)),
                Some(name) => {
                    let values = grants.get(name).map(Vec::as_slice).unwrap_or_default();
                    if values.is_empty() {
                        missing.insert(name.to_owned());
                    }
                    for value in values {
                        if sudoers && !sudo_safe_value(value) {
                            return Err(not_exact(manifest, "a grant value is not plain data for a sudo rule"));
                        }
                        lines.push(render(Some(value.as_str())));
                    }
                }
            }
        }
        let base = install.path.rsplit('/').next().unwrap_or_default();
        plans.push(InstallPlan {
            path: install.path.clone(),
            whole: base.starts_with("portulan"),
            lines,
            module: manifest.name.clone(),
        });
    }
    Ok(Expanded { plans, missing })
}

/// The mode of a file written whole (Q15).
pub fn whole_mode(path: &str) -> &'static str {
    if path.starts_with(SUDOERS_DIR) { "0440" } else { "0644" }
}

/// Merges the plans of several modules by path. Two modules may add lines to the same
/// file; a file written whole has one owner.
pub fn merge(plans: Vec<InstallPlan>) -> R<BTreeMap<String, InstallPlan>> {
    let mut merged: BTreeMap<String, InstallPlan> = BTreeMap::new();
    for plan in plans {
        match merged.get_mut(&plan.path) {
            None => {
                merged.insert(plan.path.clone(), plan);
            }
            Some(held) if !held.whole && !plan.whole => {
                for line in plan.lines {
                    if !held.lines.contains(&line) {
                        held.lines.push(line);
                    }
                }
            }
            Some(_) => {
                return Err(ApiError::new(
                    Code::InstallInvalid,
                    format!("module `{}`: another module already installs the same file", plan.module),
                ));
            }
        }
    }
    Ok(merged)
}
