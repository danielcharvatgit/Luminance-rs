# Luminance Rust (luminance-rs)

A Rust port of [Luminance](https://github.com/sidevesh/Luminance), the GTK app
for controlling the brightness of built-in and external (DDC/CI) displays. It
adds **software dimming below the hardware minimum** and runs on **Linux**
(Flatpak, deb, Arch package, AppImage), **Windows** (installer or a single
portable .exe, x64 and ARM64) and **macOS** (.pkg). An **Android** app with
the same Rust core is in [`android/`](android/).

The app is called **Luminance Rust**; the executable and the packages are
called `luminance-rs`. Its application ID (Flatpak, desktop file, D-Bus) is
`cz.luminance_rs.Luminance_Rs`; see [Upgrading](#upgrading-from-301-or-older)
if you used 3.0.1 or older.

## Features

- **Built-in panels** go through `systemd-logind` (`Session.SetBrightness`), so
  no udev rule or `video` group is needed. The hardware never goes below ~1 %,
  because 0 turns the backlight off on many laptops.
- **External monitors** use DDC/CI over `/dev/i2c-*` (brightness and contrast).
  There is a native Rust implementation, so libddcutil is not needed.
- **Few dependencies.** The window is drawn with [egui](https://github.com/emilk/egui)
  (eframe, OpenGL); on Linux GLib/GIO run the D-Bus service. Windows and macOS
  need no GLib: a small event loop of its own (`src/runtime.rs`) takes its place.
  Besides those, the only crate is `libc` (Linux and macOS). The Wayland dimmer speaks the wire protocol directly
  (`src/dim/wire.rs`) instead of using `wayland-client`, JSON is handled by a
  small built-in module (`src/json.rs`) instead of `serde_json`, and the few
  Win32 functions the Windows build needs are declared in `src/win32.rs`.
- **Extra dimming below the minimum.** The bottom 25 % of every slider, left of
  the mark, dims the picture in software while the backlight stays at its
  minimum:

  | Desktop | Method | Notes |
  |---------|--------|-------|
  | GNOME (Mutter, Wayland and X11) | `org.gnome.Mutter.DisplayConfig.SetCrtcGamma` | Keeps the current Night Light tint and re-applies itself if the settings daemon replaces the ramp |
  | Cinnamon (Muffin, X11 and Wayland) | `org.cinnamon.Muffin.DisplayConfig.SetCrtcGamma` | Same as GNOME |
  | Hyprland, Sway, river, … | `wlr-gamma-control` (gamma ramp) | Also dims the cursor. Falls back to the overlay if another tool (wlsunset, gammastep) holds the ramp |
  | KDE Plasma (KWin) | `wlr-layer-shell` overlay, click-through | |

  **Menu → Darkest Level** (5 % to 50 %) sets how dark the screen gets at the
  left end of the slider; it never goes fully black. It only applies while
  **Extra Dimming Below Minimum** is on, and is greyed out otherwise.
- **Monitors without DDC/CI** (for example when there is no i2c access) still
  get a software-dimming slider.
- **Linked brightness**, contrast controls (hidden by default: turn off **Menu →
  Hide Contrast Controls** to see them), and an option to hide the built-in
  display while the lid is closed (UPower).
- **No sudden jumps.** One press on a slider changes it by at most 30 points, so
  a stray click cannot black out or blind; press again to go further, or drag
  the handle, which reaches the whole range. The command line has no such limit.
- **Window** with its own header bar (refresh, menu and the window buttons in
  one bar, as in GNOME), light (default) or dark theme (**Menu → Appearance**),
  raindrop-shaped slider handles and a clear focus ring for keyboard use (Tab,
  arrow keys, Page Up/Down, Home/End on a slider). While nothing in the window
  is selected, the **left/right arrow keys** make the primary display slightly
  darker or brighter (2 points per press, always to an even value); all displays
  while their brightness is linked. See [Keyboard](#keyboard). The title stays between the buttons
  however narrow the window is.
- **Menus** open next to the element that is selected with the keyboard, or under
  a moving pointer: submenus roll out between the end of their name and the
  arrow, or when the entry is pressed (pressing it again rolls them in). They
  stay open while the pointer is on its way to them, and close by themselves
  once nothing in them is selected or hovered.
- **Menu → About Luminance Rust** and `--version` say which kind of package is
  installed (Flatpak, AppImage, deb, …) and what it is called.
- **CLI** with an interactive terminal mode, xrandr-style options and the
  original's options, plus a **D-Bus interface** compatible with the original
  for hotkeys and OSD helpers.

## Packages

`./build.py` builds the release packages into `dist/`. It first checks the
tools each target needs (Docker, flatpak and org.flatpak.Builder, Rust, GLib
development files) and offers to install the missing ones through
apt/dnf/pacman/zypper or rustup (`make dist` runs it too). It also runs on
Windows, see below:

```sh
./build.py                       # all of them (exe, deb, arch, appimage, flatpak, apk)
./build.py exe deb               # or just some
./build.py build-arm             # ARM64: Windows installer + portable, Flatpak, AppImage
./build.py --check deb flatpak   # only check the tools, build nothing
./build.py --yes                 # install what is missing without asking, then build all
./build.py native                # cargo build --release on this machine
./build.py macos                 # on a Mac: the app and its .pkg installer
```

| Package | File | Runs on |
|---------|------|---------|
| Windows installer | `dist/luminance-rs-<version>-setup.exe` | Windows 10/11, x64 |
| Windows portable | `dist/luminance-rs-<version>-portable.exe` | Windows 10/11, x64; a single file, no installation |
| Debian package | `dist/luminance-rs_<version>_amd64.deb` | Debian 13+, Ubuntu 25.04+ |
| Arch Linux package | `dist/luminance-rs-<version>-1-x86_64.pkg.tar.zst` | Arch Linux and derivatives (`sudo pacman -U …`) |
| AppImage | `dist/luminance-rs-<version>-x86_64.AppImage` | most distributions |
| Flatpak | `dist/luminance-rs-<version>-x86_64.flatpak` | any distribution with Flatpak |
| Android | `dist/luminance-rs-<version>.apk` | Android 8+ |
| macOS installer | `dist/macos/luminance-rs-<version>.pkg` | macOS 11+, Apple silicon and Intel |
| ARM64 (`build-arm`) | `dist/luminance-rs-<version>-arm64-setup.exe`, `…-arm64-portable.exe`, `dist/luminance-rs-<version>-aarch64.flatpak`, `…-aarch64.AppImage` | Windows on ARM, ARM64 Linux |

Everything but the Flatpak and macOS is built in Docker containers, so the
host only needs Docker. The Windows build cross-compiles with llvm-mingw; the
program needs only Windows' own DLLs, so the portable .exe is the program
itself. The installer is made with Inno Setup under wine. The ARM64 Flatpak
and AppImage are built under qemu emulation, which `build.py build-arm` offers
to register (`docker run --privileged --rm tonistiigi/binfmt --install arm64`,
until the next reboot); expect them to take much longer than the x86_64 ones.
The macOS app can only be linked on a Mac: `.github/workflows/macos.yml`
builds it on GitHub's macOS runners.
`dist/windows/` contains the Inno Setup script of the installer. The Flatpak
needs `org.flatpak.Builder` (see below).

**On Windows** run `python build.py` (Python 3.9 or newer). Missing tools are
installed with winget: Docker Desktop for the packages, Rust and the Visual
Studio C++ build tools for `native`. All packages except the Flatpak and the
macOS one can be built there; for the Flatpak use WSL.

**Docker** stays the container tool. There is no widely used replacement for it
written in Rust: [youki](https://github.com/youki-dev/youki) only replaces
`runc`, the low-level runtime underneath Docker or Podman, and cannot build
images. The environment variable `DOCKER` selects another
Docker-compatible command.

Versions follow [Semantic Versioning](https://semver.org/). The version in
`Cargo.toml` is the only place to change it; `build.py` rejects anything that
is not a semantic version. Debian packages turn a pre-release such as
`2.2.0-rc.1` into `2.2.0~rc.1` so that it sorts before `2.2.0`.

### Upgrading from 3.0.1 or older

The app was called Luminance, with the ID `io.github.luminance_rs.Luminance`.

- **deb, Arch, Windows installer, Android:** the new version replaces the old
  one and keeps the settings.
- **Flatpak:** the new ID makes it a new app. Remove the old one with
  `flatpak uninstall io.github.luminance_rs.Luminance`; to keep the settings,
  first copy `~/.var/app/io.github.luminance_rs.Luminance/config/luminance-rs/`
  to `~/.var/app/cz.luminance_rs.Luminance_Rs/config/`.
- **macOS:** the app is now `Luminance Rust.app`; delete the old `Luminance.app`.
- **Hotkeys and scripts** that use `flatpak run` or D-Bus need the new ID.

### Windows

- **Built-in displays** use the display driver's brightness interface
  (`\\.\LCD`), or WMI when the driver has none.
- **External monitors** use DDC/CI through the Windows Monitor Configuration
  API. No drivers or administrator rights are needed.
- **Extra dimming** uses the gamma ramp. Windows refuses ramps far from
  neutral, so for deeper dimming Luminance switches to a click-through overlay
  window. Setting the DWORD `GdiIcmGammaRange` to `256` under
  `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM` lifts that limit.
- Displays are named `DISPLAY1`, `DISPLAY2`, … as in Windows' display settings.
- `luminance-rs-cli.exe` is the command line tool, with the same options as on
  Linux. There is no D-Bus on Windows, so it controls the hardware directly:
  values are hardware percentages, and software dimming is only available in
  the app. The installer can add it to `PATH`.
- Closing the window restores normal brightness. The lid option is not
  available.

### macOS

- **Built-in displays** use DisplayServices, the interface of the brightness
  keys.
- **External monitors** use DDC/CI over IOAVService on Macs with Apple
  silicon (as MonitorControl and Lunar do). Intel Macs, and ports or docks
  that do not pass DDC/CI through, get software dimming only.
- **Extra dimming** scales the display's gamma table; it is re-applied every
  few seconds in case Night Shift or True Tone replace it, and quitting
  restores the ColorSync settings.
- The lid option uses the IOKit clamshell state. Displays are named
  `display-<id>` on the command line. As on Windows there is no D-Bus, so the
  CLI (`/Applications/Luminance Rust.app/Contents/MacOS/luminance-rs`) controls the
  hardware directly, and closing the window restores normal brightness.
- The installer is not notarized: open it with right-click → **Open** the
  first time.

### Android

[`android/`](android/) is an Android Studio / Gradle project with a native
Kotlin UI. Its core is Rust ([`android/rust`](android/rust)): the same slider
mapping as the desktop app (`src/levels.rs`), loaded through JNI. The slider
sets the system brightness (after the user allows **Modify system settings**)
and dims below the minimum with a click-through overlay (**Display over other
apps**). Luminance opens as a **popup** over whatever is on the screen; tapping
next to it closes it, and the strips behind the status and navigation bars are
dark in both themes.

While Luminance runs it shows a **permanent notification** (allow
notifications when asked). Tapping it opens the popup, and it has two buttons:

- **Reset brightness** removes the dimming and goes back to the system
  brightness (and adaptive brightness) from before Luminance changed it.
  Brightness changed elsewhere in the meantime is left alone.
- **Quit** ends the app: dimming, notification and popup. **Quit Luminance Rust**
  in the popup does the same. The version and the licence are shown below it.

The slider also reacts to touches a whole handle above and below it, so it is
easy to grab; it looks the same. One touch moves it by at most 30 points, as on
the desktop: tap again to go further, or drag the handle.

**Darkest level** sets how dark the screen gets at the left end of the slider
(20 % to 50 %). Like on the desktop it is only used, and only enabled, while
**Extra dimming below minimum** is on.

Switching **Extra dimming below minimum** keeps the brightness and moves the
slider to the same place in its new range, for example from 0 % to 25 %. Only a
screen dimmed below the minimum gets brighter when the option is turned off,
and Luminance then says so.

Android 12+ only lets touches pass through overlays up to 80 %
opacity, so the darkest level is 20 %. `./build.py apk` builds a signed APK in
Docker (SDK, NDK and Gradle are downloaded into the image; the image build
accepts the Android SDK licenses). Without `LUMINANCE_KEYSTORE` (and
`LUMINANCE_KEYSTORE_PASSWORD`, `LUMINANCE_KEY_ALIAS`,
`LUMINANCE_KEY_PASSWORD`) it is signed with a debug key kept in the build
volume.

### Debian and Arch packages

Besides the program, the .deb and the Arch package install a udev rule that
gives the logged-in user access to `/dev/i2c-*` and load the `i2c-dev` module
at boot, so external monitors work right after installation without the steps
under [Permissions](#permissions).

## Build and install the Flatpak

`./build.py flatpak` builds the bundle (with `--disable-rofiles-fuse`, so it
also works where FUSE is not usable, e.g. in containers). By hand:

Requirements (one time):

```sh
flatpak install flathub org.freedesktop.Sdk//26.08 org.freedesktop.Platform//26.08 \
    org.freedesktop.Sdk.Extension.rust-stable//26.08 org.flatpak.Builder
```

(Up to 3.0.1 it used the GNOME 49 runtime, unsupported since October 2026. The
app draws its own window, so it needs nothing from GNOME's runtime.)

Then:

```sh
make install    # vendors crates (cargo vendor) and builds + installs the Flatpak
make bundle     # optional: single-file luminance-rs.flatpak to copy elsewhere
flatpak run cz.luminance_rs.Luminance_Rs
```

The Flatpak build itself is offline. `make vendor` puts all crates into
`vendor/`, and `.cargo/config.toml` points cargo at them. You need the system
`cargo` only for that vendoring step.

## Permissions

All of these are in the manifest by default and can be changed in **Flatseal**:

| Permission | Used for |
|------------|----------|
| `--share=ipc`, `--socket=fallback-x11` | The window in X11 sessions |
| `--socket=wayland` | Software dimming on Hyprland/Sway/KDE (protocol objects on its own Wayland connection) |
| `--talk-name=org.gnome.Mutter.DisplayConfig` | Software dimming on GNOME |
| `--talk-name=org.cinnamon.Muffin.DisplayConfig` | Software dimming on Cinnamon |
| `--system-talk-name=org.freedesktop.login1` | Built-in backlight |
| `--system-talk-name=org.freedesktop.UPower` | Lid state |
| `--device=all` | `/dev/i2c-*` for DDC/CI monitors |

Built-in displays and software dimming need **no host changes**. External
monitors over DDC/CI are the one exception, because Flatpak cannot load kernel
modules or change device permissions on the host. They need the `i2c-dev`
module and access to `/dev/i2c-*`. Many distributions already provide this
through the `ddcutil` package's udev rule. Otherwise:

```sh
sudo modprobe i2c-dev
echo i2c-dev | sudo tee /etc/modules-load.d/i2c-dev.conf
sudo usermod -aG i2c $USER   # or install ddcutil for its uaccess udev rule
```

The app finds this problem by itself, shows a notice the first time (only once)
and gives the exact commands under **Menu → Permissions info**. Until access is fixed, those
monitors still get software dimming.

## Keyboard

| Key | Action |
|-----|--------|
| Left / Right, nothing selected | Primary display darker / brighter by 2 points, from an odd value to the next even one (all displays while **Link brightness of all displays** is on) |
| Tab, Shift+Tab | Select the next / previous element |
| Arrow keys on a selected slider | Change it by 1 point |
| Page Up/Down, Home/End on a selected slider | Change it by 10, by up to 30 points |
| Esc | Unselect the element; close the menu or dialog |
| F5, Ctrl+R | Refresh the displays |
| Ctrl+Q | Quit |

The primary display is the one Windows calls primary (Settings → Display →
"Make this my main display"). On Linux and macOS, and on Windows if none is
marked, it is the built-in panel, otherwise the first display in the list.

## Command line

`luminance-rs --help` lists every option. Inside Flatpak, prefix commands with
`flatpak run cz.luminance_rs.Luminance_Rs` (shortened to `luminance` below).

```sh
luminance --cli                                  # interactive: pick a display, adjust it
luminance --list-displays --verbose              # also: -q, --listmonitors, --json
luminance --output DP-2 --brightness 30          # set; also +10 / -10
luminance --noninteractive --output eDP-1 --brightness -10 --contrast 70
luminance --brightness 10 --dryrun               # show what would change
luminance --set-brightness 1 -p 60               # original Luminance options
luminance --decrease-brightness -p 5             # all displays
```

- **Modes:** with no options the GUI starts. `--cli` runs a line-based
  terminal interface (works over ssh and with piped input). `--noninteractive`
  never prompts or opens the GUI, and fails when it is given nothing to do.
- **Displays** (`--output`, repeatable) can be a number from the list, a
  connector (`eDP-1`, `DP-2`) or the monitor name, case-insensitive. Without
  `--output` all displays change.
- **Values** are 0-100, with an optional `%`. `+N`/`-N` change the current
  value. Values outside 0-100, `nan`, unknown options, repeated options and
  conflicting combinations are rejected with exit status 2.
- **xrandr-style extras:** `--verbose`, `--dryrun`, `--current` (use the
  service's cached values instead of re-reading the hardware), `-v/--version` (also names the kind of package).
- The original options still work: `-l -g -s -i -d -p` and
  `--get/set/increase/decrease-contrast`.

Brightness values use the slider scale, so values below 25 dim in software.
Commands run in the background service, which is started through D-Bus
activation and stays alive while software dimming is active. If the service
can't be reached, the CLI controls the hardware directly (hardware percentages,
no software dimming). **Quit** (Ctrl+Q) restores normal brightness.

Example hotkeys:

```ini
# Hyprland
bind = , XF86MonBrightnessDown, exec, flatpak run cz.luminance_rs.Luminance_Rs -d -p 5
bind = , XF86MonBrightnessUp,   exec, flatpak run cz.luminance_rs.Luminance_Rs -i -p 5
```

## D-Bus

Bus name and interface `cz.luminance_rs.Luminance_Rs`, object
`/cz/luminance_rs/Luminance_Rs/Service`:
`GetMonitors() → s (JSON)`, `SetBrightness(s id, d value)`,
`SetBrightnessQuiet(s, d)`, `SetContrast(s, d)`, `Refresh()`, `Quit()`, and
the signals `ShowOSD(d, s)` and `ShowContrastOSD(d, s)`.

`GetMonitors` returns an array of objects with the keys `id`, `name`,
`brightness` (slider scale), `has_contrast`, `contrast` (`-1` when
unsupported), `connector` (`null` when unknown), `kind` (`backlight`, `ddc` or
`software`) and `software_dim` (1.0 = not dimmed).

The `Set*` methods take the `id` from `GetMonitors` (a string such as `"0"`)
and a value in percent: brightness on the slider scale (as `brightness`),
contrast in percent of the monitor's range. Values outside 0-100 are clamped; an unknown id, NaN or infinity is rejected with
`org.freedesktop.DBus.Error.InvalidArgs`. `SetBrightness` and `SetContrast`
also emit the OSD signal, `SetBrightnessQuiet` does not.

For example:

```sh
gdbus call --session --dest cz.luminance_rs.Luminance_Rs \
    --object-path /cz/luminance_rs/Luminance_Rs/Service \
    --method cz.luminance_rs.Luminance_Rs.SetBrightness "'0'" 40
```

## Development

```sh
cargo run       # needs the GLib development files
cargo test      # or: make test
cargo clippy --all-targets -- -D warnings
```

On Linux, building needs `pkg-config` plus the GLib development package (on
Debian/Ubuntu: `libglib2.0-dev`); Windows and macOS builds need neither. No Wayland, X11 or OpenGL development files
are needed: the window loads those libraries at run time. Cargo uses the crates in `vendor/` (see
`.cargo/config.toml`); run `make vendor` (or any `./build.py` target) after
changing dependencies.

Without those packages on the host, use the Debian image that `./build.py deb`
builds (`luminance-rs-build-deb`); the repository is mounted read-only and the
build goes to a Docker volume:

```sh
docker run --rm -v "$PWD:/src:ro" -v luminance-rs-target-dev:/target \
    -e CARGO_TARGET_DIR=/target -w /src luminance-rs-build-deb \
    cargo test --offline --locked
```

That image has no clippy; add it in the container with
`rustup component add clippy` before running `cargo clippy`. The Windows code
(`#[cfg(windows)]`) can be type-checked the same way with
`luminance-rs-build-windows` and
`cargo clippy --offline --locked --target x86_64-pc-windows-gnullvm`. The
macOS code type-checks on any host without extra tools:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo clippy --offline --locked --all-targets --target aarch64-apple-darwin -- -D warnings
```

The Android core is tested with `cargo test` in `android/rust`.

The unit tests cover option parsing, JSON, the Wayland wire format, EDID and
the brightness/dimming arithmetic. Anything that talks to hardware, the
compositor or D-Bus is not covered and has to be tried on a real session.

Settings are stored in `~/.config/luminance-rs/settings.ini`. Inside Flatpak
that is `~/.var/app/cz.luminance_rs.Luminance_Rs/config/luminance-rs/`, and
on Windows `%LOCALAPPDATA%\luminance-rs\settings.ini`, on macOS
`~/Library/Application Support/luminance-rs/settings.ini`. Invalid values there
fall back to the defaults, and `dim-floor` is limited to 0.05-0.50. `theme`
is `light` (default) or `dark`; `hide-internal-if-lid-closed` and
`contrast-hidden` are on by default. `ddc-notice-shown=false` brings the notice
about external monitors back once.

## License

GNU General Public License, version 3 or later (GPL-3.0-or-later). Icons are
from the original Luminance project.
