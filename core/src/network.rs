use std::collections::HashMap;
use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::bus::Bus;
use solanum_common::bus::network::{Device, Kind, Network, NetworkManager, Saved};
use solanum_common::bus::zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};
use solanum_common::words::t;

use crate::buses;

const SERVICE: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const ADDRESSES: &str = "org.freedesktop.NetworkManager.IP4Config";
const ANY: &str = "/";
const UP: u32 = 2;
const DOWN: u32 = 4;
const UNPLUGGED: u32 = 20;
const PATIENCE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(250);
const BETWEEN: Duration = Duration::from_secs(20);

pub struct Net {
    bus: Bus,
    manager: NetworkManager,
}

pub fn why(error: &io::Error) -> String {
    buses::why(error, &t("NetworkManager isn't running", &[]))
}

fn object(path: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(path).map_err(|error| format!("{path}: {error}"))
}

impl Net {
    pub fn open() -> Result<Net, String> {
        let bus = buses::system()?;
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

    pub fn switched_off(&self) -> bool {
        let on = self
            .bus
            .property::<bool>(SERVICE, PATH, SERVICE, "WirelessHardwareEnabled");
        on.is_ok_and(|on| !on)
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
}
