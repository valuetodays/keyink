//! Exercise the public crate as a downstream Rust caller on both native hosts.

#[test]
fn public_version_matches_package_metadata() {
    assert_eq!(keyink_core::VERSION, env!("CARGO_PKG_VERSION"));
}
