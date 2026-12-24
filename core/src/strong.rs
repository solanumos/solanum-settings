use std::path::Path;

use solanum_common::words::t;

use crate::entries::{self, Entry};
use crate::parts::read;

const PARTS: &str = "/sys/bus/pci/devices";
const GRAPHICS: &str = "0x03";
const MARK: &str = "X-Solanum-GPU";
const NVIDIA: &str = "/sys/module/nvidia";
const OFFLOAD: &str = "__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only";
const PRIME: &str = "DRI_PRIME=1";

pub fn here() -> bool {
    let parts = std::fs::read_dir(PARTS).into_iter().flatten().flatten();
    let kinds = parts.map(|part| read(&part.path().join("class")));
    kinds.filter(|kind| kind.starts_with(GRAPHICS)).count() > 1
}

pub fn chosen() -> Vec<Entry> {
    entries::marked(MARK)
}

pub fn others() -> Vec<Entry> {
    entries::untouched()
}

pub fn add(id: &str) -> Result<(), String> {
    let app = others().into_iter().find(|app| app.id == id);
    let app = app.ok_or_else(|| t("There's no app %s here to add", &[&id]))?;
    let card = match Path::new(NVIDIA).exists() {
        true => OFFLOAD,
        false => PRIME,
    };
    entries::keep_own(id, &app.run_with(card, &[(MARK, "true")]))
}

pub fn remove(id: &str) -> Result<(), String> {
    entries::drop_own(id, MARK)
}
