//! Which package this program came in, for the About dialog and `--version`.
//! Every packaging script sets `LUMINANCE_PACKAGE` while it compiles.

use crate::config::{APP_ID, TECHNICAL_NAME};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Package {
    /// The format, e.g. "Debian package (apt, .deb)".
    pub kind: &'static str,
    /// The name the package manager (or the file) has.
    pub name: String,
}

impl std::fmt::Display for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind, self.name)
    }
}

/// `built` is `LUMINANCE_PACKAGE`; `file` the name of the AppImage or the
/// executable; `installed` whether the Windows installer put it there (the
/// installer and the portable .exe contain the same program).
fn describe(built: Option<&str>, file: Option<String>, installed: bool) -> Package {
    let technical = || TECHNICAL_NAME.to_string();
    let (kind, name) = match built {
        Some("deb") => ("Debian package (apt, .deb)", technical()),
        Some("arch") => ("Arch Linux package (pacman, .pkg.tar.zst)", technical()),
        Some("appimage") => ("AppImage", file.unwrap_or_else(technical)),
        Some("flatpak") => ("Flatpak", APP_ID.to_string()),
        Some("windows") if installed => ("Windows installer (setup .exe)", technical()),
        Some("windows") => ("Windows portable .exe", file.unwrap_or_else(technical)),
        Some("macos") => ("macOS installer (.pkg)", APP_ID.to_string()),
        _ => ("Built from source, not packaged", technical()),
    };
    Package { kind, name }
}

pub fn current() -> Package {
    let built = option_env!("LUMINANCE_PACKAGE");
    let exe = std::env::current_exe().ok();
    let path = if built == Some("appimage") {
        std::env::var_os("APPIMAGE").map(std::path::PathBuf::from)
    } else {
        exe.clone()
    };
    let file = path.and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    // <install folder>/bin/luminance-rs.exe, next to <install folder>/package.txt.
    let installed = exe.and_then(|p| Some(p.parent()?.parent()?.join("package.txt").is_file())).unwrap_or(false);
    describe(built, file, installed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_package_has_a_format_and_a_name() {
        let text = |built, file: Option<&str>, installed| {
            describe(built, file.map(String::from), installed).to_string()
        };
        assert_eq!(text(Some("deb"), Some("x"), false), "Debian package (apt, .deb): luminance-rs");
        assert_eq!(text(Some("arch"), None, false), "Arch Linux package (pacman, .pkg.tar.zst): luminance-rs");
        assert_eq!(text(Some("appimage"), Some("L.AppImage"), false), "AppImage: L.AppImage");
        assert_eq!(text(Some("appimage"), None, false), "AppImage: luminance-rs");
        assert_eq!(text(Some("flatpak"), None, false), "Flatpak: cz.luminance_rs.Luminance_Rs");
        assert_eq!(text(Some("windows"), Some("a.exe"), true), "Windows installer (setup .exe): luminance-rs");
        assert_eq!(text(Some("windows"), Some("a.exe"), false), "Windows portable .exe: a.exe");
        assert_eq!(text(Some("macos"), None, false), "macOS installer (.pkg): cz.luminance_rs.Luminance_Rs");
        assert_eq!(text(None, Some("x"), false), "Built from source, not packaged: luminance-rs");
    }
}
