pub const APP_ID: &str = "cz.luminance_rs.Luminance_Rs";
pub const APP_NAME: &str = "Luminance Rust";
/// Name of the executable and of the packages.
pub const TECHNICAL_NAME: &str = "luminance-rs";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DESCRIPTION: &str = env!("CARGO_PKG_DESCRIPTION");

/// D-Bus object path of the service interface, derived from the app id.
#[cfg(target_os = "linux")]
pub fn object_path() -> String {
    format!("/{}/Service", APP_ID.replace('.', "/"))
}
