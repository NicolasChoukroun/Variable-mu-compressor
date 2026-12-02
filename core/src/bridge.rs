//! **The page ↔ engine bridge**, shared by the plugin's editor and the app.
//!
//! Kept apart from the webview glue so it builds — and is tested — everywhere,
//! including on a Linux CI machine with no window runtime at all.
//!
//! One JSON message in, one [`Reply`] out. The reply is structured rather than a
//! string of JavaScript: the plugin's editor turns it into a call, and the Tauri
//! app hands the same structure to the page as data. Neither shell evaluates a
//! string the page could have influenced, which keeps a content-security policy
//! possible and an injection impossible.
//!
//! The page never holds the truth. It asks for the state, writes one control at a
//! time, and takes back the value the host actually stored.

// Without a webview editor (Linux today) only the tests and the standalone app call
// the bridge; it is still built so those run everywhere.
#![cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]

use serde::{Deserialize, Serialize};

use crate::values::PanelState;
use crate::{license, presets, session, Meter};

/// One message from the page.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Message {
    /// What to do.
    pub cmd: String,
    /// Which control, for `set`.
    #[serde(default)]
    pub id: String,
    /// The new value, for `set`.
    #[serde(default)]
    pub value: f64,
    /// Free text: a window size, or a URL to open.
    #[serde(default)]
    pub text: String,
    /// The plate's finish, for `preset.save`: a patch carries the day/night choice
    /// it was made in.
    #[serde(default)]
    pub finish: String,
    /// Registration fields.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub key: String,
}

/// What the page should do with a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Replace the whole state.
    State,
    /// Patch one control.
    Value,
    /// The needle.
    Meter,
    /// The session: the update check and the reminder's clock.
    Session,
    /// The licence: registered or not, to whom, and what it costs.
    Licence,
    /// One line for the panel's toast.
    Flash,
    /// The patch list, as the browser draws it.
    Presets,
    /// Nothing to say.
    None,
}

/// A reply, as data.
#[derive(Debug, Clone, Serialize)]
pub struct Reply {
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meter: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// `{updateChecked, nagElapsedMs, nagIntervalMs}`, for `Kind::Session`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<serde_json::Value>,
    /// Whether this copy is registered, for `Kind::Session` and `Kind::Licence`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licensed: Option<bool>,
    /// How many machines the licence covers and how many are in use, for
    /// `Kind::Licence`. `None` until this computer has registered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devices: Option<serde_json::Value>,
    /// Who it is registered to, for `Kind::Licence`. `None` when unregistered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    /// The price the reminder and the registration box quote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    /// One line to show, for `Kind::Flash`, and beside a refusal for `Kind::Presets`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<String>,
    /// The whole patch list, for `Kind::Presets`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presets: Option<serde_json::Value>,
    /// The running version, for `Kind::Session`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Which licence action produced this reply — `register`, `unregister`,
    /// `activate` or `status` — for `Kind::Licence`. The panel shows a result box
    /// for the first three: an action the customer cannot see the outcome of looks
    /// like nothing happened at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Why a licence action failed, for `Kind::Licence`. `None` means it worked.
    /// A refused action is an answer, not a transport error: it must reach the
    /// panel with its reason rather than vanish into a toast.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Reply {
    /// Nothing to say. Also the answer to a message that could not be read.
    pub fn none() -> Self {
        Self {
            kind: Kind::None,
            params: None,
            meter: None,
            id: None,
            value: None,
            session: None,
            licensed: None,
            devices: None,
            who: None,
            price: None,
            flash: None,
            presets: None,
            version: None,
            action: None,
            error: None,
        }
    }

    /// One line for the panel to show.
    pub fn flash(text: impl Into<String>) -> Self {
        Self {
            kind: Kind::Flash,
            flash: Some(text.into()),
            ..Reply::none()
        }
    }

    /// The patch list, and optionally a line about why a save was refused.
    pub fn presets(list: serde_json::Value) -> Self {
        Self {
            kind: Kind::Presets,
            presets: Some(list),
            ..Reply::none()
        }
    }

    /// What the panel needs to run the update check and the reminder clock.
    pub fn session() -> Self {
        let who = license::current().map(|l| l.describe());
        Self {
            kind: Kind::Session,
            session: serde_json::from_str(&session::json()).ok(),
            licensed: Some(who.is_some()),
            who,
            price: Some(license::PRICE_PERSONAL.into()),
            version: Some(crate::VERSION.into()),
            ..Reply::none()
        }
    }

    /// The licence state, as the registration box shows it.
    pub fn licence(who: Option<String>) -> Self {
        Self::licence_action(who, "", None)
    }

    /// A licence action and how it ended: `action` says which one (`register`,
    /// `unregister`, `activate`, `status`; empty for a plain state reply), and
    /// `error` is the reason when it failed.
    pub fn licence_action(who: Option<String>, action: impl Into<String>, error: Option<String>) -> Self {
        let devices = license::activation().map(|a| {
            serde_json::json!({ "total": a.total, "used": a.used, "left": a.left, "label": a.label })
        });
        let action = action.into();
        Self {
            kind: Kind::Licence,
            licensed: Some(who.is_some()),
            who,
            devices,
            action: (!action.is_empty()).then_some(action),
            error,
            price: Some(license::PRICE_PERSONAL.into()),
            ..Reply::none()
        }
    }

    /// The JavaScript expression the plugin's editor evaluates.
    ///
    /// Only ever built from values this module serialised itself: an id comes from
    /// the parameter list, a number from a parameter's range, and a JSON object
    /// from `serde_json`. Nothing the page sent is interpolated unescaped.
    pub fn script(&self) -> String {
        let json = |v: &Option<serde_json::Value>| {
            serde_json::to_string(v.as_ref().unwrap_or(&serde_json::Value::Null))
                .unwrap_or_else(|_| "null".into())
        };
        match self.kind {
            Kind::State => format!(
                "window.ku && window.ku.state({})",
                serde_json::to_string(&serde_json::json!({
                    "params": self.params,
                    "meter": self.meter,
                }))
                .unwrap_or_else(|_| "null".into())
            ),
            Kind::Value => format!(
                "window.ku && window.ku.value({{id:{},value:{}}})",
                serde_json::to_string(self.id.as_deref().unwrap_or(""))
                    .unwrap_or_else(|_| "\"\"".into()),
                self.value.unwrap_or(0.0)
            ),
            Kind::Meter => format!("window.ku && window.ku.meter({})", json(&self.meter)),
            Kind::Session => format!(
                "window.ku && window.ku.session({}, {}, {}, {}, {})",
                json(&self.session),
                self.licensed.unwrap_or(false),
                serde_json::to_string(&self.who).unwrap_or_else(|_| "null".into()),
                serde_json::to_string(self.price.as_deref().unwrap_or(""))
                    .unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(self.version.as_deref().unwrap_or(""))
                    .unwrap_or_else(|_| "\"\"".into())
            ),
            Kind::Licence => format!(
                "window.ku && window.ku.licensed({}, {}, {}, {}, {})",
                serde_json::to_string(&self.who).unwrap_or_else(|_| "null".into()),
                serde_json::to_string(self.price.as_deref().unwrap_or(""))
                    .unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&self.devices).unwrap_or_else(|_| "null".into()),
                serde_json::to_string(&self.action).unwrap_or_else(|_| "null".into()),
                serde_json::to_string(&self.error).unwrap_or_else(|_| "null".into())
            ),
            Kind::Flash => format!(
                "window.ku && window.ku.flash({})",
                serde_json::to_string(self.flash.as_deref().unwrap_or(""))
                    .unwrap_or_else(|_| "\"\"".into())
            ),
            Kind::Presets => format!(
                "window.ku && window.ku.presets({}, {})",
                json(&self.presets),
                serde_json::to_string(&self.flash).unwrap_or_else(|_| "null".into())
            ),
            Kind::None => String::new(),
        }
    }
}

/// The host, abstracted so the bridge can be tested without one.
pub trait HostSync {
    /// Set a parameter by the panel's id, in plain units. Returns the value the host
    /// took — clamped and snapped to the parameter's own range and step — or `None`
    /// when the id is not one the host knows.
    ///
    /// **Why the value comes back from here instead of being read from the
    /// parameters.** Inside a host an edit is not applied where it is made. In VST3
    /// the editor hands the edit to the host, and the new value reaches the parameter
    /// only when the host passes it back in a later process block; in CLAP the edit is
    /// queued as an output event and applied at the end of a block. Reading the
    /// parameter in the same call as the write therefore returns the *previous*
    /// value — the default — and the panel, which paints what the echo says, snapped
    /// back to the default the instant the pointer lifted. The standalone app has no
    /// host and writes into its own store synchronously, so the same panel never did
    /// this there. Each shell now answers with what it wrote, and the panel is right
    /// immediately.
    fn set(&self, id: &str, value: f64) -> Option<f32>;

    /// Open a URL in the system browser. The shell does this, not the bridge: a
    /// page must never be able to name a file path or a shell command, so each shell
    /// keeps its own allowlist (`open_url_allowed` in `license`).
    fn open(&self, _url: &str) -> bool {
        false
    }
}

/// No host. Only the tests use it.
#[cfg(test)]
pub struct NoHost;

#[cfg(test)]
impl HostSync for NoHost {
    /// A hostless "host" that knows exactly the ids the panel knows and keeps no
    /// state: it accepts a write only for a real control, the way both real shells do.
    fn set(&self, id: &str, value: f64) -> Option<f32> {
        crate::KuParams::default()
            .get_value(id)
            .map(|_| value as f32)
    }
}

fn meter_json(meter: &Meter) -> serde_json::Value {
    let (reduction, input, output) = meter.read();
    // `reduction` is a pair: the panel draws two needles, one per channel.
    serde_json::json!({ "reduction": reduction, "input": input, "output": output })
}

/// Handle one message.
///
/// `params` is whatever owns the values — the plugin's parameters behind a host, or the
/// standalone app's own store. See [`PanelState`].
pub fn bridge(params: &dyn PanelState, meter: &Meter, host: &dyn HostSync, msg: &Message) -> Reply {
    // ---- the session: the update check and the reminder -------------------
    // Process-wide (see `session`), so they need neither a host nor a library.
    match msg.cmd.as_str() {
        "session" => return Reply::session(),
        "update.checked" => {
            session::mark_update_checked();
            return Reply::none();
        }
        "nag" => {
            // On screen: mute every instance in the process. Dismissed: unmute, and
            // the next reminder is a full interval away. A registered copy is never
            // muted, whatever the page asks.
            let on = msg.value > 0.5 && !session::licensed();
            session::nag(on);
            return Reply::none();
        }
        _ => {}
    }

    match msg.cmd.as_str() {
        // The page is up: hand it everything it needs to draw, once.
        "ready" => Reply {
            kind: Kind::State,
            params: Some(params.to_json()),
            meter: Some(meter_json(meter)),
            ..Reply::none()
        },
        // ---- the licence ----------------------------------------------------
        // **Every one of these answers with `Kind::Licence` and says which action it
        // was**, work or fail: the panel shows a Success or Failed box, the reason,
        // and "Nothing was changed." A failure returned as a toast is a failure the
        // customer never reads.
        "license.register" => match license::register(&msg.name, &msg.email, &msg.key) {
            Ok(lic) => {
                session::set_licensed(true);
                Reply::licence_action(Some(lic.describe()), "register", None)
            }
            Err(e) => {
                let who = license::current().map(|l| l.describe());
                session::set_licensed(who.is_some());
                Reply::licence_action(who, "register", Some(e))
            }
        },
        "license.unregister" => match license::unregister() {
            Ok(()) => {
                session::set_licensed(false);
                Reply::licence_action(None, "unregister", None)
            }
            // The licence is still on this computer: say so, with the licence's name.
            Err(e) => {
                let who = license::current().map(|l| l.describe());
                Reply::licence_action(who, "unregister", Some(e))
            }
        },
        // Take the slot for a licence already on disk (an old licence, a company .key).
        // `licence_action` reads the device numbers back from `license::activation()`,
        // which `activate_this_machine` has just written.
        "license.activate" => match license::activate_this_machine() {
            Ok(_) => {
                session::set_licensed(true);
                Reply::licence_action(license::current().map(|l| l.describe()), "activate", None)
            }
            Err(e) => Reply::licence_action(
                license::current().map(|l| l.describe()),
                "activate",
                Some(e),
            ),
        },
        "license.status" => {
            let who = license::current().map(|l| l.describe());
            // What the registration box shows and what the reminder does are one fact.
            session::set_licensed(who.is_some());
            Reply::licence_action(who, "status", None)
        }
        // **Is the licence server reachable, and really ours?** The registration box
        // asks as soon as it opens, so an offline machine — or one whose
        // license.nikkoid.com address has been redirected — is told why before a key is
        // typed. `check_server` has the server sign a fresh challenge and checks the
        // signature against the key compiled into this build; the reason travels back
        // verbatim for the panel to show. It changes nothing on disk: `who` is only read.
        "license.check" => {
            let who = license::current().map(|l| l.describe());
            match crate::activation::check_server(license::APP) {
                Ok(()) => Reply::licence_action(who, "check", None),
                Err(e) => Reply::licence_action(who, "check", Some(e)),
            }
        }
        "license.buy" => {
            if host.open(license::BUY_URL) {
                Reply::none()
            } else {
                Reply::flash(format!("Open {} in a browser", license::BUY_URL))
            }
        }
        "open" => {
            // The update notice's download link and the registration box's terms
            // link. A URL from the page is data, so only our own hosts are opened.
            if !license::open_url_allowed(&msg.text) {
                return Reply::flash(format!("Not opening {}", msg.text));
            }
            if host.open(&msg.text) {
                Reply::none()
            } else {
                Reply::flash(format!("Open {} in a browser", msg.text))
            }
        }
        // The panel's 30 Hz poll. The needle is the only thing that moves.
        "meter" => Reply {
            kind: Kind::Meter,
            meter: Some(meter_json(meter)),
            ..Reply::none()
        },
        "set" => {
            if msg.id.is_empty() {
                return Reply::none();
            }
            // Echo the value the host took, so a clamped or stepped parameter snaps
            // the knob to the truth instead of the page's guess. It comes from the
            // write itself, never from a read-back: a host applies the edit a block
            // later, so reading the parameter here would echo the *old* value and
            // spring the knob back to its default (see [`HostSync::set`]).
            match host.set(&msg.id, msg.value) {
                Some(v) => Reply {
                    kind: Kind::Value,
                    id: Some(msg.id.clone()),
                    value: Some(v as f64),
                    ..Reply::none()
                },
                None => Reply::none(),
            }
        }
        // ---- the patches ----------------------------------------------------
        "preset.list" => Reply::presets(presets::all()),
        "preset.save" => {
            match presets::save_to(&presets::dir(), &msg.name, &msg.finish, params.to_json()) {
                Ok(list) => {
                    let list = presets_list(list);
                    Reply::presets(list)
                }
                Err(e) => {
                    let mut r = Reply::presets(presets::all());
                    r.flash = Some(e);
                    r
                }
            }
        }
        "preset.delete" => match presets::delete_to(&presets::dir(), &msg.name) {
            Ok(list) => Reply::presets(presets_list(list)),
            Err(e) => {
                let mut r = Reply::presets(presets::all());
                r.flash = Some(e);
                r
            }
        },
        _ => Reply::none(),
    }
}

/// The factory patches followed by a list of the player's, as one array.
fn presets_list(mine: Vec<presets::Patch>) -> serde_json::Value {
    let mut all = presets::factory();
    all.extend(mine);
    serde_json::Value::Array(all.iter().map(|p| p.to_json()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KuParams;

    fn msg(cmd: &str, id: &str, value: f64) -> Message {
        Message {
            cmd: cmd.into(),
            id: id.into(),
            value,
            ..Message::default()
        }
    }

    #[test]
    fn ready_answers_with_the_whole_state() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("ready", "", 0.0));
        assert_eq!(reply.kind, Kind::State);
        let params = reply
            .params
            .clone()
            .expect("state must carry the parameters");
        assert!(params.get("thresh").is_some());
        assert_eq!(params["tubes"].as_array().map(|a| a.len()), Some(5));
        assert!(reply.script().contains("window.ku.state("));
    }

    #[test]
    fn set_echoes_the_value_the_host_took() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("set", "thresh", 42.0));
        assert_eq!(reply.kind, Kind::Value);
        assert_eq!(reply.id.as_deref(), Some("thresh"));
        assert_eq!(reply.value, Some(42.0));
        assert!(reply.script().contains("\"thresh\""));
    }

    /// **The knob that sprang back, in the plugin only.** A host stores a write a
    /// block later, so the parameters still hold their old values when the reply is
    /// built. The echo must be the value the shell reports, never a read-back of the
    /// parameters: when it was a read-back, every echo said "default" and the panel
    /// painted the knob back to the default the moment the pointer lifted. The
    /// parameters here sit at their defaults on purpose.
    #[test]
    fn the_echo_is_the_write_not_a_stale_read_back() {
        struct Deferred;
        impl HostSync for Deferred {
            fn set(&self, _id: &str, value: f64) -> Option<f32> {
                // What a stepped parameter would keep.
                Some((value * 2.0).round() as f32 / 2.0)
            }
        }
        let p = KuParams::default();
        assert_eq!(p.threshold.value(), 0.0, "the parameter has not moved");
        let m = Meter::default();
        let reply = bridge(&p, &m, &Deferred, &msg("set", "thresh", 42.4));
        assert_eq!(reply.kind, Kind::Value);
        assert_eq!(reply.value, Some(42.5));
        assert!(reply.script().contains("42.5"), "{}", reply.script());
    }

    #[test]
    fn a_refused_id_says_nothing_at_all() {
        struct Refuse;
        impl HostSync for Refuse {
            fn set(&self, _id: &str, _value: f64) -> Option<f32> {
                None
            }
        }
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &Refuse, &msg("set", "thresh", 10.0));
        assert_eq!(reply.kind, Kind::None);
        assert!(reply.script().is_empty());
    }

    #[test]
    fn an_unknown_id_is_ignored() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("set", "nonsense", 1.0));
        assert_eq!(reply.kind, Kind::None);
        assert!(reply.script().is_empty());
    }

    #[test]
    fn an_unknown_command_is_ignored() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("launch.missiles", "", 0.0));
        assert_eq!(reply.kind, Kind::None);
    }

    #[test]
    fn a_host_that_refuses_the_id_is_honoured() {
        struct Refuse;
        impl HostSync for Refuse {
            fn set(&self, _id: &str, _value: f64) -> Option<f32> {
                None
            }
        }
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &Refuse, &msg("set", "thresh", 10.0));
        assert_eq!(reply.kind, Kind::None);
    }

    #[test]
    fn meter_reports_three_numbers() {
        let p = KuParams::default();
        let m = Meter::default();
        m.publish(variablemu_engine::Meter {
            gain_reduction_db: [3.0, 3.0],
            input_rms: 0.1,
            output_rms: 0.05,
        });
        let reply = bridge(&p, &m, &NoHost, &msg("meter", "", 0.0));
        assert_eq!(reply.kind, Kind::Meter);
        let meter = reply.meter.expect("a meter reply must carry the meter");
        let r = meter["reduction"]
            .as_array()
            .expect("reduction must be a pair");
        assert_eq!(r.len(), 2);
        assert!((r[0].as_f64().unwrap_or(0.0) - 3.0).abs() < 1e-6);
    }

    #[test]
    fn the_page_is_handed_the_session_and_the_price() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("session", "", 0.0));
        assert_eq!(reply.kind, Kind::Session);
        assert_eq!(reply.price.as_deref(), Some(crate::license::PRICE_PERSONAL));
        assert!(reply
            .session
            .as_ref()
            .unwrap()
            .get("nagIntervalMs")
            .is_some());
        let s = reply.script();
        assert!(s.starts_with("window.ku && window.ku.session("), "{s}");
        assert!(s.contains("\"$49\""), "{s}");
    }

    #[test]
    fn an_update_check_is_remembered_once() {
        let p = KuParams::default();
        let m = Meter::default();
        bridge(&p, &m, &NoHost, &msg("update.checked", "", 0.0));
        assert!(crate::session::update_checked());
    }

    #[test]
    fn the_shell_is_asked_to_open_our_own_pages_only() {
        struct Opens;
        impl HostSync for Opens {
            fn set(&self, _id: &str, v: f64) -> Option<f32> {
                Some(v as f32)
            }
            fn open(&self, url: &str) -> bool {
                url.starts_with("https://variablemu.nikkoid.com")
            }
        }
        let p = KuParams::default();
        let m = Meter::default();
        let mut buy = msg("license.buy", "", 0.0);
        buy.value = 0.0;
        assert_eq!(bridge(&p, &m, &Opens, &buy).kind, Kind::None);
        // an off-site URL is refused before the shell ever sees it
        let mut evil = msg("open", "", 0.0);
        evil.text = "file:///C:/Windows/notepad.exe".into();
        let r = bridge(&p, &m, &Opens, &evil);
        assert_eq!(r.kind, Kind::Flash);
        assert!(r.flash.unwrap().contains("Not opening"));
        // and with no shell able to open anything, the panel is told the URL
        let r = bridge(&p, &m, &NoHost, &buy);
        assert_eq!(r.kind, Kind::Flash);
        assert!(r.flash.unwrap().contains(crate::license::BUY_URL));
    }

    #[test]
    fn the_patch_list_is_handed_over_with_the_finish() {
        let p = KuParams::default();
        let m = Meter::default();
        let reply = bridge(&p, &m, &NoHost, &msg("preset.list", "", 0.0));
        assert_eq!(reply.kind, Kind::Presets);
        let list = reply
            .presets
            .clone()
            .expect("a patch reply must carry the list");
        let arr = list.as_array().expect("the list is an array");
        // Another test in this file saves a patch, so the list may carry more than
        // the twenty; the twenty are always first, and always the factory's.
        assert!(arr.len() >= 20, "twenty factory patches");
        assert!(arr[..20].iter().all(|p| p["factory"] == true));
        assert!(arr.iter().all(|p| p.get("finish").is_some()));
        let script = reply.script();
        assert!(
            script.starts_with("window.ku && window.ku.presets("),
            "{script}"
        );
        assert!(script.contains("\"finish\":\"bright\""), "{script}");
    }

    #[test]
    fn a_saved_patch_round_trips_through_the_bridge() {
        // The bridge resolves the patch folder itself; the test points it at a
        // scratch folder so it never writes where the player's patches live.
        let dir = std::env::temp_dir().join(format!("vmu-bridge-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("VMU_PRESETS_DIR", &dir);

        let p = KuParams::default();
        let m = Meter::default();
        let mut save = msg("preset.save", "", 0.0);
        save.name = "Bridge Test".into();
        save.finish = "dark".into();
        let reply = bridge(&p, &m, &NoHost, &save);
        assert_eq!(reply.kind, Kind::Presets);
        assert!(reply.flash.is_none(), "{:?}", reply.flash);
        let arr = reply.presets.clone().unwrap();
        let list = arr.as_array().unwrap();
        assert_eq!(list.len(), 21);
        assert_eq!(list[20]["name"], "Bridge Test");
        assert_eq!(list[20]["finish"], "dark");
        // It is on disk, not only in the reply.
        assert!(presets::dir().join("patches.json").is_file());

        // Cancelling out of a name that is a factory patch says so, and does not
        // throw the list away.
        let mut dup = save.clone();
        dup.name = "Bus Glue".into();
        let refused = bridge(&p, &m, &NoHost, &dup);
        assert_eq!(refused.kind, Kind::Presets);
        assert!(refused.flash.unwrap().contains("factory"));

        let mut del = msg("preset.delete", "", 0.0);
        del.name = "Bridge Test".into();
        let after = bridge(&p, &m, &NoHost, &del);
        assert_eq!(after.presets.unwrap().as_array().unwrap().len(), 20);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reply_never_evaluates_page_text() {
        // A hostile id is not an id the host knows, so it produces no script at all.
        let p = KuParams::default();
        let m = Meter::default();
        let evil = msg("set", "');alert(1);//", 1.0);
        let reply = bridge(&p, &m, &NoHost, &evil);
        assert!(reply.script().is_empty());
    }
}
