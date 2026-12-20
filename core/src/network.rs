use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::bus::Bus;
use solanum_common::bus::network::{Device, Kind, Network, NetworkManager, Saved};
use solanum_common::bus::zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use solanum_common::words::t;

const SERVICE: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const ADDRESSES: &str = "org.freedesktop.NetworkManager.IP4Config";
const WIFI: &str = "802-11-wireless";
const SECURITY: &str = "802-11-wireless-security";
const ANY: &str = "/";
const UP: u32 = 2;
const DOWN: u32 = 4;
const UNPLUGGED: u32 = 20;
const PATIENCE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(250);
const BETWEEN: Duration = Duration::from_secs(20);
const LONGEST: usize = 32;

type Settings<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

pub struct Net {
    bus: Bus,
    manager: NetworkManager,
}

pub fn why(error: &io::Error) -> String {
    if error.kind() == ErrorKind::NotFound {
        return t("NetworkManager isn't running", &[]);
    }
    let said = error.to_string();
    match said.split_once(": ") {
        Some((name, rest)) if name.contains('.') && !name.contains(' ') => rest.to_string(),
        _ => said,
    }
}

fn object(path: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(path).map_err(|error| format!("{path}: {error}"))
}

impl Net {
    pub fn open() -> Result<Net, String> {
        let bus =
            Bus::system().map_err(|error| t("The system bus can't be reached: %s", &[&error]))?;
        Ok(Net {
            manager: NetworkManager::new(&bus),
            bus,
        })
    }

    pub fn asking() -> Result<Net, String> {
        let bus = Net::open()?.bus.asking();
        Ok(Net {
            manager: NetworkManager::new(&bus),
            bus,
        })
    }

    pub fn manager(&self) -> &NetworkManager {
        &self.manager
    }

    pub fn wifi(&self) -> Result<bool, String> {
        self.manager.wifi().map_err(|error| why(&error))
    }

    pub fn devices(&self, kind: Kind) -> Result<Vec<Device>, String> {
        let mut found = self.manager.devices().map_err(|error| why(&error))?;
        found.retain(|device| device.kind == kind);
        Ok(found)
    }

    pub fn adapter(&self) -> Result<Device, String> {
        let first = self.devices(Kind::Wifi)?.into_iter().next();
        first.ok_or_else(|| t("This computer has no Wi-Fi adapter", &[]))
    }

    pub fn look_around(&self, device: &Device) {
        static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
        let mut looked = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
        if looked.is_none_or(|at| at.elapsed() > BETWEEN) {
            looked.replace(Instant::now());
            let _ = self.manager.scan(device);
        }
    }

    pub fn saved(&self) -> Result<Vec<Saved>, String> {
        self.manager.saved().map_err(|error| why(&error))
    }

    pub fn network(&self, device: &Device, ssid: &str) -> Result<Network, String> {
        let all = self.manager.networks(device).map_err(|error| why(&error))?;
        let found = all.into_iter().find(|network| network.ssid == ssid);
        found.ok_or_else(|| t("%s isn't in range any more", &[&ssid]))
    }

    pub fn unplugged(&self, device: &Device) -> bool {
        let state = self
            .bus
            .property::<u32>(SERVICE, &device.path, DEVICE, "State");
        state.is_ok_and(|state| state <= UNPLUGGED)
    }

    pub fn address(&self, device: &Device) -> Option<String> {
        let config: OwnedObjectPath = self
            .bus
            .property(SERVICE, &device.path, DEVICE, "Ip4Config")
            .ok()?;
        let all: Vec<HashMap<String, OwnedValue>> = self
            .bus
            .property(SERVICE, config.as_str(), ADDRESSES, "AddressData")
            .ok()?;
        let first = all.first()?.get("address")?;
        <&str>::try_from(first).ok().map(str::to_string)
    }

    pub fn active(&self, saved: &Saved) -> Option<String> {
        let all: Vec<OwnedObjectPath> = self
            .bus
            .property(SERVICE, PATH, SERVICE, "ActiveConnections")
            .ok()?;
        let uuid = |path: &OwnedObjectPath| {
            let uuid = self
                .bus
                .property::<String>(SERVICE, path.as_str(), ACTIVE, "Uuid");
            uuid.is_ok_and(|uuid| uuid == saved.uuid)
        };
        let found = all.iter().find(|path| uuid(path))?;
        Some(found.as_str().to_string())
    }

    fn settle(&self, active: &str, label: &str) -> Result<(), String> {
        let until = Instant::now() + PATIENCE;
        loop {
            let state = self.bus.property::<u32>(SERVICE, active, ACTIVE, "State");
            match state {
                Ok(UP) => return Ok(()),
                Ok(DOWN) | Err(_) => return Err(t("%s didn't connect", &[&label])),
                _ if Instant::now() > until => {
                    return Err(t("%s took too long to connect", &[&label]));
                }
                _ => thread::sleep(TICK),
            }
        }
    }

    pub fn start(&self, connection: &str, device: &str, label: &str) -> Result<(), String> {
        let wanted = (object(connection)?, object(device)?, object(ANY)?);
        let active: OwnedObjectPath = self
            .bus
            .call(SERVICE, PATH, SERVICE, "ActivateConnection", &wanted)
            .map_err(|error| why(&error))?;
        self.settle(active.as_str(), label)
    }

    pub fn end(&self, active: &str) -> Result<(), String> {
        self.bus
            .call(
                SERVICE,
                PATH,
                SERVICE,
                "DeactivateConnection",
                &(object(active)?,),
            )
            .map_err(|error| why(&error))
    }

    pub fn join_hidden(&self, ssid: &str, password: &str) -> Result<(), String> {
        if ssid.is_empty() || ssid.len() > LONGEST {
            return Err(t("A network's name has 1 to %s bytes", &[&LONGEST]));
        }
        let device = self.adapter()?;
        let mut settings: Settings = HashMap::new();
        settings.insert(
            "connection",
            HashMap::from([("id", Value::from(ssid)), ("type", Value::from(WIFI))]),
        );
        settings.insert(
            WIFI,
            HashMap::from([
                ("ssid", Value::from(ssid.as_bytes().to_vec())),
                ("hidden", Value::from(true)),
            ]),
        );
        if !password.is_empty() {
            settings.insert(
                SECURITY,
                HashMap::from([
                    ("key-mgmt", Value::from("wpa-psk")),
                    ("psk", Value::from(password)),
                ]),
            );
        }
        let wanted = (settings, object(&device.path)?, object(ANY)?);
        let made: (OwnedObjectPath, OwnedObjectPath) = self
            .bus
            .call(SERVICE, PATH, SERVICE, "AddAndActivateConnection", &wanted)
            .map_err(|error| why(&error))?;
        let (saved, active) = made;
        self.settle(active.as_str(), ssid).map_err(|_| {
            let gone = self.saved().unwrap_or_default();
            let gone = gone.iter().find(|each| each.path == saved.as_str());
            if let Some(gone) = gone {
                let _ = self.manager.forget(gone);
            }
            t(
                "%s didn't connect: check its name and its password; it wasn't saved",
                &[&ssid],
            )
        })
    }
}
