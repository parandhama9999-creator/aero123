//! Renders the app window to a PNG with Slint's software renderer, for checking screens without a phone.
//! cargo run --example screenshot -- <out.png> [tab] [theme 0-4] [scroll px] [width dp] [height dp]
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize};
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Shot {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for Shot {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or_else(|| "shot.png".into());
    let tab: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let theme: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let wdp: f32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(412.0);
    let hdp: f32 = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(915.0);
    let scale = 2.0f32;
    let (w, h) = ((wdp * scale) as u32, (hdp * scale) as u32);

    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Shot { window: window.clone(), start: Instant::now() })).unwrap();
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    window.set_size(PhysicalSize::new(w, h));

    let dir = std::env::temp_dir().join(format!("aerofast-shot-{}", std::process::id()));
    let app = aerofast_app::App::new(dir.clone()).unwrap();
    app.ui.show().unwrap();
    app.ui.set_intro_visible(false);
    app.ui.set_disclaimer_visible(false);
    aerofast_app::screenshot_setup(&app, tab, theme, &args[4.min(args.len())..]);
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        std::thread::sleep(Duration::from_millis(20));
    }
    // Wrapped text settles its height over a couple of layout passes: draw a few frames, keep the last
    let mut buf = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
    for _ in 0..4 {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
        slint::platform::update_timers_and_animations();
    }
    let file = std::fs::File::create(&out).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = buf.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    enc.write_header().unwrap().write_image_data(&bytes).unwrap();
    let _ = std::fs::remove_dir_all(dir);
    println!("{out}");
}
