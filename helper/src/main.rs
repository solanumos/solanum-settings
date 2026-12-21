use std::process::ExitCode;

use settings_core::account;
use settings_core::accounts;
use settings_core::battery::{self, LIMITS};
use settings_core::clean;
use settings_core::computer::{self, LAYOUTS, VARIANTS, ZONE};
use settings_core::cups;
use settings_core::debuggers;
use settings_core::device;
use settings_core::firewall::{self, ON, PORTS};
use settings_core::folders;
use settings_core::language;
use settings_core::login;
use settings_core::media;
use settings_core::network_time;
use settings_core::people::{self, NEW};
use settings_core::picture;
use settings_core::root::HELPER;
use settings_core::sharing;
use settings_core::ssh_server;
use settings_core::stealth;
use settings_core::sudo_minutes;
use settings_core::swap;
use settings_core::time_servers;
use settings_core::u2f::{self, KEYS};
use settings_core::unlock;
use solanum_common::privilege::Helper;

fn main() -> ExitCode {
    Helper::new(HELPER)
        .verb(device::VERB, device::NAMES, |call| {
            Ok(device::rename(&call.args[0])?)
        })
        .describe(
            "Change the computer's name",
            "Changing this computer's name needs an administrator",
        )
        .verb("time-zone", ZONE, |call| {
            Ok(computer::write_zone(&call.args[0])?)
        })
        .describe(
            "Change the time zone",
            "Changing the time zone for everyone needs an administrator",
        )
        .verb(network_time::VERB, network_time::ON, |call| {
            Ok(network_time::turn(&call.args[0])?)
        })
        .describe(
            "Set the clock from the internet, or not",
            "Changing how the clock is set needs an administrator",
        )
        .verb(time_servers::VERB, time_servers::NAMES, |call| {
            Ok(time_servers::write(&call.args[0])?)
        })
        .describe(
            "Change the time servers",
            "Changing the servers that set the clock needs an administrator",
        )
        .verb(language::VERB, language::NAMES, |call| {
            Ok(language::choose(&call.args[0])?)
        })
        .describe(
            "Change the language for everyone",
            "Changing the language for everyone needs an administrator",
        )
        .verb(language::MAKE, language::NAMES, |call| {
            Ok(language::make(&call.args[0])?)
        })
        .describe(
            "Make another region's formats",
            "Making the formats of a region this computer doesn't have needs an administrator",
        )
        .verb(network_time::SYNC, "", |_| Ok(network_time::sync()?))
        .describe(
            "Set the clock now",
            "Setting this computer's clock needs an administrator",
        )
        .verb("keyboard", LAYOUTS, |call| {
            let variants = call.args.get(1).map(String::as_str);
            Ok(computer::write_layouts(&call.args[0], variants)?)
        })
        .then(VARIANTS)
        .takes(1..=2)
        .describe(
            "Change the keyboard layout",
            "Changing the keyboard layout for everyone needs an administrator",
        )
        .verb("keyboard-variant", VARIANTS, |call| {
            let layouts = computer::keyboard("XKBLAYOUT")?;
            computer::variants_ok(&call.args[0], &layouts)?;
            Ok(computer::write_keyboard(&[(
                "XKBVARIANT",
                call.args[0].as_str(),
            )])?)
        })
        .describe(
            "Change the keyboard layout's variant",
            "Changing the keyboard layout for everyone needs an administrator",
        )
        .verb("battery-limit", LIMITS, |call| {
            Ok(battery::write_limit(&call.args[0])?)
        })
        .describe(
            "Change the battery's charge limit",
            "Changing how far the battery charges needs an administrator",
        )
        .verb(cups::VERB, cups::ACTIONS, |call| {
            let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
            Ok(cups::change(&args)?)
        })
        .then(cups::NAMES)
        .then(cups::ADDRESSES)
        .takes(2..=3)
        .describe(
            "Change the printers",
            "Changing the printers for everyone needs an administrator",
        )
        .verb(debuggers::VERB, debuggers::ON, |call| {
            Ok(debuggers::allow(&call.args[0])?)
        })
        .describe(
            "Let debuggers reach any program, or not",
            "Changing what debuggers can reach needs an administrator",
        )
        .verb(login::VERB, login::NAMES, |call| {
            Ok(login::write(&call.args[0])?)
        })
        .describe(
            "Change who logs in by itself",
            "Letting an account in without a password when the computer starts needs an administrator",
        )
        .verb(unlock::FINGER, unlock::PLACES, |call| {
            Ok(unlock::change(&call.verb, &call.args[0], &call.args[1])?)
        })
        .then(unlock::ON)
        .describe(
            "Let a finger in place of the password, or not",
            "Changing what a finger unlocks needs an administrator",
        )
        .verb(unlock::KEY, unlock::PLACES, |call| {
            Ok(unlock::change(&call.verb, &call.args[0], &call.args[1])?)
        })
        .then(unlock::ON)
        .describe(
            "Let a security key in place of the password, or not",
            "Changing what a security key unlocks needs an administrator",
        )
        .verb(firewall::VERB, ON, |call| Ok(firewall::turn(&call.args[0])?))
        .describe(
            "Turn the firewall on or off",
            "Changing the firewall for everyone needs an administrator",
        )
        .verb(firewall::OPEN, PORTS, |call| {
            Ok(firewall::open(&call.args[0])?)
        })
        .describe(
            "Open ports on networks you trust",
            "Opening ports in the firewall needs an administrator",
        )
        .verb(stealth::VERB, stealth::ON, |call| {
            Ok(stealth::turn(&call.args[0])?)
        })
        .describe(
            "Answer pings, or not",
            "Changing the firewall for everyone needs an administrator",
        )
        .verb(sudo_minutes::VERB, sudo_minutes::MINUTES, |call| {
            Ok(sudo_minutes::change(&call.args[0])?)
        })
        .describe(
            "Change how long sudo goes on without asking",
            "Changing when sudo asks for the password needs an administrator",
        )
        .verb(sharing::PRINTERS, sharing::ON, |call| {
            Ok(sharing::share_printers(&call.args[0])?)
        })
        .describe(
            "Share the printers, or stop",
            "Sharing this computer's printers needs an administrator",
        )
        .verb(folders::VERB, folders::ACTS, |call| {
            accounts::share_folders(&call.caller.name, &call.args[0], &call.args[1..])
        })
        .then(folders::NAMES)
        .then(folders::PATHS)
        .then(folders::HOWS)
        .takes(1..=4)
        .describe(
            "Share your folders, or stop",
            "Sharing folders with others needs an administrator",
        )
        .verb(media::VERB, media::ON, |call| {
            Ok(media::turn(&call.args[0])?)
        })
        .describe(
            "Share music, videos and pictures, or stop",
            "Sharing what's on this computer with others needs an administrator",
        )
        .verb(ssh_server::VERB, ssh_server::POLICIES, |call| {
            ssh_server::change(&call.args[0])
        })
        .describe(
            "Change the SSH server",
            "Letting others log in over the network needs an administrator",
        )
        .verb(clean::VERB, clean::WHATS, |call| {
            clean::as_root(&call.args[0], &call.args[1..])
        })
        .then(clean::NAMES)
        .takes(1..=1 + clean::MANY)
        .describe(
            "Clean up packages, logs or kernels",
            "Deleting what the system keeps needs an administrator",
        )
        .verb(swap::VERB, swap::WHATS, |call| {
            Ok(swap::change(&call.args[0], &call.args[1])?)
        })
        .then(swap::SIZES)
        .describe(
            "Change the swap file or zram",
            "Changing what happens when memory is full needs an administrator",
        )
        .group("accounts")
        .verb(account::VERB, account::NAMES, |call| {
            Ok(account::rename(&call.caller.name, &call.args[0])?)
        })
        .describe(
            "Change your name",
            "Changing the name on your account needs an administrator",
        )
        .verb(people::ADD, NEW, |call| {
            let name = call.args.get(2).map_or("", String::as_str);
            accounts::add(&call.args[0], &call.args[1], name)
        })
        .then(people::KINDS)
        .then(account::NAMES)
        .takes(2..=3)
        .describe(
            "Add someone to this computer",
            "Adding an account to this computer needs an administrator",
        )
        .verb(people::REMOVE, login::NAMES, |call| {
            accounts::remove(&call.caller.name, &call.args[0], &call.args[1])
        })
        .then(people::FILES)
        .describe(
            "Remove someone from this computer",
            "Removing an account from this computer needs an administrator",
        )
        .verb(people::ADMIN, login::NAMES, |call| {
            accounts::admin(&call.caller.name, &call.args[0], &call.args[1])
        })
        .then(people::ON)
        .describe(
            "Make someone an administrator, or not",
            "Changing who administers this computer needs an administrator",
        )
        .verb(people::PASSWORD, login::NAMES, |call| {
            accounts::password(&call.args[0])
        })
        .describe(
            "Set someone's password",
            "Setting the password of another account needs an administrator",
        )
        .verb(picture::VERB, picture::ON, |call| {
            accounts::change_picture(&call.caller.name, &call.args[0])
        })
        .describe(
            "Change your picture",
            "Changing the picture on the login screen needs an administrator",
        )
        .verb(u2f::ADD, KEYS, |call| {
            accounts::add_key(&call.caller.name, &call.args[0])
        })
        .dashes()
        .describe(
            "Add a security key",
            "Adding a security key to your account needs an administrator",
        )
        .verb(u2f::REMOVE, "", |call| {
            accounts::remove_keys(&call.caller.name)
        })
        .describe(
            "Remove your security keys",
            "Removing the security keys of your account needs an administrator",
        )
        .serve()
}
