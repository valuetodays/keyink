//! Portable KeyInk core. The engineering baseline has no platform dependencies.

pub mod composition;
pub mod dictionary;
pub mod rime;
pub mod routing;
pub mod session;

/// Workspace package version embedded by Cargo, independent of dictionary versions.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_has_three_numeric_components() {
        let release = VERSION.split('-').next().unwrap();
        let components: Vec<_> = release.split('.').collect();
        assert_eq!(components.len(), 3);
        assert!(components.iter().all(|part| part.parse::<u64>().is_ok()));
    }
}
