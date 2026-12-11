//! The keyboard focus release (ui/keyboard.slint) against the keyboard heights Android reports, on a simulated clock.

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

slint::slint! {
    import { KeyboardFocusRelease } from "../ui/keyboard.slint";
    export component Probe inherits Window {
        in property <length> overlap;
        out property <int> released;
        KeyboardFocusRelease {
            overlap: root.overlap;
            release => { root.released += 1; }
        }
    }
}

thread_local! {
    static NOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

struct TestPlatform(Rc<MinimalSoftwareWindow>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        NOW.with(|n| n.get())
    }
}

/// One frame later on the simulated clock.
fn tick() {
    NOW.with(|n| n.set(n.get() + Duration::from_millis(16)));
    slint::platform::update_timers_and_animations();
}

/// Keyboard heights (logical px) one frame apart, then `wait_ms` without change.
fn feed(p: &Probe, heights: &[f32], wait_ms: u64) {
    for h in heights {
        p.set_overlap(*h);
        tick();
    }
    for _ in 0..wait_ms / 16 {
        tick();
    }
}

#[test]
fn keyboard_stays_open_while_it_slides_in_and_focus_goes_once_it_has_closed() {
    slint::platform::set_platform(Box::new(TestPlatform(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer)))).unwrap();
    let p = Probe::new().unwrap();
    p.show().unwrap();

    // Opening on Android 11+: the final height first, then the slide-in animation from 0
    feed(&p, &[300.0, 0.0, 0.0, 4.0, 25.0, 80.0, 170.0, 250.0, 300.0], 2000);
    assert_eq!(p.get_released(), 0, "the text box keeps focus while the keyboard opens");

    // Closing: the final height (0) first, then the slide-out animation down to 0
    feed(&p, &[0.0, 300.0, 220.0, 120.0, 40.0, 8.0, 0.0], 300);
    assert_eq!(p.get_released(), 0, "not released before the keyboard has stayed closed for a moment");
    feed(&p, &[], 500);
    assert_eq!(p.get_released(), 1, "released once the keyboard has closed");

    // A slow phone: the slide-in stalls at 0 for a quarter of a second
    feed(&p, &[300.0, 0.0], 250);
    feed(&p, &[60.0, 300.0], 2000);
    assert_eq!(p.get_released(), 1, "a stalled slide-in is not a close");

    // Moving to another text box: the keyboard dips for a moment and comes back
    feed(&p, &[0.0, 0.0, 0.0, 150.0, 300.0], 2000);
    assert_eq!(p.get_released(), 1, "a short dip is not a close");
    feed(&p, &[0.0], 1000);
    assert_eq!(p.get_released(), 2);

    // A keyboard that reports no height (floating or hardware keyboard) never takes focus away
    feed(&p, &[0.0, 0.0], 2000);
    assert_eq!(p.get_released(), 2);
}
