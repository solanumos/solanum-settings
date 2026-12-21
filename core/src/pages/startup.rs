use crate::own::Own;
use crate::{device, root};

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
