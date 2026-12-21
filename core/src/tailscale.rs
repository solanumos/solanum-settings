use serde_json::Value;
use solanum_common::words::t;

use crate::json;

pub const PROGRAM: &str = "tailscale";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    LoggedOut,
    Starting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tailscale {
    pub state: State,
    pub name: String,
    pub address: String,
}

pub fn read(status: &Value) -> Result<Tailscale, String> {
    let state = match json::text(&status["BackendState"]).as_str() {
        "Running" => State::On,
        "Stopped" => State::Off,
        "NeedsLogin" | "NeedsMachineAuth" => State::LoggedOut,
        "Starting" | "NoState" => State::Starting,
        other => return Err(t("Tailscale says it's %s", &[&other])),
    };
    let name = json::text(&status["Self"]["DNSName"]);
    Ok(Tailscale {
        state,
        name: name.trim_end_matches('.').to_string(),
        address: json::texts(&status["TailscaleIPs"])
            .into_iter()
            .next()
            .unwrap_or_default(),
    })
}

pub fn now() -> Result<Tailscale, String> {
    read(&json::from(PROGRAM, &["status", "--json"])?)
}
