//! `@org.project.name` in the manifest and the lockfile, beside older `org/name`.

use zed_interfaces::other_registry::decode_other_registry_name;
use zed_interfaces::signing::{VersionAttestationV1, version_attestation_preimage};
use zed_interfaces::{Lockfile, Manifest, registry::PackageMetadata};

fn manifest(package: &str, dependency: &str) -> String {
    format!(
        "[package]\n{package}\nversion = \"1.0.0\"\n\n\
         [package.repository]\nvcs = \"git\"\nurl = \"https://github.com/acme/net\"\n\n\
         [dependencies]\n\"{dependency}\" = \"1.4.2\"\n"
    )
}

fn entry(levels: &str, extra: &str) -> String {
    format!(
        "[[package]]\n{levels}\nversion = \"1.4.2\"\nsha256 = \"{}\"\nsize = 10\n\
         format = \"tar.gz\"\nvcs_tag = \"v1.4.2\"\nvcs_commit = \"0123456789abcdef\"\n\
         source = \"https://registry.zpkg.net\"\n{extra}\n",
        "ab".repeat(32)
    )
}

const THREE: &str = "org = \"acme\"\nproject = \"net\"\nname = \"http_cli\"";
const TWO: &str = "org = \"acme\"\nname = \"http-cli\"";

#[test]
fn a_manifest_may_name_a_project() {
    let parsed = Manifest::parse(&manifest(THREE, "@acme.net.tls")).unwrap();
    assert_eq!(parsed.full_name(), "@acme.net.http_cli");
    assert_eq!(
        Manifest::parse(&manifest(TWO, "acme/tls"))
            .unwrap()
            .full_name(),
        "acme/http-cli"
    );
}

#[test]
fn malformed_levels_and_dependency_keys_are_refused() {
    for package in [
        THREE.replace("net", "net.x"),
        THREE.replace("net", "Net"),
        THREE.replace("net", ""),
        THREE.replace("acme", "_acme"),
        TWO.replace("http-cli", "http_cli"),
    ] {
        assert!(
            Manifest::parse(&manifest(&package, "acme/tls")).is_err(),
            "{package}"
        );
    }
    for key in [
        "@acme.tls",
        "@acme/net/tls",
        "@acme.net.tls.extra",
        "acme.net.tls",
        "@acme.'n.t'.tls",
    ] {
        assert!(Manifest::parse(&manifest(THREE, key)).is_err(), "{key}");
    }
}

#[test]
fn a_lockfile_keeps_both_kinds_apart() {
    let text = format!(
        "version = 1\n\n{}\n{}",
        entry(THREE, "unverified = true"),
        entry("org = \"acme\"\nname = \"http\"", "")
    );
    let lock = Lockfile::parse(&text).unwrap();
    let three = lock.find_by_name("@acme.net.http_cli").unwrap();
    assert!(three.unverified);
    assert!(!lock.find_by_name("acme/http").unwrap().unverified);
    assert!(
        lock.find("acme", "http_cli").is_none(),
        "a two-level lookup never finds three levels"
    );

    // A mirror must not serve one for the other.
    assert_eq!(three.mirror_coordinate().name, "net.http_cli");
    assert_eq!(
        lock.find_by_name("acme/http")
            .unwrap()
            .mirror_coordinate()
            .name,
        "http"
    );

    let written = lock.to_toml_string().unwrap();
    let mut again = Lockfile::parse(&written).unwrap();
    assert_eq!(again.to_toml_string().unwrap(), written);
    assert_eq!(again.packages.len(), 2);

    let mut newer = three.clone();
    newer.version = "1.4.3".into();
    again.upsert(newer);
    assert_eq!(again.packages.len(), 2);
    assert_eq!(
        again.find_by_name("@acme.net.http_cli").unwrap().version,
        "1.4.3"
    );
    assert_eq!(written.matches("unverified").count(), 1);

    let twice = format!("version = 1\n\n{}\n{}", entry(THREE, ""), entry(THREE, ""));
    assert!(Lockfile::parse(&twice).is_err());
}

#[test]
fn a_signature_for_one_kind_does_not_cover_the_other() {
    let text = |levels: &str| {
        format!(
            r#"{{{levels},"version":"1.4.2","sha256":"{}","size":10,"format":"tar.gz","vcs_tag":"v1.4.2","vcs_commit":"0123456789abcdef","published_at":"2026-12-29T00:00:00Z"}}"#,
            "ab".repeat(32)
        )
    };
    let two = text(r#""org":"acme","name":"http""#);
    let three = text(r#""org":"acme","project":"net","name":"http""#);
    for signed in [&two, &three] {
        // Signatures made before the project level existed stay valid.
        let attestation: VersionAttestationV1 = serde_json::from_str(signed).unwrap();
        let bytes = version_attestation_preimage(&attestation).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(), *signed);
    }
}

#[test]
fn registry_answers_name_all_levels() {
    let answer = |levels: &str| -> String {
        let json = format!(
            r#"{{{levels},"vcs":"git","repo_url":"https://github.com/acme/net","versions":[]}}"#
        );
        serde_json::from_str::<PackageMetadata>(&json)
            .unwrap()
            .full_name()
    };
    assert_eq!(answer(r#""org":"acme","name":"http""#), "acme/http");
    assert_eq!(
        answer(r#""org":"acme","project":"net","name":"http_cli""#),
        "@acme.net.http_cli"
    );
}

const ENCODED: [(&str, &str, &str); 6] = [
    ("npm", "@types/node", "z1_QHR5cGVzL25vZGU"),
    (
        "terraform",
        "terraform-aws-modules/vpc/aws",
        "z1_dGVycmFmb3JtLWF3cy1tb2R1bGVzL3ZwYy9hd3M",
    ),
    (
        "maven",
        "org.apache.commons:commons-lang3",
        "z1_b3JnLmFwYWNoZS5jb21tb25zOmNvbW1vbnMtbGFuZzM",
    ),
    ("crates-io", "serde_json", "z1_c2VyZGVfanNvbg"),
    ("cran", "data.table", "z1_ZGF0YS50YWJsZQ"),
    (
        "go-proxy",
        "github.com/BurntSushi/toml",
        "z1_Z2l0aHViLmNvbS9CdXJudFN1c2hpL3RvbWw",
    ),
];

#[test]
fn a_package_of_another_registry_keeps_its_exact_name() {
    for (registry, name, wire) in ENCODED {
        let key = format!("{registry}/{name}");
        assert!(
            Manifest::parse(&manifest(THREE, &key)).is_ok(),
            "{key} in a manifest"
        );
        let lock = entry(&format!("org = \"{registry}\"\nname = \"{name}\""), "");
        let locked = Lockfile::parse(&format!("version = 1\n\n{lock}"))
            .unwrap()
            .packages
            .remove(0);
        assert_eq!(locked.full_name(), key);
        assert_eq!(locked.mirror_coordinate().name, wire);
        assert_eq!(decode_other_registry_name(wire).as_deref(), Some(name));
    }
}

#[test]
fn a_name_that_no_registry_could_hold_is_refused() {
    for key in [
        "acme/@types/node",
        "cargo/serde_json",
        "npm/",
        "npm/@/node",
        "npm/../node",
        "npm/a/../b",
        "npm/./a",
        "npm//a",
        "npm/a/",
        "npm/-x/y",
        "npm/a b",
        "npm/a\\\\b",
        "npm/a%2fb",
        "npm/é",
        "npm/z1_YWJj",
        "maven/org.x:",
    ] {
        assert!(Manifest::parse(&manifest(THREE, key)).is_err(), "{key}");
    }
    let long = format!("npm/A{}", "a".repeat(256));
    assert!(Manifest::parse(&manifest(THREE, &long)).is_err());
    for wire in [
        "z1_",
        "z1_YWJj",
        "z1_QHR5cGVzL25vZGU=",
        "z1_QHR5cGVzL25vZGV",
        "z1_Li4vYQ",
        "z1_w6k",
        "QHR5cGVzL25vZGU",
    ] {
        assert_eq!(decode_other_registry_name(wire), None, "{wire}");
    }
}
