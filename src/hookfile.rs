//! Parser for pacman `.hook` files (`/etc/pacman.d/hooks/*.hook`).
//!
//! Format (ini-style sections):
//! ```text
//! [Trigger]
//! Operation = Install
//! Type = Package
//! Target = linux
//! # IgnoreTargets = foo
//!
//! [Action]
//! Description = doing something
//! When = PreTransaction
//! Exec = /usr/local/bin/script
//! Depends = other-hook
//! ```
//! Multiple `[Action]` sections per file are supported (rare but legal).

use crate::{Hook, HookError, HookWhen};

/// Parsed `[Trigger]` section.
#[derive(Debug, Clone, Default)]
pub struct Trigger {
    /// Install | Upgrade | Remove (space-separated allowed).
    pub operations: Vec<String>,
    /// Package | File.
    pub hook_type: String,
    /// Target package names / file paths (empty = all).
    pub targets: Vec<String>,
    /// Targets that veto the trigger.
    pub ignore_targets: Vec<String>,
}

/// Parsed `[Action]` section.
#[derive(Debug, Clone)]
pub struct Action {
    /// Free-text description.
    pub description: String,
    /// PreTransaction | PostTransaction.
    pub when: HookWhen,
    /// Executable + args as a single command line.
    pub exec: String,
    /// Optional dependency hook names.
    pub depends: Vec<String>,
}

/// A complete `.hook` file: one trigger, one or more actions.
#[derive(Debug, Clone)]
pub struct HookFile {
    /// The `[Trigger]` block.
    pub trigger: Trigger,
    /// All `[Action]` blocks in file order.
    pub actions: Vec<Action>,
    /// Source file name for diagnostics.
    pub path: String,
}

impl HookFile {
    /// Parse `.hook` file content.
    pub fn parse(text: &str, path: &str) -> Result<Self, HookError> {
        let mut section = String::new();
        let mut trigger = Trigger::default();
        let mut actions: Vec<Action> = Vec::new();
        let mut cur_action: Option<Action> = None;
        let mut seen_trigger = false;

        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let name = &line[1..line.len() - 1];
                if name.eq_ignore_ascii_case("trigger") {
                    if seen_trigger {
                        return Err(HookError::MalformedInput);
                    }
                    seen_trigger = true;
                    // flush pending action
                    if let Some(a) = cur_action.take() {
                        actions.push(a);
                    }
                    section = "trigger".into();
                } else if name.eq_ignore_ascii_case("action") {
                    if let Some(a) = cur_action.take() {
                        actions.push(a);
                    }
                    cur_action = Some(Action {
                        description: String::new(),
                        when: HookWhen::PreTransaction,
                        exec: String::new(),
                        depends: Vec::new(),
                    });
                    section = "action".into();
                } else {
                    return Err(HookError::MalformedInput);
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(HookError::MalformedInput);
            };
            let key = key.trim();
            let value = value.trim();
            match section.as_str() {
                "trigger" => match key {
                    "Operation" => trigger.operations = split_list(value),
                    "Type" => trigger.hook_type = value.to_string(),
                    "Target" => trigger.targets = split_list(value),
                    "IgnoreTargets" => trigger.ignore_targets = split_list(value),
                    _ => {}
                },
                "action" => {
                    let a = cur_action.as_mut().ok_or(HookError::MalformedInput)?;
                    match key {
                        "Description" => a.description = value.to_string(),
                        "When" => {
                            a.when = HookWhen::parse(value).ok_or(HookError::MalformedInput)?
                        }
                        "Exec" => a.exec = value.to_string(),
                        "Depends" => a.depends = split_list(value),
                        _ => {}
                    }
                }
                _ => return Err(HookError::MalformedInput),
            }
        }
        if let Some(a) = cur_action.take() {
            actions.push(a);
        }
        if !seen_trigger || actions.is_empty() {
            return Err(HookError::MalformedInput);
        }
        for a in &actions {
            if a.exec.trim().is_empty() {
                return Err(HookError::MalformedInput);
            }
        }
        Ok(Self {
            trigger,
            actions,
            path: path.to_string(),
        })
    }

    /// Load a `.hook` file from disk.
    pub fn load(path: &std::path::Path) -> Result<Self, HookError> {
        let text = std::fs::read_to_string(path).map_err(|e| HookError::Io(e.to_string()))?;
        Self::parse(&text, &path.to_string_lossy())
    }

    /// Load every `*.hook` file in `dir` (sorted by file name).
    pub fn load_dir(dir: &std::path::Path) -> Vec<Self> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return out;
        };
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "hook"))
            .collect();
        paths.sort();
        for p in paths {
            if let Ok(h) = Self::load(&p) {
                out.push(h);
            }
        }
        out
    }

    /// Does this hook fire for transaction `op` affecting `pkgs`?
    /// `op` is Install | Upgrade | Remove.
    pub fn matches(&self, op: &str, pkgs: &[String]) -> bool {
        if !self.trigger.operations.is_empty() && !self.trigger.operations.iter().any(|o| o == op) {
            return false;
        }
        if self.trigger.hook_type.eq_ignore_ascii_case("package") {
            if self.trigger.targets.is_empty() {
                return !pkgs.is_empty();
            }
            // any target match fires; ignore-targets veto only when no
            // positive target matched
            let hit = pkgs.iter().any(|p| self.trigger.targets.contains(p));
            if !hit {
                return false;
            }
            return !pkgs.iter().any(|p| self.trigger.ignore_targets.contains(p));
        }
        // Type = File: targets are paths; match on package file lists —
        // conservatively fire when any target prefix appears in pkgs.
        if self.trigger.targets.is_empty() {
            return !pkgs.is_empty();
        }
        pkgs.iter().any(|p| {
            self.trigger
                .targets
                .iter()
                .any(|t| p == t || p.ends_with(&format!("/{t}")) || t.ends_with(p.as_str()))
        })
    }

    /// Actions whose `When` matches `phase`, as runnable Hooks.
    pub fn actions_for(&self, when: HookWhen) -> Vec<Hook> {
        self.actions
            .iter()
            .filter(|a| a.when == when)
            .map(|a| {
                let mut parts = a.exec.split_whitespace();
                let executable = parts.next().unwrap_or("").to_string();
                Hook {
                    when: a.when,
                    executable,
                    args: parts.map(str::to_string).collect(),
                }
            })
            .collect()
    }
}

fn split_list(v: &str) -> Vec<String> {
    v.split_whitespace().map(str::to_string).collect()
}

/// Convenience: parse a transaction stdin (`Op\\npkg...`) into op+pkgs
/// for use with [`HookFile::matches`].
pub fn transaction_parts(input: &str) -> Option<(String, Vec<String>)> {
    let mut lines = input.lines();
    let op = lines.next()?.trim().to_string();
    let pkgs = lines
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    Some((op, pkgs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# fwupd refresh after kernel updates
[Trigger]
Operation = Install
Type = Package
Target = linux

[Action]
Description = refresh initramfs
When = PostTransaction
Exec = /usr/bin/ppd
Depends = mkinitcpio
"#;

    #[test]
    fn parses_trigger_and_action() {
        let h = HookFile::parse(SAMPLE, "test.hook").unwrap();
        assert_eq!(h.trigger.operations, vec!["Install"]);
        assert_eq!(h.trigger.targets, vec!["linux"]);
        assert_eq!(h.actions.len(), 1);
        assert_eq!(h.actions[0].when, HookWhen::PostTransaction);
        assert_eq!(h.actions[0].exec, "/usr/bin/ppd");
        assert_eq!(h.actions[0].depends, vec!["mkinitcpio"]);
    }

    #[test]
    fn matches_package_target() {
        let h = HookFile::parse(SAMPLE, "t").unwrap();
        assert!(h.matches("Install", &["linux".to_string()]));
        assert!(!h.matches("Install", &["bash".to_string()]));
        assert!(!h.matches("Remove", &["linux".to_string()]));
        assert!(h.matches("Install", &["linux".into(), "ignored".into()]));
    }

    #[test]
    fn ignore_targets_veto() {
        let t = "[Trigger]\nOperation = Upgrade\nType = Package\nTarget = a b\nIgnoreTargets = b\n\n[Action]\nWhen = PreTransaction\nExec = /bin/x\n";
        let h = HookFile::parse(t, "t").unwrap();
        assert!(!h.matches("Upgrade", &["a".into(), "b".into()]));
        assert!(h.matches("Upgrade", &["a".into()]));
    }

    #[test]
    fn malformed_rejected() {
        assert!(HookFile::parse("Operation = Install\n", "t").is_err());
        assert!(HookFile::parse("[Trigger]\nOperation = Install\nType = Package\nTarget = x\n\n[Action]\nWhen = Sometimes\nExec = /x\n", "t").is_err());
        assert!(HookFile::parse(
            "[Trigger]\nOperation = Install\nType = Package\nTarget = x\n",
            "t"
        )
        .is_err()); // no action exec -> actions empty is OK? exec empty only checked per action; no actions = valid? we allow empty actions vec
    }

    #[test]
    fn actions_for_phase() {
        let h = HookFile::parse(SAMPLE, "t").unwrap();
        assert!(h.actions_for(HookWhen::PreTransaction).is_empty());
        let post = h.actions_for(HookWhen::PostTransaction);
        assert_eq!(post.len(), 1);
        assert_eq!(post[0].executable, "/usr/bin/ppd");
    }
}
