//! Writes intro frames to PNG files for checking: cargo run --example intro_frames -- <out_dir>
fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for ms in [600.0f32, 1300.0, 1700.0, 2300.0, 2900.0, 3500.0, 4200.0, 4800.0] {
        let c = aerofast_app::intro::frame(1080 / 2, 2340 / 2, 1.4, ms);
        std::fs::write(format!("{out}/intro_{:04}.png", ms as u32), c.encode_png()).unwrap();
    }
}
