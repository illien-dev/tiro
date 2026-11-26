use tiro_engine::glossary::build;
use std::process::Command;

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn build_reads_git_and_manifests() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    std::fs::write(root.join("settings.json"), "{}").unwrap();
    std::fs::create_dir_all(root.join("crates/x")).unwrap();
    std::fs::write(
        root.join("crates/x/Cargo.toml"),
        "[package]\nname = \"argoz-x\"\nversion = \"1\"\n",
    )
    .unwrap();
    std::fs::write(root.join("pubspec.yaml"), "name: argoz_app\n").unwrap();
    std::fs::write(root.join("package.json"), "{\"name\": \"web-bits\"}").unwrap();
    git(root, &["add", "."]);

    let g = build(root, &["Parakeet".to_string(), "CARGO.TOML".to_string()]);
    for want in [
        "settings.json",
        "argoz-x",
        "CARGO.TOML",
        "argoz_app",
        "web-bits",
        "Parakeet",
    ] {
        assert!(g.terms.iter().any(|t| t == want), "{want} in {:?}", g.terms);
    }
    let cargo = g
        .terms
        .iter()
        .filter(|t| t.eq_ignore_ascii_case("cargo.toml"))
        .count();
    assert_eq!(cargo, 1, "case-insensitive de-duplication");
}

#[test]
fn build_outside_git_keeps_owner_terms() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "x").unwrap();
    let g = build(dir.path(), &["Owner".to_string()]);
    assert_eq!(g.terms, vec!["Owner".to_string()]);
}
