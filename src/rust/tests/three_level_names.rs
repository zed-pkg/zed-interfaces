//! `@org.project.name` in the manifest and the lockfile, beside older `org/name`.

use zed_interfaces::{Lockfile, Manifest};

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
