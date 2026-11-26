#![cfg(feature = "proc")]

#[test]
fn unsupported_forward_layout_changes_fail_before_execution() {
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = crate_dir.join("../target/forward-proof-fixture");
    std::fs::create_dir_all(fixture.join("src")).unwrap();
    std::fs::write(fixture.join("Cargo.toml"), format!(
        "[package]\nname='forward-proof-fixture'\nversion='0.0.0'\nedition='2024'\n[workspace]\n[dependencies]\nalkahest={{path='{}',features=['proc']}}\n", crate_dir.display()
    )).unwrap();
    for (definition, expected) in [
        (
            "struct F { first:u8, #[alkahest(added in 1)] text:alkahest::Indirect<alkahest::Str> }",
            "same root encoding mode",
        ),
        (
            "struct F { value:Option<u8>, #[alkahest(added in 1)] text:alkahest::Indirect<alkahest::Str> }",
            "exact stack size for the previous last field",
        ),
        (
            "struct F { #[alkahest(added in 1)] inserted:u8, old:u8 }",
            "cannot preserve the declared field layout",
        ),
        (
            "#[derive(alkahest::Formula)] #[alkahest(version=1)] struct Child(u8);\n#[derive(alkahest::Formula)] #[alkahest(version=1,forward_compatible(0..=1))] struct F { #[alkahest(0 in 0,1 in 1)] nested:Child }",
            "cannot preserve the declared field layout",
        ),
    ] {
        let header = if definition.starts_with("#[derive") {
            ""
        } else {
            "#[derive(alkahest::Formula)] #[alkahest(version=1,forward_compatible(0..=1))]"
        };
        std::fs::write(fixture.join("src/main.rs"), format!(
            "{header}\n{definition}\nfn main() {{ let _ = <F as alkahest::VersionedFormula<1>>::compatible_version(0); }}"
        )).unwrap();
        let output = std::process::Command::new(env!("CARGO"))
            .arg("build")
            .arg("--offline")
            .arg("--quiet")
            .arg("--manifest-path")
            .arg(fixture.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(fixture.join("build"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success(),
            "invalid definition compiled: {definition}"
        );
        assert!(
            stderr.contains(expected),
            "missing diagnostic {expected:?}: {stderr}"
        );
    }
}
