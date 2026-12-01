use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, VehicleSeat, X, Y,
};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging as wm},
};

const BUTTONS: &[(&str, u32)] = &[
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("LB", LEFT_SHOULDER),
    ("RB", RIGHT_SHOULDER),
    ("LS", LEFT_STICK),
    ("RS", RIGHT_STICK),
    ("Menu", MENU),
    ("View", VIEW),
    ("DpadUp", UP),
    ("DpadDown", DOWN),
    ("DpadLeft", LEFT),
    ("DpadRight", RIGHT),
];
const AXES: [&str; 6] = ["LT", "RT", "MoveLeft", "MoveRight", "MoveDown", "MoveUp"];

/// The mouse wheel as two pseudo virtual keys. Real keyboards have no VK 0x0E or 0x0F (both
/// unassigned, above the mouse buttons 0x01-0x06), so they cannot collide with a key.
const WHEEL_UP: u8 = 0x0E;
const WHEEL_DOWN: u8 = 0x0F;
/// One wheel notch, as `WM_MOUSEWHEEL` counts (`WHEEL_DELTA`).
const WHEEL_DELTA: i32 = 120;
/// A notch presses its pseudo key this long, then lets go for `WHEEL_GAP_MS`: a few polls of
/// a title that reads the pad once a frame, so a press is not missed, and notches queued
/// behind each other are separate presses.
const WHEEL_PULSE_MS: u64 = 70;
const WHEEL_GAP_MS: u64 = 40;
/// Notches waiting to be pressed, at most: a wild spin is not played back for seconds.
const WHEEL_QUEUE_MAX: usize = 16;

/// Turns wheel deltas into key presses. A wheel has no held state, so each whole notch is one
/// short press of its pseudo key, played one after another.
#[derive(Default)]
struct Wheel {
    /// Delta short of a whole notch (smooth-scroll wheels and touchpads send fractions).
    rest: i32,
    queue: std::collections::VecDeque<u8>,
    /// The key being pressed, and until when (ms).
    now: Option<(u8, u64)>,
    /// No new press before this time (ms).
    free_at: u64,
}

impl Wheel {
    /// Takes a wheel delta (positive: away from the user, up) and queues the notches it completes.
    /// A turn the other way drops what was left of the first.
    fn scroll(&mut self, delta: i32) {
        if delta != 0 && self.rest != 0 && (delta < 0) != (self.rest < 0) {
            self.rest = 0;
        }
        self.rest = self.rest.saturating_add(delta);
        let key = if self.rest > 0 { WHEEL_UP } else { WHEEL_DOWN };
        let n = (self.rest / WHEEL_DELTA).unsigned_abs() as usize;
        self.rest %= WHEEL_DELTA;
        for _ in 0..n {
            if self.queue.len() < WHEEL_QUEUE_MAX {
                self.queue.push_back(key);
            }
        }
    }

    /// The pseudo key pressed at time `ms` (rising), if any.
    fn poll(&mut self, ms: u64) -> Option<u8> {
        if let Some((key, until)) = self.now {
            if ms < until {
                return Some(key);
            }
            self.now = None;
            self.free_at = until + WHEEL_GAP_MS;
        }
        if ms >= self.free_at
            && let Some(key) = self.queue.pop_front()
        {
            self.now = Some((key, ms + WHEEL_PULSE_MS));
            return Some(key);
        }
        None
    }
}

fn wheel() -> std::sync::MutexGuard<'static, Wheel> {
    static WHEEL: OnceLock<Mutex<Wheel>> = OnceLock::new();
    WHEEL
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// A `WM_MOUSEWHEEL` delta from the window procedure. Only counted while mouse and keyboard
/// are on, the game window has the focus and F1 is closed.
pub(crate) fn wheel_scroll(hwnd: HWND, delta: i32) {
    if enabled()
        && !victory_gpu::SETTINGS_MENU_OPEN.load(Relaxed)
        && unsafe { wm::GetForegroundWindow() } == hwnd
    {
        wheel().scroll(delta);
    }
}

struct Bindings {
    buttons: Vec<(u8, u32)>,
    axes: [Vec<u8>; 6],
    sensitivity: f32,
}

fn key(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16)
            .ok()
            .filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "WHEELUP" => WHEEL_UP,
        "WHEELDOWN" => WHEEL_DOWN,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 13,
        "SHIFT" => 16,
        "CTRL" => 17,
        "ALT" => 18,
        "ESC" => 27,
        "SPACE" => 32,
        "LEFT" => 37,
        "UP" => 38,
        "RIGHT" => 39,
        "DOWN" => 40,
        _ => return None,
    })
}

fn parse(file: &str) -> Result<Bindings, String> {
    let mut b = Bindings {
        buttons: Vec::new(),
        axes: Default::default(),
        sensitivity: 0.045,
    };
    for (i, line) in file.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let err = || format!("Invalid binding on line {}: {}", i + 1, line);
        let (out, input) = line.split_once('=').ok_or_else(err)?;
        let out = out.trim();
        if out.eq_ignore_ascii_case("Sensitivity") {
            b.sensitivity = input
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|s| s.is_finite() && *s > 0.0)
                .ok_or_else(err)?;
            continue;
        }
        let keys = input
            .split(',')
            .map(|k| key(k).ok_or_else(err))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some((_, bit)) = BUTTONS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(out))
        {
            b.buttons.extend(keys.into_iter().map(|k| (k, *bit)));
        } else {
            let index = AXES
                .iter()
                .position(|s| s.eq_ignore_ascii_case(out))
                .ok_or_else(err)?;
            b.axes[index].extend(keys);
        }
    }
    Ok(b)
}

fn load() -> Option<Bindings> {
    let file = std::env::var_os("VICTORY_MNK_BINDINGS")?;
    match std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|s| parse(&s))
    {
        Ok(b) => Some(b),
        Err(e) => {
            eprintln!("Mouse and keyboard disabled: {e}");
            None
        }
    }
}

/// The bindings, read again each time F1's KEY BINDINGS wrote the file
/// (`victory_gpu::MNK_BINDINGS_CHANGED`); a file that no longer reads keeps the last ones.
fn config() -> Option<Arc<Bindings>> {
    static CONFIG: Mutex<(u32, Option<Option<Arc<Bindings>>>)> = Mutex::new((0, None));
    let changed = victory_gpu::MNK_BINDINGS_CHANGED.load(Relaxed);
    let mut c = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    refresh(&mut c, changed, load)
}

/// [`config`]'s rule: `state` is the write count last read at and what was read (`None`: not
/// yet). The file is read the first time, then again whenever the count moved since, also
/// after a file that did not read: a typo in `bindings.ini` turned mouse and keyboard off at
/// the start, and KEY BINDINGS, which writes the line picked over it ("USED AT ONCE"), was
/// never read again until a restart. A file that no longer reads keeps the last bindings.
fn refresh<B>(state: &mut (u32, Option<Option<Arc<B>>>), changed: u32, load: impl FnOnce() -> Option<B>) -> Option<Arc<B>> {
    match &state.1 {
        None => *state = (changed, Some(load().map(Arc::new))),
        Some(_) if state.0 != changed => {
            state.0 = changed;
            if let Some(b) = load() {
                state.1 = Some(Some(Arc::new(b)));
            }
        }
        _ => {}
    }
    state.1.clone().flatten()
}

pub(crate) fn enabled() -> bool {
    config().is_some()
}

#[derive(Default)]
struct Mouse {
    window: usize,
    velocity: [f32; 2],
    stick: [f32; 2],
    last: Option<Instant>,
    last_motion: Option<Instant>,
    centered: bool,
}
fn mouse() -> std::sync::MutexGuard<'static, Mouse> {
    static STATE: OnceLock<Mutex<Mouse>> = OnceLock::new();
    STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// Sample cursor displacement on the input polling thread, independently of frame delivery.
fn recenter(hwnd: HWND, centered: bool) -> Option<[i32; 2]> {
    if crate::modules::lifecycle::mouse_dragging() {
        return None;
    }
    let mut rect = RECT::default();
    let mut cursor = POINT::default();
    unsafe {
        if wm::GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return None;
        }
        let mut top_left = POINT { x: 0, y: 0 };
        let mut bottom_right = POINT {
            x: rect.right,
            y: rect.bottom,
        };
        if windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut top_left) == 0
            || windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut bottom_right) == 0
            || wm::GetCursorPos(&mut cursor) == 0
            || wm::GetForegroundWindow() != hwnd
        {
            return None;
        }
        // Do not pull the cursor from the title bar or outside the client area
        // before mouse look is already centered.
        if !centered
            && (cursor.x < top_left.x
                || cursor.x >= bottom_right.x
                || cursor.y < top_left.y
                || cursor.y >= bottom_right.y)
        {
            return None;
        }
        let center = POINT {
            x: top_left.x + (bottom_right.x - top_left.x) / 2,
            y: top_left.y + (bottom_right.y - top_left.y) / 2,
        };
        let delta = [cursor.x - center.x, cursor.y - center.y];
        if delta != [0, 0] && wm::SetCursorPos(center.x, center.y) == 0 {
            return None;
        }
        Some(delta)
    }
}

impl Mouse {
    fn update_look(&mut self, delta: [i32; 2], now: Instant, elapsed: Duration, sensitivity: f32) {
        if delta != [0, 0] {
            self.last_motion = Some(now);
        }
        if self
            .last_motion
            .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(40))
        {
            self.velocity = [0.0; 2];
            self.stick = [0.0; 2];
            return;
        }
        let seconds = elapsed.as_secs_f32();
        let weight = 1.0 - (-seconds / 0.020).exp();
        // Filter velocity before limiting it. Clamping bursts first loses motion at low FPS.
        for (v, d) in self
            .velocity
            .iter_mut()
            .zip([delta[0] as f32, -(delta[1] as f32)])
        {
            let target = d * sensitivity * 0.008 / seconds;
            *v += weight * (target - *v);
        }
        let length = self.velocity[0].hypot(self.velocity[1]);
        if length <= 0.001 {
            self.stick = [0.0; 2];
        } else {
            // Map small movements beyond the controller dead zone, retaining direction.
            let gain = (0.24 + 0.76 * length.min(1.0)) / length;
            self.stick = self.velocity.map(|v| v * gain);
        }
    }
}
fn is_mouse_overlay_vk(vk: u8) -> bool {
    matches!(vk, 1 | 2 | 4)
}

fn is_shift_vk(vk: u8) -> bool {
    matches!(vk, 0x10 | 0xA0 | 0xA1)
}

fn is_ctrl_vk(vk: u8) -> bool {
    matches!(vk, 0x11 | 0xA2 | 0xA3)
}

fn sample_bindings(
    b: &Bindings,
    seat: VehicleSeat,
    in_menu: bool,
    native_mouse: bool,
    held: impl Fn(u8) -> bool,
    right_stick: [f32; 2],
) -> PadState {
    let key_down = |vk: u8| -> bool { !(native_mouse && is_mouse_overlay_vk(vk)) && held(vk) };
    let any_down = |keys: &[u8]| -> bool { keys.iter().copied().any(&key_down) };

    let mut left_trigger = u8::from(any_down(&b.axes[0])) as f32;
    let mut right_trigger = u8::from(any_down(&b.axes[1])) as f32;
    let mut left_x = u8::from(any_down(&b.axes[3])) as f32 - u8::from(any_down(&b.axes[2])) as f32;
    let mut left_y = u8::from(any_down(&b.axes[5])) as f32 - u8::from(any_down(&b.axes[4])) as f32;

    let mut buttons = 0u32;
    let driving = !in_menu && seat == VehicleSeat::Driver;
    let piloting = !in_menu && seat == VehicleSeat::AircraftPilot;

    for &(vk, bit) in &b.buttons {
        if !key_down(vk) {
            continue;
        }
        if driving
            && (is_shift_vk(vk)
                || is_ctrl_vk(vk)
                || matches!(vk, 0x20 | b'E' | b'Q'))
        {
            continue;
        }
        if piloting && vk == b'G' {
            continue;
        }
        buttons |= bit;
    }

    if driving {
        right_trigger = right_trigger.max(u8::from(any_down(&b.axes[5])) as f32);
        left_trigger = left_trigger.max(u8::from(any_down(&b.axes[4])) as f32);
        let lean_fwd = u8::from(held(0x10) || held(0xA0) || held(0xA1)) as f32;
        let lean_back = u8::from(held(0x11) || held(0xA2) || held(0xA3)) as f32;
        left_y = lean_fwd - lean_back;

        if held(0x20) {
            buttons |= RIGHT_SHOULDER; // Space -> handbrake (RB)
        }
        if held(b'E') {
            buttons |= LEFT_STICK; // E -> horn (L3)
        }
        if held(b'H') {
            buttons |= RIGHT; // H -> headlights / convertible (DpadRight)
        }
        if held(b'Q') {
            buttons |= LEFT; // Q -> radio (DpadLeft)
        }
        if held(b'X') {
            buttons |= A; // X -> duck in vehicle (A)
        }
    } else if piloting {
        right_trigger = right_trigger.max(u8::from(any_down(&b.axes[5])) as f32);
        left_trigger = left_trigger.max(u8::from(any_down(&b.axes[4])) as f32);
        if any_down(&b.axes[2]) {
            buttons |= LEFT_SHOULDER; // A -> rudder left (LB)
        }
        if any_down(&b.axes[3]) {
            buttons |= RIGHT_SHOULDER; // D -> rudder right (RB)
        }
        let pitch_up = u8::from(held(0x68)) as f32;   // Numpad 8
        let pitch_down = u8::from(held(0x65)) as f32; // Numpad 5
        let roll_left = u8::from(held(0x64)) as f32;  // Numpad 4
        let roll_right = u8::from(held(0x66)) as f32; // Numpad 6
        left_y = pitch_up - pitch_down;
        left_x = roll_right - roll_left;
        if held(b'G') {
            buttons |= LEFT_STICK; // G -> landing gear (L3)
        }
    }

    PadState {
        buttons,
        left_trigger,
        right_trigger,
        left_x,
        left_y,
        right_x: if native_mouse { 0.0 } else { right_stick[0] },
        right_y: if native_mouse { 0.0 } else { right_stick[1] },
    }
}

pub(super) fn sample_for_seat(seat: VehicleSeat, native_mouse: bool) -> Option<PadState> {
    let b = config()?;
    let mut m = mouse();
    // F1 open or window being dragged/resized: leave the cursor free.
    if victory_gpu::SETTINGS_MENU_OPEN.load(Relaxed) || crate::modules::lifecycle::mouse_dragging() {
        *m = Mouse::default();
        *wheel() = Wheel::default();
        return Some(PadState::default());
    }
    let hwnd = unsafe { wm::GetForegroundWindow() };
    let mut pid = 0;
    unsafe { wm::GetWindowThreadProcessId(hwnd, &mut pid) };
    if hwnd.is_null() || pid != std::process::id() {
        *m = Mouse::default();
        *wheel() = Wheel::default();
        return Some(PadState::default());
    }
    if native_mouse {
        *m = Mouse::default();
        super::sync_native_sensitivity_from_mnk(b.sensitivity);
    } else {
        if m.window != hwnd as usize {
            *m = Mouse {
                window: hwnd as usize,
                ..Default::default()
            };
        }
        let now = Instant::now();
        let elapsed = m
            .last
            .map_or(Duration::from_millis(8), |last| now.duration_since(last));
        if elapsed >= Duration::from_millis(8) {
            let displacement = recenter(hwnd, m.centered);
            let delta = if m.centered {
                displacement.unwrap_or_default()
            } else {
                [0, 0]
            };
            m.centered = displacement.is_some();
            m.update_look(delta, now, elapsed, b.sensitivity);
            m.last = Some(now);
        }
    }
    let now = Instant::now();
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = now.duration_since(*START.get_or_init(|| now)).as_millis() as u64;
    let wheel_key = wheel().poll(ms);
    let held = |vk: u8| match vk {
        WHEEL_UP | WHEEL_DOWN => wheel_key == Some(vk),
        _ => (unsafe { GetAsyncKeyState(vk.into()) }) < 0,
    };
    let in_menu = crate::mousehook::is_menu_or_paused();
    Some(sample_bindings(&b, seat, in_menu, native_mouse, held, m.stick))
}

#[allow(dead_code)]
pub(super) fn sample() -> Option<PadState> {
    sample_for_seat(VehicleSeat::None, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_motion_and_release() {
        let mut m = Mouse::default();
        let start = Instant::now();
        let dt = Duration::from_millis(8);
        m.update_look([1, 0], start, dt, 0.135);
        assert!(m.stick[0] > 0.24);
        for i in 1..12 {
            m.update_look([20, -20], start + dt * i, dt, 0.135);
        }
        assert!((m.stick[0] - m.stick[1]).abs() < 0.001);
        assert!((m.stick[0].hypot(m.stick[1]) - 1.0).abs() < 0.001);
        m.update_look([0, 0], start + dt * 12, dt, 0.135);
        assert!(m.stick[0] > 0.0);
        m.update_look([0, 0], start + dt * 17, dt, 0.135);
        assert_eq!(m.stick, [0.0; 2]);
    }

    #[test]
    fn shipped_profile_maps_triggers_and_vehicle() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        assert_eq!(b.axes[1], [1]);
        assert_eq!(b.axes[0], [2]);
        assert!(b.buttons.contains(&(b'F', Y)));
        assert!(parse("RT=NotAKey").is_err());
    }

    /// A file that did not read at the start is read again once KEY BINDINGS wrote it, not
    /// only one that did; without a write it is not read again, and a write that no longer
    /// reads keeps the last bindings.
    #[test]
    fn bindings_are_read_again_after_a_write_even_after_a_file_that_did_not_read() {
        let mut state = (0, None);
        assert!(refresh(&mut state, 0, || parse("RT = LeftClick").ok()).is_none(), "a typo: off");
        assert!(refresh(&mut state, 0, || -> Option<Bindings> { panic!("read again with no write") }).is_none());
        // KEY BINDINGS set the line: read again, and in use at once
        let fixed = refresh(&mut state, 1, || parse("RT = Mouse1").ok()).expect("read again after the write");
        assert_eq!(fixed.axes[1], [1]);
        // a later write that does not read keeps them
        let kept = refresh(&mut state, 2, || parse("RT = LeftClick").ok()).expect("the last bindings kept");
        assert_eq!(kept.axes[1], [1]);
        assert!(refresh(&mut state, 2, || -> Option<Bindings> { panic!("read again with no write") }).is_some());
    }

    #[test]
    fn wheel_names_parse_and_bind() {
        let b = parse(
            "DpadUp = Up, WheelUp
DpadDown = wheeldown",
        )
        .unwrap();
        assert!(b.buttons.contains(&(WHEEL_UP, UP)));
        assert!(b.buttons.contains(&(WHEEL_DOWN, DOWN)));
        assert!(b.buttons.contains(&(38, UP)));
        // No real key is 0x0E or 0x0F.
        assert!(key("0x0E").is_some_and(|v| v == WHEEL_UP));
    }

    #[test]
    fn wheel_notch_is_one_pulse_then_gap() {
        let mut w = Wheel::default();
        w.scroll(120);
        assert_eq!(w.poll(1000), Some(WHEEL_UP));
        assert_eq!(w.poll(1069), Some(WHEEL_UP));
        assert_eq!(w.poll(1070), None);
        w.scroll(-240);
        // Two queued notches are two presses, with a gap between.
        assert_eq!(w.poll(1080), None);
        assert_eq!(w.poll(1110), Some(WHEEL_DOWN));
        assert_eq!(w.poll(1179), Some(WHEEL_DOWN));
        assert_eq!(w.poll(1180), None);
        assert_eq!(w.poll(1219), None);
        assert_eq!(w.poll(1220), Some(WHEEL_DOWN));
        assert_eq!(w.poll(1290), None);
        assert_eq!(w.poll(2000), None);
    }

    #[test]
    fn wheel_fractions_add_up_and_reversal_drops_them() {
        let mut w = Wheel::default();
        w.scroll(60);
        assert_eq!(w.poll(0), None);
        w.scroll(60);
        assert_eq!(w.poll(0), Some(WHEEL_UP));
        let mut w = Wheel::default();
        w.scroll(100);
        w.scroll(-100);
        assert_eq!(w.poll(0), None);
        let mut w = Wheel::default();
        w.scroll(120 * 100);
        assert_eq!(w.queue.len(), WHEEL_QUEUE_MAX);
    }

    #[test]
    fn gtav_on_foot_bindings_and_native_mouse_isolation() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        let keys = [b'F', 0x20, 0x10, b'Q', 9, 0x11, b'C', b'V', b'E', b'G', b'T', b'Z', b'P', 1, 2, 4];
        let p = sample_bindings(
            &b,
            VehicleSeat::None,
            false,
            true,
            |vk| keys.contains(&vk),
            [0.7, -0.5],
        );
        assert_eq!(
            p.buttons,
            Y | X | A | RIGHT_SHOULDER | LEFT_SHOULDER | LEFT_STICK | RIGHT_STICK | VIEW | RIGHT | LEFT | UP | DOWN | MENU
        );
        // Mouse1/2/3 and legacy stick ignored when native_mouse == true.
        assert_eq!(p.left_trigger, 0.0);
        assert_eq!(p.right_trigger, 0.0);
        assert_eq!(p.right_x, 0.0);
        assert_eq!(p.right_y, 0.0);
    }

    #[test]
    fn gtav_driver_seat_remaps_gas_brake_handbrake_horn_radio_duck() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        let gas = sample_bindings(&b, VehicleSeat::Driver, false, true, |vk| vk == b'W', [0.0; 2]);
        assert_eq!(gas.right_trigger, 1.0);
        assert_eq!(gas.left_trigger, 0.0);
        assert_eq!(gas.left_y, 0.0);

        let brake_and_lean = sample_bindings(
            &b,
            VehicleSeat::Driver,
            false,
            true,
            |vk| matches!(vk, b'S' | 0x11 | 0xA2),
            [0.0; 2],
        );
        assert_eq!(brake_and_lean.left_trigger, 1.0);
        assert_eq!(brake_and_lean.left_y, -1.0);
        assert_eq!(brake_and_lean.buttons, 0);

        let actions = sample_bindings(
            &b,
            VehicleSeat::Driver,
            false,
            true,
            |vk| matches!(vk, 0x20 | b'E' | b'H' | b'Q' | b'X' | 13),
            [0.0; 2],
        );
        assert_eq!(
            actions.buttons,
            RIGHT_SHOULDER | LEFT_STICK | RIGHT | LEFT | A
        );
    }

    #[test]
    fn driver_remaps_disabled_when_pause_menu_open() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        let menu = sample_bindings(
            &b,
            VehicleSeat::Driver,
            true,
            true,
            |vk| matches!(vk, b'W' | 0x20 | 13),
            [0.0; 2],
        );
        assert_eq!(menu.left_y, 1.0);
        assert_eq!(menu.right_trigger, 0.0);
        assert_eq!(menu.buttons, X | A);
    }

    #[test]
    fn aircraft_pilot_remaps_throttle_rudder_and_numpad_pitch_roll() {
        let b = parse(include_str!("../../../../bindings.ini")).unwrap();
        let fly = sample_bindings(
            &b,
            VehicleSeat::AircraftPilot,
            false,
            true,
            |vk| matches!(vk, b'W' | b'A' | 0x68 | 0x66 | b'G'),
            [0.0; 2],
        );
        assert_eq!(fly.right_trigger, 1.0);
        assert_eq!(fly.left_y, 1.0);
        assert_eq!(fly.left_x, 1.0);
        assert_eq!(fly.buttons, LEFT_SHOULDER | LEFT_STICK);
    }
}
