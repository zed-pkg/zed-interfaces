//! Exact names of packages in other registries, such as `npm/@types/node` and
//! `terraform/terraform-aws-modules/vpc/aws`.
//!
//! Zed does not rename such a package. In a dependency key and in the lockfile
//! the registry stands in place of the org, and the name after the first slash
//! is the one that registry uses. A name that is also a plain slug, such as
//! `npm/left-pad`, has always been written this way.
//!
//! Web addresses and folders have room for one part after the org, so there
//! every other name is encoded, as `z1_` and base64url.

use crate::manifest::is_slug;

/// Registries whose packages may be named, by their one accepted spelling.
pub const OTHER_REGISTRIES: [&str; 14] = [
    "clojars",
    "cpan",
    "cran",
    "crates-io",
    "go-proxy",
    "hackage",
    "jsr",
    "maven",
    "npm",
    "nuget",
    "packagist",
    "pypi",
    "rubygems",
    "terraform",
];

/// Longest name, in bytes.
pub const OTHER_REGISTRY_NAME_MAX: usize = 256;

const WIRE_PREFIX: &str = "z1_";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// True for a name in a registry other than Zed that is not a plain slug. Each
/// registry has narrower rules of its own, which it applies when asked.
pub fn is_other_registry_name(registry: &str, name: &str) -> bool {
    OTHER_REGISTRIES.contains(&registry) && has_shape(name)
}

/// The shape alone, for a name whose registry is not at hand.
fn has_shape(name: &str) -> bool {
    !is_slug(name)
        && name.len() <= OTHER_REGISTRY_NAME_MAX
        && !name.starts_with(WIRE_PREFIX)
        && !name.contains("..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"@._+~:/-".contains(&byte))
        && name
            .split(['/', ':'])
            .all(|part| !matches!(part, "" | "." | "@") && !part.starts_with('-'))
}

/// Encode a name that is not a plain slug. `None` when it cannot be the name of
/// a package in another registry.
pub fn encode_other_registry_name(name: &str) -> Option<String> {
    if !has_shape(name) {
        return None;
    }
    let mut wire = String::from(WIRE_PREFIX);
    for chunk in name.as_bytes().chunks(3) {
        let bits = chunk
            .iter()
            .fold(0u32, |bits, byte| bits << 8 | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            wire.push(ALPHABET[(bits >> (18 - 6 * at) & 63) as usize] as char);
        }
    }
    Some(wire)
}

/// The inverse of [`encode_other_registry_name`]. `None` for any other text,
/// also for a second spelling of an encoded name.
pub fn decode_other_registry_name(wire: &str) -> Option<String> {
    let encoded = wire.strip_prefix(WIRE_PREFIX)?;
    if encoded.len() > OTHER_REGISTRY_NAME_MAX * 4 / 3 + 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(encoded.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for letter in encoded.bytes() {
        let value = ALPHABET.iter().position(|item| *item == letter)?;
        bits = bits << 6 | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    let name = String::from_utf8(bytes).ok()?;
    (encode_other_registry_name(&name).as_deref() == Some(wire)).then_some(name)
}
