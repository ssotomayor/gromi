//! `--probe` prints what this machine offers the client without opening a window,
//! for a desktop nobody developing it can see (#730).

use std::fmt::Write as _;
use std::process::Command;

pub const FLAG: &str = "--probe";

const ENVIRONMENT: &[&str] = &[
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "GDK_BACKEND",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    crate::keyvault::ENV_BACKEND,
];

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_PREFIX: &str = "org.freedesktop.portal.";
const PORTAL_BACKEND_PREFIX: &str = "org.freedesktop.impl.portal.desktop.";

const PORTAL_INTERFACES: &[(&str, &[&str])] = &[
    (
        "ScreenCast",
        &["version", "AvailableSourceTypes", "AvailableCursorModes"],
    ),
    ("Camera", &["version", "IsCameraPresent"]),
    ("GlobalShortcuts", &["version"]),
    ("Notification", &["version"]),
];

const SERVICES: &[&str] = &[
    "org.freedesktop.secrets",
    "org.freedesktop.Notifications",
    "org.kde.StatusNotifierWatcher",
];

const WEBVIEW_JS: &str = r#"
dioxus.send(JSON.stringify({
  peerConnection: typeof RTCPeerConnection !== 'undefined',
  getUserMedia: !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia),
  getDisplayMedia: !!(navigator.mediaDevices && navigator.mediaDevices.getDisplayMedia),
  scriptTransform: typeof RTCRtpScriptTransform !== 'undefined',
  encodedStreams: typeof RTCRtpSender !== 'undefined' && 'createEncodedStreams' in RTCRtpSender.prototype,
  webgl: (function () { try { return !!document.createElement('canvas').getContext('webgl'); } catch (e) { return false; } })(),
  userAgent: navigator.userAgent
}));
"#;

pub fn print() {
    print!("{}", report());
}

/// Only a live page can say what the bundled WebKitGTK was built with, so this goes to the log.
pub fn use_webview_report() {
    use dioxus::prelude::*;
    use_future(|| async {
        match document::eval(WEBVIEW_JS).recv::<String>().await {
            Ok(found) => tracing::info!("webview: {found}"),
            Err(error) => tracing::warn!("webview report failed: {error:?}"),
        }
    });
}

fn report() -> String {
    let mut out = String::new();
    let mut line = |key: &str, value: String| {
        let _ = writeln!(out, "{key}: {value}");
    };
    line("gromi", crate::version::VERSION.to_owned());
    line("system", system());
    line("appimage", yes_no(std::env::var_os("APPIMAGE").is_some()));
    for name in ENVIRONMENT {
        line(name, std::env::var(name).unwrap_or_else(|_| "unset".into()));
    }
    line("gpu drivers", gpu_drivers());
    line("webkitgtk", webkit_version());
    line("log", crate::log_path().display().to_string());

    match busctl(&["introspect", PORTAL, PORTAL_PATH]) {
        Ok(introspection) => {
            for (interface, properties) in portal_interfaces(&introspection) {
                line(&format!("portal {interface}"), properties);
            }
        }
        Err(error) => line("portal", format!("no answer ({error})")),
    }
    match busctl(&["list"]) {
        Ok(names) => {
            line("portal backends", portal_backends(&names));
            for service in SERVICES {
                line(service, service_state(&names, service).to_owned());
            }
        }
        Err(error) => line("session bus", format!("no answer ({error})")),
    }

    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    let socket = |name: &str| yes_no(runtime.as_ref().is_some_and(|dir| dir.join(name).exists()));
    line("pipewire socket", socket("pipewire-0"));
    line("pulse socket", socket("pulse/native"));
    for (key, value) in audio() {
        line(key, value);
    }
    out
}

fn yes_no(value: bool) -> String {
    if value { "yes" } else { "no" }.to_owned()
}

fn system() -> String {
    let name = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|name| name.trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| "unknown".into());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("{name} · {}", kernel.trim())
}

fn gpu_drivers() -> String {
    let mut drivers: Vec<String> = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|card| {
            let name = card.file_name();
            let name = name.to_string_lossy();
            name.starts_with("card") && !name.contains('-')
        })
        .filter_map(|card| std::fs::read_link(card.path().join("device/driver")).ok())
        .filter_map(|driver| Some(driver.file_name()?.to_string_lossy().into_owned()))
        .collect();
    drivers.sort();
    drivers.dedup();
    if drivers.is_empty() {
        "none found".into()
    } else {
        drivers.join(", ")
    }
}

fn webkit_version() -> String {
    // SAFETY: plain getters of compile-time constants in libwebkit2gtk; no GTK state is read.
    let (major, minor, micro) = unsafe {
        (
            webkit2gtk::ffi::webkit_get_major_version(),
            webkit2gtk::ffi::webkit_get_minor_version(),
            webkit2gtk::ffi::webkit_get_micro_version(),
        )
    };
    format!("{major}.{minor}.{micro}")
}

fn busctl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("busctl")
        .args(["--user", "--no-pager", "--no-legend", "--timeout=5"])
        .args(args)
        // An AppImage's library path would be loaded into the system's busctl.
        .env_remove("LD_LIBRARY_PATH")
        .output()
        .map_err(|error| format!("busctl: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn portal_interfaces(introspection: &str) -> Vec<(&'static str, String)> {
    let mut current = "";
    let mut found: Vec<(&str, &str, &str)> = Vec::new();
    for row in introspection.lines() {
        let mut columns = row.split_whitespace();
        let (Some(name), Some(kind)) = (columns.next(), columns.next()) else {
            continue;
        };
        match kind {
            "interface" => {
                current = name.strip_prefix(PORTAL_PREFIX).unwrap_or(name);
                found.push((current, "", ""));
            }
            "property" => {
                if let (Some(property), Some(value)) = (name.strip_prefix('.'), columns.nth(1)) {
                    found.push((current, property, value));
                }
            }
            _ => {}
        }
    }
    PORTAL_INTERFACES
        .iter()
        .map(|(interface, properties)| {
            if !found.iter().any(|(owner, ..)| owner == interface) {
                return (*interface, "absent".to_owned());
            }
            let values: Vec<String> = properties
                .iter()
                .filter_map(|wanted| {
                    found
                        .iter()
                        .find(|(owner, property, _)| owner == interface && property == wanted)
                        .map(|(_, property, value)| format!("{property}={value}"))
                })
                .collect();
            (*interface, values.join(" "))
        })
        .collect()
}

fn bus_names(listing: &str) -> impl Iterator<Item = (&str, bool)> {
    listing.lines().filter_map(|row| {
        let mut columns = row.split_whitespace();
        let name = columns.next()?;
        Some((name, columns.next().is_some_and(|pid| pid != "-")))
    })
}

fn portal_backends(listing: &str) -> String {
    let backends: Vec<&str> = bus_names(listing)
        .filter_map(|(name, _)| name.strip_prefix(PORTAL_BACKEND_PREFIX))
        .collect();
    if backends.is_empty() {
        "none".into()
    } else {
        backends.join(", ")
    }
}

fn service_state(listing: &str, service: &str) -> &'static str {
    match bus_names(listing).find(|(name, _)| *name == service) {
        Some((_, true)) => "running",
        Some((_, false)) => "activatable",
        None => "absent",
    }
}

fn audio() -> Vec<(&'static str, String)> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let describe = |device: Option<cpal::Device>, input: bool| {
        let Some(device) = device else {
            return "none".to_owned();
        };
        let name = crate::audio_device::name(&device).unwrap_or_else(|e| format!("unnamed ({e})"));
        let config = if input {
            device.default_input_config()
        } else {
            device.default_output_config()
        };
        match config {
            Ok(config) => format!(
                "{name} · {} ch · {} Hz · {:?}",
                config.channels(),
                config.sample_rate(),
                config.sample_format()
            ),
            Err(error) => format!("{name} · no default config ({error})"),
        }
    };
    vec![
        ("audio host", format!("{:?}", host.id())),
        ("audio input", describe(host.default_input_device(), true)),
        (
            "audio output",
            describe(host.default_output_device(), false),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTROSPECTION: &str = "\
org.freedesktop.DBus.Properties     interface -         -            -
.Get                                method    ss        v            -
org.freedesktop.portal.Notification interface -         -            -
.AddNotification                    method    sa{sv}    -            -
.version                            property  u         2            emits-change
org.freedesktop.portal.ScreenCast   interface -         -            -
.CreateSession                      method    a{sv}     o            -
.AvailableCursorModes               property  u         7            emits-change
.AvailableSourceTypes               property  u         3            emits-change
.version                            property  u         5            emits-change
";

    const NAMES: &str = "\
:1.4                                   812 pipewire        me :1.4          user@1000.service -       -
org.freedesktop.impl.portal.desktop.gtk      - -           -  (activatable) -                 -       -
org.freedesktop.impl.portal.desktop.hyprland 990 xdg-desktop me :1.31       user@1000.service -       -
org.freedesktop.secrets                      - -           -  (activatable) -                 -       -
org.kde.StatusNotifierWatcher              901 waybar      me :1.22         user@1000.service -       -
";

    #[test]
    fn a_portal_interface_is_listed_with_its_properties_or_as_absent() {
        assert_eq!(
            portal_interfaces(INTROSPECTION),
            [
                (
                    "ScreenCast",
                    "version=5 AvailableSourceTypes=3 AvailableCursorModes=7".to_owned()
                ),
                ("Camera", "absent".to_owned()),
                ("GlobalShortcuts", "absent".to_owned()),
                ("Notification", "version=2".to_owned()),
            ]
        );
    }

    #[test]
    fn a_bus_name_is_running_activatable_or_absent() {
        assert_eq!(portal_backends(NAMES), "gtk, hyprland");
        assert_eq!(
            service_state(NAMES, "org.freedesktop.secrets"),
            "activatable"
        );
        assert_eq!(
            service_state(NAMES, "org.kde.StatusNotifierWatcher"),
            "running"
        );
        assert_eq!(
            service_state(NAMES, "org.freedesktop.Notifications"),
            "absent"
        );
        assert_eq!(portal_backends(""), "none");
    }

    #[test]
    fn the_report_survives_a_machine_with_no_session() {
        let report = report();
        assert!(report.starts_with("gromi: "));
        assert!(report.contains("\nwebkitgtk: 2."));
        assert!(report.contains("\naudio host: "));
    }
}
