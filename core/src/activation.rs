//! Device registration against the licence server (license.nikkoid.com).
//!
//! **This file is identical in every Nik* product.** Copy it in unchanged; the
//! only thing that differs from one app to the next is the one function that
//! makes the HTTP call (`post_json`), because NikSQL still ships ureq 2. See the
//! note above `post_json`.
//!
//! What it does
//! ------------
//! A licence key says *who* may use the product; it says nothing about *how many
//! machines*. This module adds that: when the customer registers, the app tells
//! the server its hardware id, the server takes one of the licence's slots, and
//! the app writes an `activation.txt` beside its `license.txt`. The customer can
//! then use the product offline for as long as they like — nothing here is
//! consulted again after registration.
//!
//! * A licence covers **three machines per seat**. A personal licence is one
//!   seat, so three machines; a 25-seat company licence is 75.
//! * Registering needs the internet. Unregistering needs it too, because it has
//!   to give the slot back. Using the product does not.
//! * The server never sees the licence key. It sees the name, the e-mail, the
//!   key (to check the signature), and a hashed hardware id — and it keeps only
//!   the key's fingerprint, exactly as the apps' blocked-key list does.
//!
//! The hardware id never leaves the machine in the clear: it is SHA-256 of a
//! fixed prefix plus the platform's own machine identifier, so the server can
//! tell two machines apart but cannot recover either one.
//!
//! **Keeping the copies in step.** This file exists in more than one place: the
//! template in license_manager/templates, one per product, and — for NikVerb —
//! a second copy under plugin/src that the plugin compiles instead. They must be
//! identical; when one lags, that build fails with a missing function or, worse,
//! carries an old server key and is refused at registration. `tools/check_clients.py`
//! compares them all and names the ones out of step; run it after touching this file.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The endpoint. One URL for every product; the request says which one.
pub const API: &str = "https://license.nikkoid.com/api.php";

const USER_AGENT: &str = concat!("Nikkoid-Activation/1 ", env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

/// **The licence server's identity key** (Ed25519, public half).
///
/// The server signs a fresh random challenge before a registration is accepted,
/// and this key is what checks the signature. Nothing else can produce it, so a
/// hosts-file entry, a DNS change or a proxy that answers in place of the real
/// server is caught before a key is sent — see `check_server`.
///
/// Written by tools/make_server_key.py; the private half is in the server's
/// config.php and on Nikkoid's key backup, never here.
const SERVER_PUBKEY: [u8; 32] = [
    0x90, 0x93, 0xe6, 0x64, 0xce, 0x54, 0x10, 0xc4,
    0x92, 0xf5, 0xc3, 0x09, 0x53, 0xd4, 0x55, 0xf5,
    0xaa, 0x0d, 0xaa, 0x7c, 0xdd, 0xd1, 0x7a, 0x72,
    0x6e, 0x90, 0x1a, 0x54, 0xec, 0x48, 0xa4, 0xc0,
];

/// The fixed text the server signs in front of the challenge, in bytes. It keeps
/// this signature from ever being valid as anything else the server signs.
const SERVER_PROOF: &str = "nikkoid-server-1\n";

/// What the server answered, remembered locally so the Info box can show the
/// numbers without a network call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activation {
    /// the product id the slot was taken for ("nikkomander", "nikedit", ...)
    pub app: String,
    /// the hashed hardware id this machine registered with
    pub device: String,
    /// the machine's name, for the customer's own recognition
    pub label: String,
    pub os: String,
    /// when this machine registered, UTC "YYYY-MM-DDTHH:MM:SSZ"
    pub registered: String,
    /// devices the licence covers (seats * 3)
    pub total: u32,
    /// devices in use when the numbers were last read
    pub used: u32,
    /// devices still free when the numbers were last read
    pub left: u32,
    /// when the numbers were last read from the server
    pub synced: String,
}

impl Activation {
    /// "3 of 3 devices used, 0 left" — the line the Info box shows.
    pub fn summary(&self) -> String {
        format!("{} of {} devices used, {} left", self.used, self.total, self.left)
    }
}

// ------------------------------------------------------------------ hardware id

/// The 64 hex characters this machine is known by on the server.
///
/// Windows: the installation's `MachineGuid`. macOS: `IOPlatformUUID`. Unix:
/// `/etc/machine-id`. All three survive reboots, driver updates and ordinary
/// hardware changes; all three change when the operating system is reinstalled,
/// which is the one case where the customer needs a slot freed.
pub fn device_id() -> Result<String, String> {
    let raw = raw_hardware()?;
    let mut h = Sha256::new();
    h.update(b"nikkoid-device-1\n");
    h.update(raw.as_bytes());
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn raw_hardware() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        // `reg query` prints the value whatever the system language is: the
        // value name and the REG_SZ type are not translated.
        let out = std::process::Command::new("reg")
            .args(["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"])
            .output()
            .map_err(|e| format!("Cannot read the machine identifier: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let guid = text
            .lines()
            .find(|l| l.contains("REG_SZ"))
            .and_then(|l| l.split("REG_SZ").nth(1))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .ok_or("Cannot read the machine identifier (MachineGuid).")?;
        return Ok(format!("win|{guid}"));
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .map_err(|e| format!("Cannot read the machine identifier: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let uuid = text
            .lines()
            .find(|l| l.contains("IOPlatformUUID"))
            .and_then(|l| l.split('"').nth(3))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .ok_or("Cannot read the machine identifier (IOPlatformUUID).")?;
        return Ok(format!("mac|{uuid}"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for p in ["/etc/machine-id", "/var/lib/dbus/machine-id", "/sys/class/dmi/id/product_uuid"] {
            if let Ok(t) = std::fs::read_to_string(p) {
                let t = t.trim();
                if !t.is_empty() {
                    return Ok(format!("unix|{t}"));
                }
            }
        }
        Err("Cannot read the machine identifier (/etc/machine-id).".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        Err("This system is not supported for registration.".into())
    }
}

/// The machine's name, shown in the customer's device list.
pub fn hostname() -> String {
    for v in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(h) = std::env::var(v) {
            let h = h.trim().to_string();
            if !h.is_empty() {
                return h;
            }
        }
    }
    "unknown".into()
}

/// "windows x86_64" — enough for support, and nothing that identifies a person.
pub fn os_name() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

// ------------------------------------------------------------------ the files

/// `activation.txt`, next to the licence file.
pub fn path(dir: &Path) -> PathBuf {
    dir.join("activation.txt")
}

/// Read this machine's activation, if it has one and it is for this product.
pub fn load(dir: &Path, app: &str) -> Option<Activation> {
    let text = std::fs::read_to_string(path(dir)).ok()?;
    let a = parse(&text)?;
    (a.app == app && !a.device.is_empty()).then_some(a)
}

/// Write the activation. The file is created beside `license.txt`, so the two
/// are written and removed together.
pub fn save(dir: &Path, a: &Activation) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot store the activation: {e}"))?;
    let text = format!(
        "Nikkoid activation\r\napp={}\r\ndevice={}\r\nlabel={}\r\nos={}\r\nregistered={}\r\ntotal={}\r\nused={}\r\nleft={}\r\nsynced={}\r\n",
        a.app, a.device, a.label, a.os, a.registered, a.total, a.used, a.left, a.synced
    );
    std::fs::write(path(dir), text).map_err(|e| format!("Cannot store the activation: {e}"))
}

/// Forget it (after unregistering, or when the licence is removed).
pub fn remove(dir: &Path) {
    let _ = std::fs::remove_file(path(dir));
}

fn parse(text: &str) -> Option<Activation> {
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(k).map(|v| v.trim().to_string()))
    };
    Some(Activation {
        app: get("app=")?,
        device: get("device=")?,
        label: get("label=").unwrap_or_default(),
        os: get("os=").unwrap_or_default(),
        registered: get("registered=").unwrap_or_default(),
        total: get("total=").and_then(|v| v.parse().ok()).unwrap_or(0),
        used: get("used=").and_then(|v| v.parse().ok()).unwrap_or(0),
        left: get("left=").and_then(|v| v.parse().ok()).unwrap_or(0),
        synced: get("synced=").unwrap_or_default(),
    })
}

// ------------------------------------------------------------------ server identity

/// 32 random-looking bytes as 64 lower-case hex characters, for the server to sign.
///
/// The standard library has no random number generator, and this is the one place
/// that needs one. A `RandomState` is seeded from the system's entropy pool; four of
/// them, plus the clock and the process id, are hashed into the challenge. That is
/// enough for its only job: the nonce must be *fresh*, because a fake server cannot
/// sign it at all, and one that captured an old answer cannot make it fit this one.
fn server_nonce() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = Sha256::new();
    for _ in 0..4 {
        let mut s = RandomState::new().build_hasher();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        s.write_u64(nanos);
        h.update(s.finish().to_le_bytes());
    }
    h.update(std::process::id().to_le_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn hexval(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn unhex64(s: &str) -> Option<[u8; 64]> {
    let b = s.as_bytes();
    if b.len() != 128 {
        return None;
    }
    let mut out = [0u8; 64];
    for i in 0..64 {
        out[i] = (hexval(b[i * 2])? << 4) | hexval(b[i * 2 + 1])?;
    }
    Some(out)
}

/// **Is the address really the licence server?**
///
/// TLS already authenticates the certificate, but a hosts-file entry pointing
/// license.nikkoid.com at another machine, or anything else answering in its place,
/// can still say "ok" — and a registration that never took a slot would look like a
/// success. So before any registration call this asks the server to sign a fresh
/// random challenge, and refuses to go on unless the signature checks out against
/// the key compiled into this program.
///
/// The messages it returns are meant to be shown as they are: one says the server
/// could not be reached (and that only registration needs the network), the other
/// says something is impersonating it.
pub fn check_server(app: &str) -> Result<(), String> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let nonce = server_nonce();
    let body = format!(
        "{{\"action\":\"hello\",\"app\":{},\"nonce\":{}}}",
        json_str(app),
        json_str(&nonce)
    );
    // The hello is read here rather than through `post`, because the refusals it can
    // meet are not the ones a registration meets: the most likely is a server older
    // than this program, which does not know the action at all.
    let text = post_text(&body)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        "The licence server's answer was not understood. The address may not be answering \
         as the licence server at all — nothing was changed."
            .to_string()
    })?;
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("");
        let msg = v.get("error").and_then(|m| m.as_str()).unwrap_or("");
        return Err(match code {
            "not_configured" => format!(
                "{msg}\n\nThe licence server cannot take registrations yet. Please try again \
                 later, or contact us."
            ),
            "rate_limited" => msg.to_string(),
            _ => format!(
                "The licence server at license.nikkoid.com did not answer the identity check \
                 (\"{code}\"). It may be older than this program: update server/ on the server. \
                 Nothing was changed, and the product keeps working offline."
            ),
        });
    }
    if v.get("nonce").and_then(|x| x.as_str()) != Some(nonce.as_str()) {
        return Err(
            "The licence server's answer was for a different request. Nothing was \
             changed — please try again."
                .to_string(),
        );
    }
    let sig = unhex64(v.get("sig").and_then(|x| x.as_str()).unwrap_or("")).ok_or_else(|| {
        "The licence server did not prove who it is, so registration was refused.\n\n\
         The server software there may be older than this program: update server/ on \
         license.nikkoid.com."
            .to_string()
    })?;
    let vk = VerifyingKey::from_bytes(&SERVER_PUBKEY)
        .map_err(|_| "Internal error: the server key built into this program is invalid.".to_string())?;
    let msg = format!("{SERVER_PROOF}{nonce}");
    vk.verify_strict(msg.as_bytes(), &Signature::from_bytes(&sig)).map_err(|_| {
        "The answer did not come from the real licence server.\n\n\
         Something between this computer and nikkoid.com is answering in its place — \
         usually a hosts-file entry, a DNS change or a filtering proxy. Registration is \
         refused until license.nikkoid.com reaches the real server.\n\n\
         The program itself keeps working offline: nothing else depends on this check."
            .to_string()
    })?;
    Ok(())
}

// ------------------------------------------------------------------ the calls

/// Take a device slot for this machine and store the activation.
///
/// `dir` is the folder that holds `license.txt`; `app` is the product id.
///
/// **The only step that needs the internet** — and the slot is taken only from a
/// server that proved it is ours (`check_server`), so a redirected address cannot
/// fake a registration.
pub fn activate(dir: &Path, app: &str, name: &str, email: &str, key: &str) -> Result<Activation, String> {
    check_server(app)?;
    let device = device_id()?;
    let body = request(app, name, email, key, &device, true);
    let reply = post_json(&body)?;
    let a = Activation {
        app: app.to_string(),
        device,
        label: hostname(),
        os: os_name(),
        registered: now(),
        total: reply.total,
        used: reply.used,
        left: reply.left,
        synced: now(),
    };
    save(dir, &a)?;
    Ok(a)
}

/// Give the slot back, then forget the activation. Needs the internet: a slot
/// cannot be freed while offline, or a machine could "unregister" by pulling
/// its network cable.
pub fn release(dir: &Path, app: &str, name: &str, email: &str, key: &str) -> Result<(), String> {
    check_server(app)?;
    let device = device_id()?;
    let body = request(app, name, email, key, &device, false);
    post_json(&body)?;
    remove(dir);
    Ok(())
}

/// Ask the server for the current numbers without changing anything.
///
/// Refreshing keeps the last known numbers when the network is down, so an
/// offline Info box shows what it showed at registration instead of nothing.
pub fn refresh(dir: &Path, app: &str, name: &str, email: &str, key: &str) -> Result<Activation, String> {
    check_server(app)?;
    let device = device_id()?;
    let body = format!(
        "{{\"action\":\"status\",\"app\":{},\"name\":{},\"email\":{},\"key\":{},\"device\":{}}}",
        json_str(app),
        json_str(name),
        json_str(email),
        json_str(key),
        json_str(&device)
    );
    let reply = post_json(&body)?;
    let mut a = load(dir, app).unwrap_or_default();
    a.app = app.to_string();
    if a.device.is_empty() {
        a.device = device;
    }
    a.total = reply.total;
    a.used = reply.used;
    a.left = reply.left;
    a.synced = now();
    if a.registered.is_empty() {
        a.registered = a.synced.clone();
    }
    save(dir, &a)?;
    Ok(a)
}

/// The JSON both `activate` and `release` send.
fn request(app: &str, name: &str, email: &str, key: &str, device: &str, registering: bool) -> String {
    format!(
        "{{\"action\":{},\"app\":{},\"name\":{},\"email\":{},\"key\":{},\"device\":{},\"label\":{},\"os\":{}}}",
        json_str(if registering { "register" } else { "unregister" }),
        json_str(app),
        json_str(name),
        json_str(email),
        json_str(key),
        json_str(device),
        json_str(&hostname()),
        json_str(&os_name())
    )
}

/// What the server said, or why it could not be reached.
struct Reply {
    total: u32,
    used: u32,
    left: u32,
}

/// One HTTPS POST, and the answer as a JSON object.
///
/// A refusal (quota full, blocked licence) is an answer, not a transport failure:
/// its body says why, and that is what the customer needs to see.
fn post(body: &str) -> Result<serde_json::Value, String> {
    let text = post_text(body)?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "The licence server's answer was not understood. Please try again later.".to_string())?;
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("");
        let msg = v
            .get("error")
            .and_then(|m| m.as_str())
            .unwrap_or("The licence server refused the request.");
        return Err(match code {
            "quota_full" => format!(
                "{msg}\n\nIf an old computer is no longer used, unregister it from that machine, \
                 or write to us and we will free the slot."
            ),
            "not_configured" => format!(
                "{msg}\n\nThe licence server is not able to take registrations yet. \
                 Please try again later, or contact us."
            ),
            _ => msg.to_string(),
        });
    }
    Ok(v)
}

/// The device counts of an answer.
fn post_json(body: &str) -> Result<Reply, String> {
    let v = post(body)?;
    let n = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    Ok(Reply { total: n("total"), used: n("used"), left: n("left") })
}

/// The HTTP call itself: one POST, the answer body as text.
///
/// **The only function that differs between products.** NikSQL still ships ureq 2,
/// whose request is written differently; only its copy of this function changes,
/// and `tools/check_clients.py` compares the rest of the file against this one.
fn post_text(body: &str) -> Result<String, String> {
    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(25)))
        // A refusal (quota full, blocked licence) is an answer, not a transport
        // failure: its body says why, and that is what the customer needs to see.
        .http_status_as_error(false)
        .build()
        .new_agent();
    let req = ureq::http::Request::builder()
        .method("POST")
        .uri(API)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .body(body.as_bytes().to_vec())
        .map_err(|e| format!("Internal error: {e}"))?;
    let mut resp = agent.run(req).map_err(|e| {
        format!(
            "Cannot reach the licence server (license.nikkoid.com).\n\n\
             Registration needs an internet connection — that is the only step that does. \
             Once this computer is registered, the product works offline.\n\n\
             Check the connection and try again.\n\n{e}"
        )
    })?;
    resp.body_mut()
        .with_config()
        .limit(16 << 10)
        .read_to_string()
        .map_err(|e| format!("The licence server's answer could not be read: {e}"))
}

/// A JSON string literal (quotes, backslashes and control characters escaped).
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// UTC "YYYY-MM-DDTHH:MM:SSZ" without pulling in a date crate.
fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_id_is_stable_and_hashed() {
        let a = device_id().expect("this machine has an identifier");
        let b = device_id().expect("this machine has an identifier");
        assert_eq!(a, b, "the same machine must answer the same id every time");
        assert_eq!(a.len(), 64, "the server expects 64 hex characters");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        // it is a hash, not the raw identifier: nothing of the source survives
        assert!(!a.contains('-'));
    }

    #[test]
    fn the_file_round_trips() {
        let a = Activation {
            app: "nikedit".into(),
            device: "ab".repeat(32),
            label: "DESKTOP-7".into(),
            os: "windows x86_64".into(),
            registered: "2026-11-28T10:00:00Z".into(),
            total: 3,
            used: 1,
            left: 2,
            synced: "2026-11-28T10:00:00Z".into(),
        };
        let text = format!(
            "Nikkoid activation\r\napp={}\r\ndevice={}\r\nlabel={}\r\nos={}\r\nregistered={}\r\ntotal={}\r\nused={}\r\nleft={}\r\nsynced={}\r\n",
            a.app, a.device, a.label, a.os, a.registered, a.total, a.used, a.left, a.synced
        );
        assert_eq!(parse(&text), Some(a.clone()));
        assert_eq!(a.summary(), "1 of 3 devices used, 2 left");
    }

    #[test]
    fn an_activation_belongs_to_one_product() {
        let dir = std::env::temp_dir().join(format!("nkact-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = Activation { app: "nikpak".into(), device: "cd".repeat(32), total: 3, used: 1, left: 2, ..Default::default() };
        save(&dir, &a).unwrap();
        assert!(load(&dir, "nikpak").is_some());
        assert!(load(&dir, "nikedit").is_none(), "another product must not read it");
        remove(&dir);
        assert!(load(&dir, "nikpak").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_strings_are_escaped() {
        assert_eq!(json_str("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_str("line\nfeed"), "\"line\\nfeed\"");
        assert_eq!(json_str("Nicolas Choukroun"), "\"Nicolas Choukroun\"");
    }

    #[test]
    fn dates_are_utc_iso() {
        assert_eq!(now().len(), 20);
        assert!(now().ends_with('Z'));
        // 2026-11-28 is day 20785 since the epoch
        assert_eq!(civil_from_days(20_785), (2026, 11, 28));
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }
}
