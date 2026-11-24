#!/usr/bin/env python3
"""Checks (and installs) the tools needed to build Luminance Rust (luminance-rs), then builds
the release packages into dist/:

  dist/luminance-rs-<version>-setup.exe                Windows installer (Inno Setup)
  dist/luminance-rs-<version>-portable.exe             Windows, single executable, no install
  dist/windows/luminance.iss                           Inno Setup script
  dist/luminance-rs_<version>_amd64.deb                Debian 13+ / Ubuntu 25.04+
  dist/luminance-rs-<version>-1-x86_64.pkg.tar.zst     Arch Linux package (pacman -U)
  dist/luminance-rs-<version>-x86_64.flatpak           Flatpak bundle
  dist/luminance-rs-<version>-x86_64.AppImage          Linux AppImage
  dist/luminance-rs-<version>.apk                      Android app
  dist/macos/luminance-rs-<version>.pkg                macOS installer (on a Mac only)
  dist/macos/Luminance Rust.app                        the macOS app itself

build-arm adds the same for 64-bit ARM (aarch64):

  dist/luminance-rs-<version>-arm64-setup.exe
  dist/luminance-rs-<version>-arm64-portable.exe
  dist/windows-arm64/luminance.iss
  dist/luminance-rs-<version>-aarch64.flatpak
  dist/luminance-rs-<version>-aarch64.AppImage

Usage: ./build.py [help|-h|--help] [options] [all|--all|exe|deb|arch|flatpak|appimage|apk|macos|build-arm|native]...
                                                                   (default: all)

  all            exe, deb, arch, appimage, flatpak and apk; on Windows the
                 same without flatpak; on a Mac: macos
  build-arm      ARM64 builds of exe (installer and portable), flatpak and
                 appimage; not part of "all" (on Windows without flatpak)
  native         cargo build --release on this machine (target/release/luminance-rs);
                 not part of "all"
  --check        only check the tools, build nothing
  --yes, -y      install missing tools without asking
  --no-install   never install anything; fail if a tool is missing

Tools per target:
  vendoring      cargo (or Docker)
  exe, deb, arch, appimage, apk
                 Docker (the build images are made on first use and cached;
                 the Android image downloads the Android SDK and NDK)
  flatpak        flatpak, the Flathub remote and org.flatpak.Builder (the
                 freedesktop.org 26.08 SDK and its Rust extension are
                 installed by the build); Linux only, on Windows use WSL
  build-arm      as above, plus ARM64 emulation (qemu binfmt) for the
                 flatpak and AppImage: registered with
                 `docker run --privileged --rm tonistiigi/binfmt --install arm64`
                 (after asking); it lasts until the next reboot
  macos          a Mac with Xcode command line tools and Rust (rustup); both
                 aarch64-apple-darwin and x86_64-apple-darwin are built into
                 one universal app; rsvg-convert (brew install librsvg) for a
                 sharp icon, optional
  native         Rust (rustup) >= the rust-version in Cargo.toml, a C linker,
                 pkg-config and the GLib development files (Linux); the
                 Visual Studio C++ build tools (Windows)

On Linux system packages are installed with sudo through apt, dnf, pacman or
zypper and Rust through rustup; on Windows (run "python build.py") everything
comes from winget, and the Docker targets need Docker Desktop. Environment: DOCKER (docker command, default "docker"),
FLATPAK_WORK (flatpak-builder work directory).
"""

import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
APP_ID = "cz.luminance_rs.Luminance_Rs"
DIST = ROOT / "dist"
TARGETS = ("all", "exe", "windows", "deb", "arch", "flatpak", "appimage", "apk", "android", "macos",
           "build-arm", "native")
APP_NAME = "Luminance Rust"
IS_MAC = sys.platform == "darwin"
IS_WINDOWS = sys.platform == "win32"
NATIVE_OUTPUT = "target/release/luminance-rs" + (".exe" if IS_WINDOWS else "")
SEMVER = re.compile(
    r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    r"(-((0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(\.(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*))?"
    r"(\+([0-9a-zA-Z-]+(\.[0-9a-zA-Z-]+)*))?$"
)

# Distribution package names: tool -> package manager -> package(s).
PACKAGES = {
    "cc": {"apt": ["build-essential"], "dnf": ["gcc"], "pacman": ["base-devel"], "zypper": ["gcc"]},
    "pkg-config": {"apt": ["pkg-config"], "dnf": ["pkgconf-pkg-config"], "pacman": ["pkgconf"], "zypper": ["pkg-config"]},
    "glib": {"apt": ["libglib2.0-dev"], "dnf": ["glib2-devel"], "pacman": ["glib2"], "zypper": ["glib2-devel"]},
    "curl": {"apt": ["curl", "ca-certificates"], "dnf": ["curl"], "pacman": ["curl"], "zypper": ["curl"]},
    "docker": {"apt": ["docker.io"], "dnf": ["moby-engine"], "pacman": ["docker"], "zypper": ["docker"]},
    "flatpak": {"apt": ["flatpak"], "dnf": ["flatpak"], "pacman": ["flatpak"], "zypper": ["flatpak"]},
}
# On Windows: winget package IDs, with extra arguments.
WINGET = {
    "cc": ["Microsoft.VisualStudio.2022.BuildTools", "--override",
           "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"],
    "rustup": ["Rustlang.Rustup"],
    "docker": ["Docker.DockerDesktop"],
}
INSTALL = {
    "apt": ["apt-get", "install", "-y"],
    "dnf": ["dnf", "install", "-y"],
    "pacman": ["pacman", "-S", "--needed", "--noconfirm"],
    "zypper": ["zypper", "--non-interactive", "install"],
}


class BuildError(Exception):
    pass


def log(msg):
    bold, plain = ("\033[1m", "\033[0m") if sys.stdout.isatty() and not IS_WINDOWS else ("", "")
    print(f"\n{bold}==> {msg}{plain}", flush=True)


def note(msg):
    print(f"    {msg}", flush=True)


def run(cmd, **kw):
    """Runs a command (list), echoing it; raises BuildError on failure."""
    print("    $ " + " ".join(shlex.quote(str(c)) for c in cmd), flush=True)
    try:
        return subprocess.run([str(c) for c in cmd], check=True, **kw)
    except FileNotFoundError:
        raise BuildError(f"{cmd[0]}: command not found")
    except subprocess.CalledProcessError as e:
        raise BuildError(f"command failed with exit status {e.returncode}: {cmd[0]}")


def quiet(cmd):
    """True if the command runs and succeeds; output is discarded."""
    try:
        return subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0
    except OSError:
        return False


def owner():
    """uid:gid that files made in containers are handed to; None on Windows,
    where Docker Desktop maps them to the user."""
    return None if IS_WINDOWS else f"{os.getuid()}:{os.getgid()}"


def is_root():
    return not IS_WINDOWS and os.geteuid() == 0


def program_files(*parts):
    """Existing paths below the Program Files folders."""
    roots = [os.environ.get(v) for v in ("ProgramFiles", "ProgramFiles(x86)")]
    paths = [Path(r).joinpath(*parts) for r in roots if r]
    return [p for p in paths if p.exists()]


def add_to_path(directory):
    os.environ["PATH"] = f"{directory}{os.pathsep}{os.environ['PATH']}"


def cargo_field(name):
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(rf'^{name} = "(.*)"', text, re.MULTILINE)
    return m.group(1) if m else None


def version_tuple(v):
    return tuple(int(x) for x in re.findall(r"\d+", v)[:3])


class Tools:
    """Checks tools and installs the missing ones (after asking)."""

    def __init__(self, mode):
        self.mode = mode  # "ask", "yes" or "never"
        managers = ["winget"] if IS_WINDOWS else INSTALL
        self.pm = next((pm for pm in managers if shutil.which("apt-get" if pm == "apt" else pm)), None)
        self.docker = shlex.split(os.environ.get("DOCKER", "docker"), posix=not IS_WINDOWS)
        self.missing = []

    def confirm(self, what):
        if self.mode == "never":
            return False
        if self.mode == "yes":
            return True
        if not sys.stdin.isatty():
            note(f"not installing {what}: no terminal to ask (use --yes)")
            return False
        answer = input(f"    Install {what}? [Y/n] ").strip().lower()
        return answer in ("", "y", "yes")

    def sudo(self, cmd):
        if is_root():
            return cmd
        if not shutil.which("sudo"):
            raise BuildError("sudo is needed to install system packages")
        return ["sudo"] + cmd

    def install_packages(self, tool):
        """Installs a tool's distribution packages. Returns False if declined or impossible."""
        if not self.pm:
            known = "winget" if IS_WINDOWS else "apt, dnf, pacman, zypper"
            note(f"no supported package manager ({known}): install {tool} yourself")
            return False
        if IS_WINDOWS:
            package, *extra = WINGET[tool]
            if not self.confirm(f"{package} (winget)"):
                return False
            run(["winget", "install", "--exact", "--id", package, "--accept-package-agreements",
                 "--accept-source-agreements"] + extra)
            return True
        packages = PACKAGES[tool][self.pm]
        if not self.confirm(f"{' '.join(packages)} ({self.pm})"):
            return False
        if self.pm == "apt":
            run(self.sudo(["apt-get", "update"]))
        run(self.sudo(INSTALL[self.pm] + packages))
        return True

    def require(self, name, ok, install, hint):
        """ok() checks, install() tries to fix (returns bool), hint is shown on failure."""
        if ok():
            note(f"ok       {name}")
            return True
        note(f"missing  {name}")
        if install and install() and ok():
            note(f"ok       {name} (installed)")
            return True
        self.missing.append(f"{name}: {hint}")
        return False

    # --- individual tools ---------------------------------------------------

    def cargo(self):
        cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "bin"
        if shutil.which("cargo") is None and (cargo_home / ("cargo.exe" if IS_WINDOWS else "cargo")).exists():
            add_to_path(cargo_home)
        need = cargo_field("rust-version") or "0"

        def version():
            try:
                out = subprocess.run(["cargo", "--version"], capture_output=True, text=True).stdout
            except FileNotFoundError:
                return None
            m = re.search(r"(\d+\.\d+(\.\d+)?)", out)
            return m.group(1) if m else None

        def ok():
            v = version()
            return v is not None and version_tuple(v) >= version_tuple(need)

        def install():
            if shutil.which("rustup"):
                if not self.confirm(f"the stable Rust toolchain (rustup update, need >= {need})"):
                    return False
                run(["rustup", "update", "stable"])
                run(["rustup", "default", "stable"])
                return True
            if IS_WINDOWS:
                if not self.install_packages("rustup"):
                    return False
                # The new PATH only reaches programs started later.
                add_to_path(cargo_home)
                run(["rustup", "default", "stable"])
                return True
            if not shutil.which("curl") and not self.install_packages("curl"):
                return False
            if not self.confirm("Rust with rustup (https://rustup.rs, into ~/.cargo)"):
                return False
            script = subprocess.run(
                ["curl", "--proto", "=https", "--tlsv1.2", "-sSf", "https://sh.rustup.rs"],
                capture_output=True, check=True,
            ).stdout
            subprocess.run(["sh", "-s", "--", "-y", "--profile", "minimal"], input=script, check=True)
            add_to_path(cargo_home)
            return True

        return self.require(f"cargo >= {need}", ok, install, "install Rust from https://rustup.rs")

    def native(self):
        self.cargo()
        if IS_WINDOWS:
            self.require("Visual Studio C++ build tools", self.msvc_or_mingw,
                         lambda: self.install_packages("cc"),
                         "winget install Microsoft.VisualStudio.2022.BuildTools (workload Desktop development with C++)")
            return
        self.require("C compiler / linker (cc)", lambda: shutil.which("cc") is not None,
                     lambda: self.install_packages("cc"), "install gcc or clang")
        self.require("pkg-config", lambda: shutil.which("pkg-config") is not None,
                     lambda: self.install_packages("pkg-config"), "install pkg-config")
        self.require("GLib/GIO development files (glib-2.0 >= 2.56)",
                     lambda: quiet(["pkg-config", "--exists", "glib-2.0 >= 2.56", "gio-2.0"]),
                     lambda: self.install_packages("glib"), "install your distribution's GLib -dev/-devel package")

    @staticmethod
    def msvc_or_mingw():
        """A linker for Rust's default toolchain on Windows."""
        try:
            host = subprocess.run(["rustc", "-vV"], capture_output=True, text=True).stdout
        except OSError:
            host = ""
        if "windows-gnu" in host:
            return shutil.which("gcc") is not None or shutil.which("clang") is not None
        for vswhere in program_files("Microsoft Visual Studio", "Installer", "vswhere.exe"):
            found = subprocess.run(
                [str(vswhere), "-products", "*", "-property", "installationPath",
                 "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64"], capture_output=True, text=True)
            if found.stdout.strip():
                return True
        return shutil.which("link") is not None and shutil.which("cl") is not None

    def docker_desktop(self):
        """Windows: installs and starts Docker Desktop, which has the daemon."""
        def found():
            for folder in program_files("Docker", "Docker", "resources", "bin"):
                if shutil.which(self.docker[0]) is None:
                    add_to_path(folder)
            return shutil.which(self.docker[0]) is not None

        if not self.require("docker", found, lambda: self.install_packages("docker"),
                            "install Docker Desktop (https://docs.docker.com/desktop/setup/install/windows-install/)"):
            return False
        # The images are Linux ones; the daemon can also be set to Windows containers.
        ready = lambda: quiet(self.docker + ["info"])  # noqa: E731
        app = program_files("Docker", "Docker", "Docker Desktop.exe")
        if not ready() and app and self.confirm("(start) Docker Desktop"):
            subprocess.Popen([str(app[0])])
            note("waiting for Docker Desktop to start (up to 3 minutes)")
            deadline = time.monotonic() + 180
            while not ready() and time.monotonic() < deadline:
                time.sleep(3)
        if not ready():
            self.missing.append("docker daemon: start Docker Desktop, accept its terms, and run build.py again")
            return False
        note("ok       docker daemon")
        kind = subprocess.run(self.docker + ["info", "--format", "{{.OSType}}"], capture_output=True, text=True)
        if kind.stdout.strip() not in ("", "linux"):
            self.missing.append("docker: switch Docker Desktop to Linux containers (menu of its tray icon)")
            return False
        return True

    def docker_usable(self):
        if IS_WINDOWS:
            return self.docker_desktop()
        if not shutil.which(self.docker[0]):
            def install():
                if not self.install_packages("docker"):
                    return False
                if shutil.which("systemctl"):
                    run(self.sudo(["systemctl", "enable", "--now", "docker"]))
                return True
            if not self.require("docker", lambda: shutil.which(self.docker[0]) is not None, install,
                                "install Docker (https://docs.docker.com/engine/install/)"):
                return False
        if quiet(self.docker + ["info"]):
            note("ok       docker daemon")
            return True
        # Daemon not running, or no permission on its socket.
        if shutil.which("systemctl") and not quiet(["systemctl", "is-active", "--quiet", "docker"]):
            if self.confirm("(start) the Docker service: systemctl enable --now docker"):
                run(self.sudo(["systemctl", "enable", "--now", "docker"]))
                if quiet(self.docker + ["info"]):
                    note("ok       docker daemon (started)")
                    return True
        if not is_root() and shutil.which("sudo"):
            user = os.environ.get("USER", "")
            if user and self.confirm(f"access to Docker for {user}: usermod -aG docker {user} "
                                     "(takes effect after logging in again; this run uses sudo docker)"):
                run(self.sudo(["usermod", "-aG", "docker", user]))
                self.docker = ["sudo"] + self.docker
                if quiet(self.docker + ["info"]):
                    note("ok       docker daemon (through sudo for this run)")
                    return True
        self.missing.append("docker daemon: cannot talk to it (is the service running, is your user in the docker group?)")
        return False

    def flatpak(self):
        if IS_WINDOWS or IS_MAC:
            self.missing.append("flatpak: Flatpaks can only be built on Linux (on Windows: in WSL)")
            return
        if not self.require("flatpak", lambda: shutil.which("flatpak") is not None,
                            lambda: self.install_packages("flatpak"), "install flatpak"):
            return
        flathub = lambda: "flathub" in subprocess.run(  # noqa: E731
            ["flatpak", "remotes", "--user", "--columns=name"], capture_output=True, text=True).stdout.split()

        def add_flathub():
            if not self.confirm("the Flathub remote for your user"):
                return False
            run(["flatpak", "remote-add", "--user", "--if-not-exists", "flathub",
                 "https://dl.flathub.org/repo/flathub.flatpakrepo"])
            return True

        self.require("Flathub remote (user)", flathub, add_flathub,
                     "flatpak remote-add --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo")

        def builder_ok():
            return quiet(["flatpak", "info", "org.flatpak.Builder"]) or shutil.which("flatpak-builder") is not None

        def install_builder():
            if not self.confirm("org.flatpak.Builder from Flathub (user)"):
                return False
            run(["flatpak", "install", "--user", "-y", "--noninteractive", "flathub", "org.flatpak.Builder"])
            return True

        self.require("org.flatpak.Builder or flatpak-builder", builder_ok, install_builder,
                     "flatpak install --user flathub org.flatpak.Builder")

    def arm_emulation(self):
        """qemu binfmt for arm64, so that ARM64 containers and the Flatpak SDK run."""
        def ok():
            return quiet(self.docker + ["run", "--rm", "--platform", "linux/arm64", "alpine:latest", "true"])

        def install():
            if not self.confirm("ARM64 emulation (docker run --privileged --rm tonistiigi/binfmt --install arm64;"
                                " lasts until reboot)"):
                return False
            run(self.docker + ["run", "--privileged", "--rm", "tonistiigi/binfmt", "--install", "arm64"])
            return True

        self.require("ARM64 emulation (qemu binfmt)", ok, install,
                     "docker run --privileged --rm tonistiigi/binfmt --install arm64")

    def macos(self):
        if not IS_MAC:
            self.missing.append("macos: the macOS app can only be built on a Mac (see .github/workflows/macos.yml)")
            return
        self.cargo()
        for tool in ("pkgbuild", "productbuild", "lipo", "codesign", "iconutil"):
            self.require(tool, lambda t=tool: shutil.which(t) is not None, None,
                         "install the Xcode command line tools: xcode-select --install")
        if shutil.which("rustup"):
            def installed(target):
                out = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True)
                return target in out.stdout.split()

            def add(target):
                if not self.confirm(f"the Rust target {target} (rustup target add)"):
                    return False
                run(["rustup", "target", "add", target])
                return True

            for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
                self.require(f"Rust target {target}", lambda t=target: installed(t), lambda t=target: add(t),
                             f"rustup target add {target}")

    def report(self):
        if self.missing:
            raise BuildError("missing tools:\n  - " + "\n  - ".join(self.missing))


class Builder:
    def __init__(self, tools, version):
        self.tools = tools
        self.version = version

    @property
    def docker(self):
        return self.tools.docker

    def image(self, name, dockerfile, context, platform=None):
        log(f"Docker image {name}" + (f" ({platform})" if platform else ""))
        cmd = self.docker + ["build", "-t", name, "-f", ROOT / dockerfile]
        if platform:
            cmd += ["--platform", platform]
        run(cmd + [ROOT / context])

    def in_docker(self, img, out, script, src_mode="ro", env=None, platform=None, volume=None):
        """Runs a shell command in a container: the repository at /src, `out`
        at /out and a cached cargo target directory at /target. Output files
        are handed back to the calling user."""
        out.mkdir(parents=True, exist_ok=True)
        cmd = self.docker + ["run", "--rm"]
        if platform:
            cmd += ["--platform", platform]
        for key, value in (env or {}).items():
            cmd += ["-e", f"{key}={value}"]
        run(cmd + [
            "-v", f"{ROOT}:/src:{src_mode}",
            "-v", f"{out}:/out",
            "-v", f"{volume or 'luminance-rs-target-' + img}:/target",
            "-e", "CARGO_HOME=/target/cargo-home",
            "-e", f"VERSION={self.version}",
            img, "sh", "-c", script + self.hand_over("/out", "-R"),
        ])

    @staticmethod
    def hand_over(paths, *options):
        """Shell command that gives files made in a container to the user."""
        if not owner():
            return ""
        return f" && {{ chown {' '.join(options)} {owner()} {paths} 2>/dev/null || true; }}"

    def vendor(self):
        """All crates come from vendor/ (see .cargo/config.toml), so the builds
        themselves need no network. Re-vendors when Cargo.lock changed."""
        stamp = ROOT / "vendor" / ".stamp"
        if stamp.exists() and stamp.stat().st_mtime > (ROOT / "Cargo.lock").stat().st_mtime:
            return
        log("Vendoring crates")
        config = ROOT / ".cargo" / "config.toml"
        config.parent.mkdir(exist_ok=True)
        if shutil.which("cargo"):
            # Truncating the config first turns off the vendored source replacement.
            config.write_text("")
            with open(config, "w") as f:
                run(["cargo", "vendor", "--locked", "--versioned-dirs", "vendor"], cwd=ROOT, stdout=f)
        else:
            self.image("luminance-rs-build-deb", "packaging/deb/Dockerfile", "packaging/deb")
            self.in_docker("luminance-rs-build-deb", ROOT / "target" / "vendor-log",
                           "cd /src && cargo vendor --locked --versioned-dirs vendor > .cargo/config.toml"
                           + self.hand_over("vendor .cargo", "-R"), src_mode="rw")
        # Re-created rather than touched: some network mounts refuse utime().
        stamp.unlink(missing_ok=True)
        stamp.write_text("")

    # --- Windows ---------------------------------------------------------------

    def windows(self, arch):
        """Installer and portable single-file executable for x86_64 or aarch64."""
        script_dir = DIST / ("windows" if arch == "x86_64" else "windows-arm64")
        suffix = "" if arch == "x86_64" else "-arm64"
        DIST.mkdir(exist_ok=True)
        self.image("luminance-rs-build-windows", "packaging/windows/Dockerfile", "packaging/windows")
        log(f"Windows build ({arch})")
        setup = f"luminance-rs-{self.version}{suffix}-setup.exe"
        portable = f"luminance-rs-{self.version}{suffix}-portable.exe"
        with tempfile.TemporaryDirectory(prefix="windows-", dir=DIST) as temp_dir:
            out = Path(temp_dir)
            self.in_docker("luminance-rs-build-windows", out, "sh /src/packaging/windows/build-windows.sh",
                           env={"ARCH": arch})
            self.image("luminance-rs-iscc", "packaging/windows/iscc.Dockerfile", "packaging/windows")
            log(f"Windows installer ({arch}, Inno Setup)")
            run(self.docker + [
                "run", "--rm", "-e", "XDG_RUNTIME_DIR=/tmp", "-v", f"{out}:/out", "luminance-rs-iscc",
                "sh", "-c", "cd /out && wine 'C:\\InnoSetup\\ISCC.exe' /Q luminance.iss"
                + self.hand_over(setup),
            ])
            script_dir.mkdir(exist_ok=True)
            shutil.copy2(out / "luminance.iss", script_dir / "luminance.iss")
            shutil.copy2(out / setup, DIST / setup)
            shutil.copy2(out / portable, DIST / portable)
        print(f"dist/{setup}\ndist/{portable}")

    def exe(self):
        self.windows("x86_64")

    # --- Linux -----------------------------------------------------------------

    def deb(self):
        self.image("luminance-rs-build-deb", "packaging/deb/Dockerfile", "packaging/deb")
        log("Debian package")
        self.in_docker("luminance-rs-build-deb", DIST, "sh /src/packaging/deb/build-deb.sh")

    def arch(self):
        self.image("luminance-rs-build-arch", "packaging/arch/Dockerfile", "packaging/arch")
        log("Arch Linux package")
        self.in_docker("luminance-rs-build-arch", DIST, "sh /src/packaging/arch/build-arch.sh")

    def appimage(self, arch="x86_64"):
        platform = None if arch == "x86_64" else "linux/arm64"
        image = "luminance-rs-build-appimage" + ("" if arch == "x86_64" else "-arm64")
        self.image(image, "packaging/appimage/Dockerfile", "packaging/appimage", platform=platform)
        log(f"Linux AppImage ({arch})")
        self.in_docker(image, DIST, "sh /src/packaging/appimage/build-appimage.sh", platform=platform)

    def flatpak(self, arch="x86_64"):
        if quiet(["flatpak", "info", "org.flatpak.Builder"]):
            builder = ["flatpak", "run", "org.flatpak.Builder"]
        else:
            builder = ["flatpak-builder"]
        # flatpak-builder's OSTree cache needs a local file system (hard links,
        # xattrs), so it is kept outside the source tree, which may be a network
        # mount. FLATPAK_WORK overrides the location.
        cache = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache"))
        work = Path(os.environ.get("FLATPAK_WORK", cache / "luminance-rs" / "flatpak"))
        if arch != "x86_64":
            work = work / arch
        work.mkdir(parents=True, exist_ok=True)
        log(f"Flatpak ({arch}, work directory {work})")
        # Build from a copy on the local disk: flatpak-builder opens sources
        # with flags that network file systems (sshfs, some NFS/SMB setups)
        # refuse ("Operation not permitted").
        src = work / "src"
        if src.exists():
            shutil.rmtree(src)
        skip = {".git", "target", "target-sdk", ".flatpak-builder", "build-dir", "tmp", "dist",
                "repo", "android", ".mnm"}
        shutil.copytree(ROOT, src, copy_function=shutil.copyfile, ignore=lambda d, names: [
            n for n in names if n == "plan.txt" or (Path(d) == ROOT and n in skip)])
        # --disable-rofiles-fuse: rofiles-fuse needs a working FUSE setup
        # ("fusermount: file descriptor 4 is not a socket" in containers, VMs
        # and on some hosts); without it the build only copies a bit more.
        run(builder + [
            "--user", "--install-deps-from=flathub", "--force-clean", "--disable-rofiles-fuse",
            f"--arch={arch}",
            f"--state-dir={work / 'state'}", f"--repo={work / 'repo'}",
            work / "build-dir", src / "flatpak" / f"{APP_ID}.yml",
        ], cwd=src)
        DIST.mkdir(exist_ok=True)
        bundle = DIST / f"luminance-rs-{self.version}-{arch}.flatpak"
        run(["flatpak", "build-bundle", f"--arch={arch}", work / "repo", bundle, APP_ID])
        print(f"dist/{bundle.name}")

    # --- Android ---------------------------------------------------------------

    def apk(self):
        self.image("luminance-rs-build-android", "android/docker/Dockerfile", "android/docker")
        log("Android app (APK)")
        # The Gradle and Rust caches live in the volume; the project is copied
        # into the container because Gradle writes next to its sources.
        self.in_docker("luminance-rs-build-android", DIST, "sh /src/android/docker/build-apk.sh")

    # --- macOS -----------------------------------------------------------------

    def macos(self):
        out = DIST / "macos"
        out.mkdir(parents=True, exist_ok=True)
        log("macOS build (universal: arm64 + x86_64)")
        # src/package.rs shows it in About.
        env = dict(os.environ, LUMINANCE_PACKAGE="macos")
        binaries = []
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            run(["cargo", "build", "--release", "--locked", "--offline", "--target", target], cwd=ROOT, env=env)
            binaries.append(ROOT / "target" / target / "release" / "luminance-rs")
        universal = ROOT / "target" / "luminance-rs-universal"
        run(["lipo", "-create", "-output", universal] + binaries)
        app = make_macos_app(out, universal, self.version)
        # Ad-hoc signature: Apple silicon refuses to run unsigned code, and
        # lipo invalidates the linker's signature.
        run(["codesign", "--force", "--deep", "--sign", "-", app])
        pkg = out / f"luminance-rs-{self.version}.pkg"
        make_macos_pkg(app, pkg, self.version)
        print(f"dist/macos/{app.name}\ndist/macos/{pkg.name}")

    # --- ARM64 ---------------------------------------------------------------------

    def build_arm(self):
        self.windows("aarch64")
        self.appimage("aarch64")
        if not IS_WINDOWS:
            self.flatpak("aarch64")

    def native(self):
        log("Native build")
        run(["cargo", "build", "--release", "--locked", "--offline"], cwd=ROOT)
        print(NATIVE_OUTPUT)


# --- macOS app bundle and installer -----------------------------------------------

MACOS_MIN = "11.0"


def numeric_version(version):
    """MAJOR.MINOR.PATCH of a semantic version."""
    return re.sub(r"[-+].*", "", version)


def macos_info_plist(version):
    """Info.plist of "Luminance Rust.app" (a dict, written with plistlib)."""
    return {
        "CFBundleName": APP_NAME,
        "CFBundleDisplayName": APP_NAME,
        "CFBundleIdentifier": APP_ID,
        "CFBundleExecutable": "luminance-rs",
        "CFBundleIconFile": "Luminance",
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleShortVersionString": numeric_version(version),
        "CFBundleVersion": version,
        "CFBundleGetInfoString": f"{APP_NAME} {version}, GPL-3.0-or-later",
        "NSHumanReadableCopyright": "Luminance Rust contributors, GNU General Public License, version 3 or later",
        "LSApplicationCategoryType": "public.app-category.utilities",
        "LSMinimumSystemVersion": MACOS_MIN,
        "NSHighResolutionCapable": True,
        "NSSupportsAutomaticGraphicsSwitching": True,
    }


def png_rgba(width, height, rgba):
    """A PNG file of raw RGBA pixels (no image library needed)."""
    import struct
    import zlib

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    rows = b"".join(b"\0" + rgba[y * width * 4:(y + 1) * width * 4] for y in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def icns(pngs):
    """An .icns file from {size: png bytes}; sizes 16..1024 (PNG entries)."""
    import struct
    types = {16: b"icp4", 32: b"icp5", 64: b"icp6", 128: b"ic07", 256: b"ic08", 512: b"ic09", 1024: b"ic10"}
    body = b"".join(types[size] + struct.pack(">I", len(png) + 8) + png for size, png in sorted(pngs.items()))
    return b"icns" + struct.pack(">I", len(body) + 8) + body


def macos_icon_pngs():
    """The app icon as PNGs: rendered from the SVG with rsvg-convert when it
    is installed, else the bundled 128 px raster."""
    svg = ROOT / "data" / "icons" / f"{APP_ID}.svg"
    if shutil.which("rsvg-convert"):
        return {size: subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), svg],
                                     capture_output=True, check=True).stdout
                for size in (16, 32, 64, 128, 256, 512, 1024)}
    raw = (ROOT / "data" / "icons" / f"{APP_ID}-128.rgba").read_bytes()
    return {128: png_rgba(128, 128, raw)}


def make_macos_app(out, binary, version):
    """Assembles "dist/macos/Luminance Rust.app" around `binary`."""
    import plistlib
    app = out / f"{APP_NAME}.app"
    shutil.rmtree(app, ignore_errors=True)
    (app / "Contents" / "MacOS").mkdir(parents=True)
    (app / "Contents" / "Resources").mkdir(parents=True)
    shutil.copy2(binary, app / "Contents" / "MacOS" / "luminance-rs")
    os.chmod(app / "Contents" / "MacOS" / "luminance-rs", 0o755)
    with open(app / "Contents" / "Info.plist", "wb") as f:
        plistlib.dump(macos_info_plist(version), f)
    (app / "Contents" / "PkgInfo").write_text("APPL????")
    (app / "Contents" / "Resources" / "Luminance.icns").write_bytes(icns(macos_icon_pngs()))
    shutil.copy2(ROOT / "LICENSE", app / "Contents" / "Resources" / "LICENSE.txt")
    return app


def macos_distribution_xml(version):
    """productbuild distribution: title, license page and the app package."""
    return f"""<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
    <title>{APP_NAME} {version}</title>
    <license file="LICENSE.txt"/>
    <options customize="never" require-scripts="false" hostArchitectures="arm64,x86_64"/>
    <volume-check><allowed-os-versions><os-version min="{MACOS_MIN}"/></allowed-os-versions></volume-check>
    <pkg-ref id="{APP_ID}"/>
    <choices-outline><line choice="default"><line choice="{APP_ID}"/></line></choices-outline>
    <choice id="default"/>
    <choice id="{APP_ID}" visible="false"><pkg-ref id="{APP_ID}"/></choice>
    <pkg-ref id="{APP_ID}" version="{numeric_version(version)}" onConclusion="none">luminance-rs-app.pkg</pkg-ref>
</installer-gui-script>
"""


def make_macos_pkg(app, pkg, version):
    """Installer that puts "Luminance Rust.app" into /Applications (pkgbuild + productbuild)."""
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        root = tmp / "root"
        root.mkdir()
        shutil.copytree(app, root / app.name, symlinks=True)
        run(["pkgbuild", "--root", root, "--install-location", "/Applications", "--identifier", APP_ID,
             "--version", numeric_version(version), tmp / "luminance-rs-app.pkg"])
        resources = tmp / "resources"
        resources.mkdir()
        shutil.copy2(ROOT / "LICENSE", resources / "LICENSE.txt")
        (tmp / "distribution.xml").write_text(macos_distribution_xml(version))
        run(["productbuild", "--distribution", tmp / "distribution.xml", "--resources", resources,
             "--package-path", tmp, pkg])


def main(argv):
    targets, mode, check_only = [], "ask", False
    for a in argv:
        if a in ("help", "-h", "--help"):
            print(__doc__.strip())
            return 0
        elif a == "--check":
            check_only = True
        elif a in ("-y", "--yes"):
            mode = "yes"
        elif a == "--no-install":
            mode = "never"
        elif a == "--all":
            targets.append("all")
        elif a in TARGETS:
            targets.append({"windows": "exe", "android": "apk"}.get(a, a))
        else:
            raise BuildError(f"unknown argument '{a}' (expected {', '.join(TARGETS)}, --all, --check, --yes or --no-install)")
    targets = targets or ["all"]
    if "all" in targets:
        everything = ["macos"] if IS_MAC else ["exe", "deb", "arch", "appimage", "flatpak", "apk"]
        if IS_WINDOWS:
            everything.remove("flatpak")
            note("Flatpaks can only be built on Linux: leaving out flatpak (use WSL for it)")
        targets = [t for t in everything + targets if t != "all"]
    targets = list(dict.fromkeys(targets))

    # The version follows Semantic Versioning; Cargo.toml is the single source.
    version = cargo_field("version") or ""
    if not SEMVER.match(version):
        raise BuildError(f"version '{version}' in Cargo.toml is not a semantic version (https://semver.org/)")

    # Some build hosts have no (writable) home directory.
    home = os.environ.get("HOME", "")
    if not IS_WINDOWS and (not home or not os.access(home, os.W_OK)):
        os.environ["HOME"] = str(ROOT / "target" / "home")
        Path(os.environ["HOME"]).mkdir(parents=True, exist_ok=True)

    log(f"Checking tools for: {' '.join(targets)} ({APP_NAME} {version})")
    tools = Tools(mode)
    need_docker = any(t in ("exe", "deb", "arch", "appimage", "apk", "build-arm") for t in targets)
    if "native" in targets:
        tools.native()
    elif not need_docker and not shutil.which("cargo"):
        # Vendoring uses the host's cargo, or Docker when there is none; for a
        # Flatpak-only build installing Rust is lighter than Docker.
        tools.cargo()
    if "macos" in targets:
        tools.macos()
    if need_docker:
        tools.docker_usable()
    if "flatpak" in targets or ("build-arm" in targets and not IS_WINDOWS):
        tools.flatpak()
    if "build-arm" in targets:
        tools.arm_emulation()
    tools.report()
    if check_only:
        log("All tools are present")
        return 0

    builder = Builder(tools, version)
    builder.vendor()
    for t in targets:
        getattr(builder, t.replace("-", "_"))()

    found = sorted(
        str(p.relative_to(ROOT))
        for p in [q for d in (DIST, DIST / "windows", DIST / "windows-arm64", DIST / "macos") for q in d.glob("*")]
        if p.is_file() and (p.suffix in (".exe", ".deb", ".flatpak", ".AppImage", ".apk", ".pkg")
                            or p.name.endswith(".pkg.tar.zst"))
    ) if DIST.exists() else []
    log("Done: " + " ".join(found + ([NATIVE_OUTPUT] if "native" in targets else [])))
    return 0


if __name__ == "__main__":
    os.chdir(ROOT)
    try:
        sys.exit(main(sys.argv[1:]))
    except BuildError as e:
        print(f"build.py: {e}", file=sys.stderr)
        sys.exit(1)
    except KeyboardInterrupt:
        sys.exit(130)
