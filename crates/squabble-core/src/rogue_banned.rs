// SPDX-License-Identifier: MPL-2.0
//! Rogue banned-language single-file rule (18/12/2026).
//! One rogue banned file can redden multiple governance checks;
//! port/delete it, never exempt it. Host-required single files
//! (Sublime/Nautilus/Ansible plugins) must not be deleted: a named
//! exemption is the owner's decision only. >1 is a population.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RogueClass { None, RogueSingle(String), HostRequired(String), Population(Vec<String>) }
const BANNED_EXTS: [&str; 5] = [".py", ".go", ".ts", ".tsx", ".res"];
pub fn is_banned(path: &str) -> bool {
    BANNED_EXTS.iter().any(|e| path.ends_with(e))
        || path.rsplit('/').next().map_or(false, |n| n == "Makefile" || n == "package-lock.json")
}
pub fn classify(paths: &[&str], host_required: &[&str]) -> RogueClass {
    let banned: Vec<String> = paths.iter().filter(|p| is_banned(p)).map(|p| p.to_string()).collect();
    match banned.len() {
        0 => RogueClass::None,
        1 if host_required.contains(&banned[0].as_str()) => RogueClass::HostRequired(banned[0].clone()),
        1 => RogueClass::RogueSingle(banned[0].clone()),
        _ => RogueClass::Population(banned),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rogue_single() { assert_eq!(classify(&["a.rs","tools/check.py"], &[]), RogueClass::RogueSingle("tools/check.py".into())); }
    #[test] fn host_required_not_deleted() { assert_eq!(classify(&["plugin.py"], &["plugin.py"]), RogueClass::HostRequired("plugin.py".into())); }
    #[test] fn population_and_none() { assert!(matches!(classify(&["a.py","b.py"], &[]), RogueClass::Population(_))); assert_eq!(classify(&["a.rs"], &[]), RogueClass::None); }
}
