use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::time::Duration;

use solanum_common::bus::zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use solanum_common::bus::{Bus, Props};
use solanum_common::words::t;

use crate::buses;
use crate::parts::named;

const DAEMON: &str = "/usr/libexec/udisks2/udisksd";
const SERVICE: &str = "org.freedesktop.UDisks2";
const PATH: &str = "/org/freedesktop/UDisks2";
const OBJECTS: &str = "org.freedesktop.DBus.ObjectManager";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const NONE: &str = "/";
const PLUGGED: [&str; 3] = ["/media/", "/run/media/", "/mnt/"];
const LONGEST: Duration = Duration::from_secs(30 * 60);

pub type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub path: String,
    pub device: String,
    pub label: String,
    pub kind: String,
    pub size: u64,
    pub drive: String,
    pub backing: String,
    pub hidden: bool,
    pub inner: bool,
    pub mounts: Option<Vec<String>>,
    pub clear: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    pub path: String,
    pub name: String,
    pub ejects: bool,
    pub powers_off: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    PowerOff,
    Eject,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub block: Block,
    pub drive: Option<Drive>,
    pub locks: Option<String>,
    pub out: Option<Out>,
}

fn text(props: &Props, key: &str) -> String {
    let value = props.get(key);
    let text = value.and_then(|value| <&str>::try_from(value).ok());
    text.unwrap_or_default().trim().to_string()
}

fn object(props: &Props, key: &str) -> String {
    let value = props.get(key).and_then(|value| value.try_clone().ok());
    let path = value.and_then(|value| OwnedObjectPath::try_from(value).ok());
    let path = path.map(|path| path.as_str().to_string());
    path.filter(|path| path != NONE).unwrap_or_default()
}

fn flag(props: &Props, key: &str) -> bool {
    let value = props.get(key);
    value.is_some_and(|value| bool::try_from(value).unwrap_or(false))
}

fn plain(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0);
    String::from_utf8_lossy(&bytes[..end.unwrap_or(bytes.len())]).into_owned()
}

fn copied<T: TryFrom<OwnedValue>>(props: &Props, key: &str) -> Option<T> {
    let value = props.get(key)?.try_clone().ok()?;
    T::try_from(value).ok()
}

fn mounts(props: &Props) -> Vec<String> {
    let mounts: Vec<Vec<u8>> = copied(props, "MountPoints").unwrap_or_default();
    mounts.iter().map(|mount| plain(mount)).collect()
}

fn block(path: &str, faces: &HashMap<String, Props>) -> Option<Block> {
    let props = faces.get(BLOCK)?;
    let device: Vec<u8> = copied(props, "PreferredDevice").unwrap_or_default();
    let labels = [text(props, "IdLabel"), text(props, "HintName")];
    let label = labels.into_iter().find(|label| !label.is_empty());
    Some(Block {
        path: path.to_string(),
        device: plain(&device),
        label: label.unwrap_or_default(),
        kind: text(props, "IdType"),
        size: copied(props, "Size").unwrap_or_default(),
        drive: object(props, "Drive"),
        backing: object(props, "CryptoBackingDevice"),
        hidden: flag(props, "HintIgnore"),
        inner: flag(props, "HintSystem"),
        mounts: faces.get(FILESYSTEM).map(mounts),
        clear: faces
            .get(ENCRYPTED)
            .map(|props| object(props, "CleartextDevice")),
    })
}

fn drive(path: &str, faces: &HashMap<String, Props>) -> Option<Drive> {
    let props = faces.get(DRIVE)?;
    let name = named(&text(props, "Vendor"), &text(props, "Model"));
    Some(Drive {
        path: path.to_string(),
        name,
        ejects: flag(props, "Ejectable") && flag(props, "MediaRemovable"),
        powers_off: flag(props, "CanPowerOff"),
    })
}

fn plugged(mount: &str) -> bool {
    PLUGGED.iter().any(|folder| mount.starts_with(folder))
}

impl Block {
    fn system(&self) -> bool {
        let mounts = self.mounts.iter().flatten();
        mounts.into_iter().any(|mount| !plugged(mount))
    }
}

fn root<'a>(blocks: &'a [Block], block: &'a Block) -> &'a Block {
    let under = blocks.iter().find(|other| other.path == block.backing);
    under.filter(|_| !block.backing.is_empty()).unwrap_or(block)
}

fn out(drive: &Drive, blocks: &[Block]) -> Option<Out> {
    let ours = |block: &&Block| root(blocks, block).drive == drive.path;
    let mut ours = blocks.iter().filter(ours);
    if ours.any(|block| block.system() || block.inner) {
        return None;
    }
    match (drive.powers_off, drive.ejects) {
        (true, _) => Some(Out::PowerOff),
        (false, true) => Some(Out::Eject),
        _ => None,
    }
}

pub fn volumes(blocks: &[Block], drives: &[Drive]) -> Vec<Volume> {
    let shown = |block: &&Block| {
        let locked = block.clear.as_deref() == Some("");
        !block.hidden && !block.system() && (block.mounts.is_some() || locked)
    };
    let volume = |block: &Block| {
        let under = root(blocks, block);
        let drive = drives.iter().find(|drive| drive.path == under.drive);
        Volume {
            block: block.clone(),
            out: drive.and_then(|drive| out(drive, blocks)),
            drive: drive.cloned(),
            locks: (under.path != block.path).then(|| under.path.clone()),
        }
    };
    let mut found: Vec<Volume> = blocks.iter().filter(shown).map(volume).collect();
    found.sort_by(|one, two| {
        let place = |volume: &Volume| (volume.out.is_none(), volume.block.path.clone());
        place(one).cmp(&place(two))
    });
    found
}

pub fn read(objects: &Objects) -> (Vec<Block>, Vec<Drive>) {
    let blocks = objects.iter();
    let blocks = blocks.filter_map(|(path, faces)| block(path.as_str(), faces));
    let drives = objects.iter();
    let drives = drives.filter_map(|(path, faces)| drive(path.as_str(), faces));
    (blocks.collect(), drives.collect())
}

pub fn here() -> bool {
    Path::new(DAEMON).exists()
}

fn why(error: io::Error) -> String {
    buses::why(&error, &t("UDisks isn't running", &[]))
}

fn no_files(error: io::Error) -> String {
    buses::why(&error, &t("There's no file system on it", &[]))
}

pub fn now(bus: &Bus) -> Result<Vec<Volume>, String> {
    let objects: Objects = bus
        .call(SERVICE, PATH, OBJECTS, "GetManagedObjects", &())
        .map_err(why)?;
    let (blocks, drives) = read(&objects);
    Ok(volumes(&blocks, &drives))
}

type Options = HashMap<&'static str, Value<'static>>;

pub struct Asked(Bus);

impl Asked {
    pub fn on(bus: &Bus) -> Asked {
        Asked(bus.within(LONGEST).asking())
    }

    pub fn mount(&self, block: &str) -> Result<String, String> {
        let options = (Options::new(),);
        let at = self.0.call(SERVICE, block, FILESYSTEM, "Mount", &options);
        at.map_err(no_files)
    }

    fn unmount(&self, block: &Block) -> Result<(), String> {
        let options = (Options::new(),);
        let mounts = block.mounts.iter().flatten();
        mounts.into_iter().try_for_each(|_| {
            let done = self
                .0
                .call(SERVICE, &block.path, FILESYSTEM, "Unmount", &options);
            done.map_err(why)
        })
    }

    pub fn unlock(&self, block: &str, password: &str) -> Result<String, String> {
        let with = (password, Options::new());
        let clear: Result<OwnedObjectPath, io::Error> =
            self.0.call(SERVICE, block, ENCRYPTED, "Unlock", &with);
        Ok(clear.map_err(why)?.as_str().to_string())
    }

    pub fn close(&self, volume: &Volume) -> Result<(), String> {
        self.unmount(&volume.block)?;
        let Some(under) = &volume.locks else {
            return Ok(());
        };
        let options = (Options::new(),);
        let done = self.0.call(SERVICE, under, ENCRYPTED, "Lock", &options);
        done.map_err(why)
    }

    pub fn leave(&self, volume: &Volume) -> Result<(), String> {
        self.unmount(&volume.block)
    }

    pub fn take_out(&self, volumes: &[Volume], volume: &Volume) -> Result<(), String> {
        let (Some(drive), Some(out)) = (&volume.drive, volume.out) else {
            return Err(t("This drive stays while the computer runs", &[]));
        };
        let beside = |other: &&Volume| {
            let own = other.drive.as_ref();
            own.is_some_and(|own| own.path == drive.path)
        };
        volumes
            .iter()
            .filter(beside)
            .try_for_each(|volume| self.close(volume))?;
        let method = match out {
            Out::PowerOff => "PowerOff",
            Out::Eject => "Eject",
        };
        let options = (Options::new(),);
        let done = self.0.call(SERVICE, &drive.path, DRIVE, method, &options);
        done.map_err(why)
    }
}
