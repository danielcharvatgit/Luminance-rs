//! Texts of the help dialog, in the markup of [`super::markup`].

use crate::app::Snapshot;

fn dimming(snap: &Snapshot) -> String {
    super::markup::escape(snap.dimming.as_deref().unwrap_or("Unavailable"))
}

/// Returns (heading, markup).
#[cfg(windows)]
pub fn text(snap: &Snapshot) -> (&'static str, String) {
    let body = format!(
        "<b>Current session</b>
• Software dimming: {}

<b>Built-in displays</b>
Controlled through the display driver's brightness interface, or WMI when the driver has none. No setup or administrator rights are needed.

<b>External monitors (DDC/CI)</b>
Controlled through the Windows Monitor Configuration API. Enable DDC/CI in the monitor's on-screen menu. Some docks, KVM switches and DisplayLink adapters do not pass DDC/CI through; those monitors still get software dimming.

<b>Software dimming below the minimum</b>
• Gamma ramp: dims the whole picture. Windows only allows ramps close to neutral, so for deeper dimming Luminance Rust switches to the overlay. Setting the DWORD <tt>GdiIcmGammaRange</tt> to <tt>256</tt> under <tt>HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ICM</tt> lifts the limit.
• Overlay: a click-through dark window above everything else.
Closing the window restores normal brightness.",
        dimming(snap),
    );
    ("Help", body)
}

/// Returns (heading, markup).
#[cfg(target_os = "macos")]
pub fn text(snap: &Snapshot) -> (&'static str, String) {
    let body = format!(
        "<b>Current session</b>
• Software dimming: {}

<b>Built-in displays</b>
Controlled through macOS DisplayServices, the interface the brightness keys use. No setup is needed.

<b>External monitors (DDC/CI)</b>
On Macs with Apple silicon, Luminance Rust talks DDC/CI to the monitor through the display port. Enable DDC/CI in the monitor's on-screen menu. The built-in HDMI port of some Mac mini and MacBook Pro models, and many docks and DisplayLink adapters, do not pass DDC/CI through; those monitors still get software dimming. Intel Macs get software dimming only.

<b>Software dimming below the minimum</b>
Dims the picture through the display's gamma table. Night Shift and True Tone keep working; Luminance Rust re-applies its dimming after them. Quitting Luminance Rust restores normal brightness.",
        dimming(snap),
    );
    ("Permissions", body)
}

/// Returns (heading, markup).
#[cfg(target_os = "linux")]
pub fn text(snap: &Snapshot) -> (&'static str, String) {
    let i2c_buses = std::fs::read_dir("/dev")
        .map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("i2c-")).count())
        .unwrap_or(0);
    let flatpak = std::path::Path::new("/.flatpak-info").exists();
    let status = format!(
        "<b>Current session</b>\n• Running in Flatpak: {}\n• Software dimming: {}\n• i2c devices visible: {}\n",
        if flatpak { "yes" } else { "no" },
        dimming(snap),
        i2c_buses,
    );
    let body = format!(
        "{status}
<b>Built-in displays</b>
Work without setup through systemd-logind (system bus name <tt>org.freedesktop.login1</tt>, granted by default).

<b>External monitors (DDC/CI)</b>
1. Flatpak device access: in Flatseal enable <i>All devices</i> (granted by default).
2. Load the <tt>i2c-dev</tt> kernel module on the host:
<tt>sudo modprobe i2c-dev
echo i2c-dev | sudo tee /etc/modules-load.d/i2c-dev.conf</tt>
3. Give your user access to <tt>/dev/i2c-*</tt>: install your distribution's <tt>ddcutil</tt> package (its udev rule grants access to the logged-in user), or join the <tt>i2c</tt> group:
<tt>sudo usermod -aG i2c $USER</tt>
Also enable DDC/CI in the monitor's on-screen menu.

<b>Software dimming below the minimum</b>
• Hyprland, Sway and other wlroots compositors: Wayland gamma control.
• KDE Plasma: click-through overlay layer.
  Both need only the Wayland socket.
• GNOME: Mutter gamma, needs session bus access to <tt>org.gnome.Mutter.DisplayConfig</tt>.
• Cinnamon: Muffin gamma, needs session bus access to <tt>org.cinnamon.Muffin.DisplayConfig</tt>.
  Both are granted by default.
Another program holding the gamma ramp (e.g. wlsunset, gammastep) makes Luminance Rust fall back to the overlay on Wayland."
    );
    ("Permissions", body)
}
