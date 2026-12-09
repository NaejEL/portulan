//! Fixture: uses `cfg-if` so that the dependency is really compiled.

cfg_if::cfg_if! {
    if #[cfg(unix)] {
        /// The platform family, chosen at compile time.
        pub fn family() -> &'static str { "unix" }
    } else {
        /// The platform family, chosen at compile time.
        pub fn family() -> &'static str { "other" }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn family_is_not_empty() {
        assert!(!super::family().is_empty());
    }
}
