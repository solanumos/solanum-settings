use serde_json::Value;
use solanum_common::words::t;

use crate::here::on_path;
use crate::own::Own;
use crate::{job, json};

const VPN: &str = "solanum-vpn";
const NONE: &str = "none";

pub const ROWS: &[Own] = &[Own {
    name: "network.vpn-auto",
    here: || on_path(VPN),
    get: automatic,
    set: |vpn| job::plain(&json::command(VPN, &["auto", vpn]), None),
    choices: Some(able),
}];

fn wireguard() -> Result<Vec<Value>, String> {
    let found = json::from(VPN, &["list", "--json"])?;
    let all = found["vpns"].as_array().into_iter().flatten();
    let ours = all.filter(|vpn| vpn["kind"] == "WireGuard");
    Ok(ours.cloned().collect())
}

fn automatic() -> Result<String, String> {
    let vpns = wireguard()?;
    let chosen = vpns.iter().find(|vpn| vpn["auto"] == true);
    Ok(chosen.map_or_else(|| NONE.to_string(), |vpn| json::text(&vpn["id"])))
}

fn able() -> Vec<(String, String)> {
    let vpns = wireguard().unwrap_or_default();
    let pair = |vpn: &Value| (json::text(&vpn["id"]), json::text(&vpn["name"]));
    let none = (NONE.to_string(), t("None", &[]));
    std::iter::once(none).chain(vpns.iter().map(pair)).collect()
}
