//! The website's built-in version (used when GitHub cannot be asked for the newest release) is
//! bumped with each release, together with Cargo.toml.

#[test]
fn site_version_matches_the_crate() {
    let js = include_str!("../../../site/install.js");
    let expected = format!("let VERSION = \"v{}\";", env!("CARGO_PKG_VERSION"));
    assert!(
        js.contains(&expected),
        "site/install.js: expected `{expected}`; bump it with the release"
    );
}
