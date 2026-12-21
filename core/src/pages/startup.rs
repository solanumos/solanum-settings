use crate::job;
use crate::json;
use crate::own::{Live, Own};
use crate::{device, root};

const RESTART: [&str; 2] = ["reboot", "--firmware-setup"];

pub const ROWS: &[Own] = &[Own {
    name: "startup.name",
    here: device::here,
    get: device::name,
    set: |name| {
        let name = name.to_ascii_lowercase();
        device::name_ok(&name)?;
        root::run(device::VERB, &[&name])
    },
    choices: None,
}];

pub const LISTS: &[Live] = &[Live {
    name: "startup.firmware",
    here: device::firmware_here,
    read: || Ok(Vec::new()),
    inside: None,
    act: |_| job::plain(&json::command("systemctl", &RESTART), None),
}];
