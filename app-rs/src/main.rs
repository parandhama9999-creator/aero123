//! Desktop runner for development: the same app in a window, data kept in ./.aerofast-data
fn main() -> Result<(), slint::PlatformError> {
    let dir = std::env::var_os("AEROFAST_DATA").map(Into::into).unwrap_or_else(|| std::path::PathBuf::from(".aerofast-data"));
    aerofast_app::run(dir)
}
