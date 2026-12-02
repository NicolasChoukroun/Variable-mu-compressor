//! **The licence**: what makes a copy registered.
//!
//! A licence key is an Ed25519 signature, made with Nikkoid's private key in the
//! licence manager (`license_manager/`, run locally by Nikkoid), over the customer's
//! name, e-mail address, licence type and number of seats. This application only
//! contains the PUBLIC key: it can check a key but never create one, so a key
//! generator cannot be written without the private key, which never leaves Nikkoid's
//! computer.
//!
//! **What a licence changes here:** the reminder stops appearing and the output is
//! never muted by it. Everything else — every control, every valve, every session —
//! is the same in a registered copy.
//!
//! Key format: `VMU1-` followed by 112 Crockford base32 characters (in groups of
//! five) encoding `type:u8  seats:u16 (big endian)  signature[64]`.
//!
//! Signed message:
//!   `"VARIABLEMU-LICENSE-1\n"  type:u8 seats:u16be normalize(name) "\n" normalize(email)`
//! `normalize()`: ASCII whitespace runs become one space, trimmed, ASCII letters
//! lower-cased.
//!
//! A licence is found, in this order, in `variablemu.key` next to the executable
//! (for companies deploying to many machines) and in the per-user settings folder
//! (written by the registration box).
//!
//! This file is also compiled into the licence manager, so it must not use other
//! modules of the crate.

use std::path::PathBuf;

include!("license_pubkey.rs");
// keys blocked in the licence manager (refunds, keys published on the Internet)
include!("license_revoked.rs");

/// Where the Buy button and the reminder send a customer.
pub const BUY_URL: &str = "https://variablemu.nikkoid.com/buy.html";

/// The id the licence server knows this product by (license_manager/src/apps.rs).
pub const APP: &str = "variablemu";

/// The hosts the panel may ask a shell to open. **https only, exact host.**
///
/// A URL from the page is data, and handing any string to the system opener is how a
/// page opens a file path or a shell payload. The download block, the changelog, the
/// buy page and the legal pages are all on the product's own site, so one host is
/// enough.
pub fn open_url_allowed(url: &str) -> bool {
    const HOSTS: [&str; 1] = ["variablemu.nikkoid.com"];
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    // Only URL characters, and none a shell gives a meaning to.
    if !rest
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._~:/?#@!$'()*+,;=%".contains(c))
    {
        return false;
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        // `user@host` and a port would both let a lookalike through.
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    HOSTS.iter().any(|h| host.eq_ignore_ascii_case(h))
}
/// The price the panel and the reminder quote. One price, one person.
pub const PRICE_PERSONAL: &str = "$49";

const CONTEXT: &[u8] = b"VARIABLEMU-LICENSE-1\n";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// VMU1 = Variable MU Key. Not NVK1 (NikVerb), nor MGC1/MGA1: the licence manager
/// refuses two products with one prefix, and one product's key must never unlock
/// another.
pub const PREFIX: &str = "VMU1";

const PAYLOAD: usize = 3 + 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Personal = 1,
    Company = 2,
}

impl Kind {
    pub fn from_u8(b: u8) -> Option<Kind> {
        match b {
            1 => Some(Kind::Personal),
            2 => Some(Kind::Company),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct License {
    pub name: String,
    pub email: String,
    pub kind: Kind,
    pub seats: u16,
}

impl License {
    pub fn describe(&self) -> String {
        match self.kind {
            Kind::Personal => format!("{} (personal licence)", self.name),
            Kind::Company if self.seats == 1 => format!("{} (company licence, 1 seat)", self.name),
            Kind::Company => format!("{} (company licence, {} seats)", self.name, self.seats),
        }
    }
}

pub fn normalize(s: &str) -> String {
    s.split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

pub fn message(kind: Kind, seats: u16, name: &str, email: &str) -> Vec<u8> {
    let mut m = CONTEXT.to_vec();
    m.push(kind as u8);
    m.extend_from_slice(&seats.to_be_bytes());
    m.extend_from_slice(normalize(name).as_bytes());
    m.push(b'\n');
    m.extend_from_slice(normalize(email).as_bytes());
    m
}

fn unbase32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.chars() {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = ALPHABET.iter().position(|&a| a as char == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    if acc != 0 {
        return None; // padding bits must be zero
    }
    Some(out)
}

/// Parse a key typed or pasted by the user (spaces, dashes, line breaks and lower
/// case are accepted).
pub fn parse_key(key: &str) -> Option<(Kind, u16, [u8; 64])> {
    let compact: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let up = compact.to_ascii_uppercase();
    let body = up.strip_prefix(PREFIX)?;
    let p = unbase32(body)?;
    if p.len() != PAYLOAD {
        return None;
    }
    let kind = Kind::from_u8(p[0])?;
    let seats = u16::from_be_bytes([p[1], p[2]]);
    if seats == 0 {
        return None;
    }
    let mut sig = [0u8; 64];
    sig.copy_from_slice(&p[3..]);
    Some((kind, seats, sig))
}

/// Short fingerprint of a key (its signature), used for the list of blocked keys.
pub fn fingerprint(sig: &[u8; 64]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(sig)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Check name + e-mail + key against a public key.
pub fn verify_with(
    public_key: &[u8; 32],
    name: &str,
    email: &str,
    key: &str,
) -> Result<License, &'static str> {
    use ed25519_dalek::{Signature, VerifyingKey};
    if normalize(name).is_empty() || normalize(email).is_empty() {
        return Err("Please enter your name and your e-mail address.");
    }
    let (kind, seats, sig) = parse_key(key)
        .ok_or("This licence key is not valid (check that it was copied completely).")?;
    let vk =
        VerifyingKey::from_bytes(public_key).map_err(|_| "Internal error: invalid public key.")?;
    vk.verify_strict(
        &message(kind, seats, name, email),
        &Signature::from_bytes(&sig),
    )
    .map_err(|_| "Name, e-mail address and licence key do not match.")?;
    if REVOKED.contains(&fingerprint(&sig).as_str()) {
        return Err("This licence key has been blocked. Please contact us.");
    }
    Ok(License {
        name: name.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
        email: normalize(email),
        kind,
        seats,
    })
}

/// Check name + e-mail + key against the public key built into this application.
pub fn verify(name: &str, email: &str, key: &str) -> Result<License, &'static str> {
    // A build made with the placeholder key can verify nothing; say so instead of
    // telling a paying customer their key does not match.
    if PUBLIC_KEY.iter().all(|&b| b == 0) {
        return Err("This copy was built without its licence key, so no key can be checked. Please download the current version or contact us.");
    }
    verify_with(&PUBLIC_KEY, name, email, key)
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("variablemu"))
}

/// Per-user licence file written by the registration box.
pub fn user_license_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VARIABLEMU_LICENSE_FILE") {
        return Some(PathBuf::from(p));
    }
    config_dir().map(|d| d.join("license.txt"))
}

/// `variablemu.key` next to the executable (deployed by companies).
pub fn exe_key_path() -> Option<PathBuf> {
    if std::env::var_os("VARIABLEMU_LICENSE_FILE").is_some() {
        return None; // tests: only the explicit file
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("variablemu.key")))
}

pub fn file_text(name: &str, email: &str, key: &str) -> String {
    format!(
        "Variable MU Compressor licence\r\nname={}\r\nemail={}\r\nkey={}\r\n",
        name.trim(),
        email.trim(),
        key.split_whitespace().collect::<String>()
    )
}

/// Read a licence file (`name=`, `email=`, `key=` lines).
pub fn read_file_fields(text: &str) -> Option<(String, String, String)> {
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(k).map(|v| v.trim().to_string()))
    };
    Some((get("name=")?, get("email=")?, get("key=")?))
}

fn read_file(p: &std::path::Path) -> Option<License> {
    let text = std::fs::read_to_string(p).ok()?;
    let (name, email, key) = read_file_fields(&text)?;
    verify(&name, &email, &key).ok()
}

/// The valid licence installed on this machine, if any.
pub fn current() -> Option<License> {
    [exe_key_path(), user_license_path()]
        .into_iter()
        .flatten()
        .find_map(|p| read_file(&p))
}

/// The folder the activation lives in: the one holding `license.txt`.
///
/// Taken from the licence path, not from `config_dir()`, so a portable build
/// (a licence kept beside the program) and the test override both put
/// `activation.txt` next to the licence it belongs to.
fn licence_dir() -> Option<PathBuf> {
    user_license_path().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// Where the licence currently in force was read from, with its raw fields.
///
/// The per-user file wins over the company file next to the program, exactly as
/// in `current()`, so unregistering frees the slot that is actually being used.
fn source() -> Option<(PathBuf, String, String, String)> {
    for p in [exe_key_path(), user_license_path()].into_iter().flatten() {
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let Some((name, email, key)) = read_file_fields(&text) else { continue };
        if verify(&name, &email, &key).is_ok() {
            return Some((p, name, email, key));
        }
    }
    None
}

/// Register this machine: check the key, take a device slot on the licence
/// server, then store the licence.
///
/// **The order matters.** The slot is taken first, so a registration the server
/// refuses (no slot left, blocked licence) leaves nothing on disk and the
/// customer sees the reason instead of a half-registered copy. This is the one
/// step that needs the internet; using the product afterwards does not.
pub fn register(name: &str, email: &str, key: &str) -> Result<License, String> {
    let lic = verify(name, email, key).map_err(|e| e.to_string())?;
    // A company file next to the program wins over the per-user file in `current()`;
    // storing a second licence underneath it would be invisible, so say so instead.
    if let Some(p) = exe_key_path() {
        if read_file(&p).is_some() {
            return Err(format!(
                "This copy is licensed by the file\n{}\nnext to the program, which takes precedence over a key entered here. \
                 Ask your administrator to remove that file if you want to use your own licence.",
                p.display()
            ));
        }
    }
    let path = user_license_path().ok_or("Cannot find a folder to store the licence.")?;
    let dir = path.parent().ok_or("Cannot find a folder to store the licence.")?;
    crate::activation::activate(dir, APP, name, email, key)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot store the licence: {e}"))?;
    std::fs::write(&path, file_text(name, email, key)).map_err(|e| format!("Cannot store the licence: {e}"))?;
    Ok(lic)
}

/// Give this machine's device slot back and remove the licence.
///
/// Needs the internet: a slot freed offline could be reclaimed by the same
/// machine and never really given up. Nothing is removed when the server cannot
/// be reached — the customer is told to try again when connected.
pub fn unregister() -> Result<(), String> {
    let dir = licence_dir();
    let Some((path, name, email, key)) = source() else {
        if let Some(d) = &dir {
            crate::activation::remove(d);
        }
        return Err(
            "There is no licence on this computer to unregister: it is already the evaluation copy."
                .to_string(),
        );
    };
    let user = user_license_path();
    if user.as_deref() != Some(path.as_path()) {
        return Err(format!(
            "The licence in force is the file\n{}\nnext to the program, not one stored by the app. \
             It cannot be removed from inside the program: delete that file to go back to the evaluation copy.",
            path.display()
        ));
    }
    // the activation always lives beside the licence file in the config folder
    if let Some(d) = &dir {
        crate::activation::release(d, APP, &name, &email, &key)?;
    }
    if let Some(p) = &user {
        std::fs::remove_file(p)
            .map_err(|e| format!("The device slot is free, but the licence file could not be deleted: {e}"))?;
    }
    Ok(())
}

/// Activate this machine for a licence that is already on disk (a company
/// `.key` file copied next to the program needs a slot too).
pub fn activate_this_machine() -> Result<crate::activation::Activation, String> {
    let dir = licence_dir().ok_or("Cannot find a folder to store the activation.")?;
    let (_, name, email, key) = source().ok_or("There is no licence on this computer to activate.")?;
    crate::activation::activate(&dir, APP, &name, &email, &key)
}

/// The numbers shown in the Info box, or None when this machine has not
/// registered yet.
pub fn activation() -> Option<crate::activation::Activation> {
    licence_dir().and_then(|d| crate::activation::load(&d, APP))
}

/// Ask the licence server for the current numbers (needs the internet).
pub fn refresh_devices() -> Result<crate::activation::Activation, String> {
    let dir = licence_dir().ok_or("Cannot find a folder to store the activation.")?;
    let (_, name, email, key) = source().ok_or("There is no licence on this computer.")?;
    crate::activation::refresh(&dir, APP, &name, &email, &key)
}
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sign(seed: [u8; 32], kind: Kind, seats: u16, name: &str, email: &str) -> (String, [u8; 32]) {
        let sk = SigningKey::from_bytes(&seed);
        let sig = sk.sign(&message(kind, seats, name, email)).to_bytes();
        (format_key(kind, seats, &sig), sk.verifying_key().to_bytes())
    }

    /// The key formatter, the way the licence manager writes it.
    fn format_key(kind: Kind, seats: u16, sig: &[u8; 64]) -> String {
        let mut p = vec![kind as u8];
        p.extend_from_slice(&seats.to_be_bytes());
        p.extend_from_slice(sig);
        let mut out = String::new();
        let (mut acc, mut bits) = (0u32, 0u32);
        for &b in &p {
            acc = (acc << 8) | b as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
            }
        }
        if bits > 0 {
            out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
        }
        let groups: Vec<String> = out
            .as_bytes()
            .chunks(5)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect();
        format!("{PREFIX}-{}", groups.join("-"))
    }

    #[test]
    fn keys_verify_and_reject() {
        let (key, pk) = sign(
            [7u8; 32],
            Kind::Company,
            25,
            "Jane  Doe",
            "Jane@Example.com",
        );
        assert!(key.starts_with("VMU1-"));
        let l = verify_with(
            &pk,
            " jane doe ",
            "jane@example.COM",
            &key.to_lowercase().replace('-', " "),
        )
        .unwrap();
        assert_eq!((l.kind, l.seats), (Kind::Company, 25));
        assert!(verify_with(&pk, "Jane Doex", "jane@example.com", &key).is_err());
        assert!(verify_with(&pk, "Jane Doe", "other@example.com", &key).is_err());
        assert!(parse_key("VMU1-ABC").is_none());
        // another product's key is never read as ours
        assert!(parse_key(&key.replacen("VMU1", "NVK1", 1)).is_none());
        assert!(parse_key(&key.replacen("VMU1", "MGC1", 1)).is_none());
    }

    /// **A build must not ship the placeholder key.** Until the manager wrote this
    /// product's key, every key was refused with "built without its licence key" —
    /// correct, but it meant the product could not sell. The key was written on
    /// 2026-12-01; this fails if it is ever put back to all zeros by accident.
    #[test]
    fn the_build_carries_a_real_key() {
        assert!(
            !PUBLIC_KEY.iter().all(|&b| b == 0),
            "the all-zero placeholder key: no licence can be checked with this build"
        );
    }

    /// A key actually issued with this product's private key must verify against the
    /// public key compiled into the app. It locks the algorithm (message layout,
    /// normalisation, base32) to the key pair that ships, the way the same vector
    /// does in Nikkomander and Nikkosynth.
    #[test]
    fn key_matches_reference_vector() {
        let key = "VMU1-04003-CF4VD-3MF5P-D8R1Y-2GPDJ-VR32D-WP4DR-9KTKZ-W0P5A-JQMHB-6CS0V-GC72V-B9JD2-CX75H-AYDFC-YJEPC-8RJZ1-EZGCR-YG1HE-D5W58-WZDJS-R30";
        let l = verify("Test Customer", "test@example.com", key).unwrap();
        assert_eq!((l.kind, l.seats), (Kind::Personal, 1));
        // the same three bindings as everywhere else: name, address, and the key itself
        assert!(verify("Test Customerx", "test@example.com", key).is_err());
        assert!(verify("Test Customer", "other@example.com", key).is_err());
        // a key for another product is not ours, even with the right name
        assert!(verify("Test Customer", "test@example.com", &key.replacen("VMU1", "NVK1", 1)).is_err());
    }

    #[test]
    fn the_signed_message_is_what_the_manager_signs() {
        // Names and addresses are normalised, so a customer's spelling of their own
        // name does not change the bytes that were signed.
        assert_eq!(
            message(Kind::Personal, 1, "  Jane   Doe ", "Jane@Example.com "),
            b"VARIABLEMU-LICENSE-1\n\x01\x00\x01jane doe\njane@example.com".to_vec()
        );
    }

    #[test]
    fn only_our_own_site_may_be_opened() {
        assert!(open_url_allowed("https://variablemu.nikkoid.com"));
        assert!(open_url_allowed(
            "https://variablemu.nikkoid.com/?from=update#downloads"
        ));
        assert!(open_url_allowed("https://VARIABLEMU.NIKKOID.COM/buy.html"));
        for bad in [
            "http://variablemu.nikkoid.com",
            "https://variablemu.nikkoid.com.evil.example/",
            "https://evil.example/variablemu.nikkoid.com",
            "https://variablemu.nikkoid.com@evil.example/",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "https://variablemu.nikkoid.com/a b",
        ] {
            assert!(!open_url_allowed(bad), "{bad} should be refused");
        }
    }

    #[test]
    fn a_stored_file_round_trips() {
        let text = file_text("Jane Doe", "jane@example.com", "VMU1-ABCDE-FGHJK");
        let (n, e, k) = read_file_fields(&text).unwrap();
        assert_eq!(
            (n.as_str(), e.as_str(), k.as_str()),
            ("Jane Doe", "jane@example.com", "VMU1-ABCDE-FGHJK")
        );
        // a key typed with spaces or line breaks is stored without them
        let spaced = file_text("Jane", "jane@example.com", "VMU1-ABCDE FGHJK\nLMNPQ");
        assert!(spaced.contains("key=VMU1-ABCDEFGHJKLMNPQ\r\n"), "{spaced}");
    }
}
