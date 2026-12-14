#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(pub i32);

impl Key {
    pub const A: Key = Key(4);
    pub const B: Key = Key(5);
    pub const C: Key = Key(6);
    pub const D: Key = Key(7);
    pub const E: Key = Key(8);
    pub const F: Key = Key(9);
    pub const G: Key = Key(10);
    pub const H: Key = Key(11);
    pub const I: Key = Key(12);
    pub const J: Key = Key(13);
    pub const K: Key = Key(14);
    pub const L: Key = Key(15);
    pub const M: Key = Key(16);
    pub const N: Key = Key(17);
    pub const O: Key = Key(18);
    pub const P: Key = Key(19);
    pub const Q: Key = Key(20);
    pub const R: Key = Key(21);
    pub const S: Key = Key(22);
    pub const T: Key = Key(23);
    pub const U: Key = Key(24);
    pub const V: Key = Key(25);
    pub const W: Key = Key(26);
    pub const X: Key = Key(27);
    pub const Y: Key = Key(28);
    pub const Z: Key = Key(29);
    pub const NUM_1: Key = Key(30);
    pub const NUM_2: Key = Key(31);
    pub const NUM_3: Key = Key(32);
    pub const NUM_4: Key = Key(33);
    pub const NUM_5: Key = Key(34);
    pub const NUM_6: Key = Key(35);
    pub const NUM_7: Key = Key(36);
    pub const NUM_8: Key = Key(37);
    pub const NUM_9: Key = Key(38);
    pub const NUM_0: Key = Key(39);
    pub const RETURN: Key = Key(40);
    pub const ESCAPE: Key = Key(41);
    pub const BACKSPACE: Key = Key(42);
    pub const TAB: Key = Key(43);
    pub const SPACE: Key = Key(44);
    pub const MINUS: Key = Key(45);
    pub const EQUALS: Key = Key(46);
    pub const LEFT_BRACKET: Key = Key(47);
    pub const RIGHT_BRACKET: Key = Key(48);
    pub const BACKSLASH: Key = Key(49);
    pub const SEMICOLON: Key = Key(51);
    pub const APOSTROPHE: Key = Key(52);
    pub const GRAVE: Key = Key(53);
    pub const COMMA: Key = Key(54);
    pub const PERIOD: Key = Key(55);
    pub const SLASH: Key = Key(56);
    pub const CAPS_LOCK: Key = Key(57);
    pub const F1: Key = Key(58);
    pub const F2: Key = Key(59);
    pub const F3: Key = Key(60);
    pub const F4: Key = Key(61);
    pub const F5: Key = Key(62);
    pub const F6: Key = Key(63);
    pub const F7: Key = Key(64);
    pub const F8: Key = Key(65);
    pub const F9: Key = Key(66);
    pub const F10: Key = Key(67);
    pub const F11: Key = Key(68);
    pub const F12: Key = Key(69);
    pub const PRINT_SCREEN: Key = Key(70);
    pub const SCROLL_LOCK: Key = Key(71);
    pub const PAUSE: Key = Key(72);
    pub const INSERT: Key = Key(73);
    pub const HOME: Key = Key(74);
    pub const PAGE_UP: Key = Key(75);
    pub const DELETE: Key = Key(76);
    pub const END: Key = Key(77);
    pub const PAGE_DOWN: Key = Key(78);
    pub const RIGHT: Key = Key(79);
    pub const LEFT: Key = Key(80);
    pub const DOWN: Key = Key(81);
    pub const UP: Key = Key(82);
    pub const NUM_LOCK: Key = Key(83);
    pub const KP_DIVIDE: Key = Key(84);
    pub const KP_MULTIPLY: Key = Key(85);
    pub const KP_MINUS: Key = Key(86);
    pub const KP_PLUS: Key = Key(87);
    pub const KP_ENTER: Key = Key(88);
    pub const KP_1: Key = Key(89);
    pub const KP_2: Key = Key(90);
    pub const KP_3: Key = Key(91);
    pub const KP_4: Key = Key(92);
    pub const KP_5: Key = Key(93);
    pub const KP_6: Key = Key(94);
    pub const KP_7: Key = Key(95);
    pub const KP_8: Key = Key(96);
    pub const KP_9: Key = Key(97);
    pub const KP_0: Key = Key(98);
    pub const KP_PERIOD: Key = Key(99);
    pub const NON_US_BACKSLASH: Key = Key(100);
    pub const APPLICATION: Key = Key(101);
    pub const KP_EQUALS: Key = Key(103);
    pub const F13: Key = Key(104);
    pub const F14: Key = Key(105);
    pub const F15: Key = Key(106);
    pub const F16: Key = Key(107);
    pub const F17: Key = Key(108);
    pub const F18: Key = Key(109);
    pub const F19: Key = Key(110);
    pub const F20: Key = Key(111);
    pub const F21: Key = Key(112);
    pub const F22: Key = Key(113);
    pub const F23: Key = Key(114);
    pub const F24: Key = Key(115);
    pub const LEFT_CTRL: Key = Key(224);
    pub const LEFT_SHIFT: Key = Key(225);
    pub const LEFT_ALT: Key = Key(226);
    pub const LEFT_GUI: Key = Key(227);
    pub const RIGHT_CTRL: Key = Key(228);
    pub const RIGHT_SHIFT: Key = Key(229);
    pub const RIGHT_ALT: Key = Key(230);
    pub const RIGHT_GUI: Key = Key(231);
}

/// A mouse button, for `mouse_held`, `mouse_pressed` and `mouse_released`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left = 0,
    Middle = 1,
    Right = 2,
}

/// A gamepad's buttons and sticks this frame, as SDL numbers them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gamepad {
    pub id: i32,
    /// A bit for each button (A, B, X, Y, back, guide, start, sticks, shoulders, up, down, left, right).
    pub buttons: u32,
    /// Left stick x and y, right stick x and y (-1 to 1, down is positive), left and right trigger.
    pub axes: [f32; 6],
}

/// A finger on a touch screen, in window points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: i64,
    pub at: glam::Vec2,
}

/// Two fingers being spread or pinched together, on a touch screen or a trackpad.
#[derive(Default)]
pub(super) struct Pinch {
    /// Which fingers, how far apart they started and are, and where between them started.
    since: Option<([i64; 2], f32, f32, glam::Vec2)>,
    /// They've moved apart or together enough to mean it (and aren't just scrolling).
    meant: bool,
    /// How many times further apart they got this frame.
    by: f32,
}

impl Pinch {
    /// `fingers`: in heights of the screen or trackpad.
    fn follow(&mut self, fingers: &[Finger]) {
        self.by = 1.0;
        let &[a, b] = fingers else {
            (self.since, self.meant) = (None, false);
            return;
        };
        let (apart, middle) = (a.at.distance(b.at).max(0.01), (a.at + b.at) / 2.0);
        match &mut self.since {
            Some((ids, start, before, from)) if *ids == [a.id, b.id] => {
                self.meant |= (apart - *start).abs() > 0.05_f32.max(middle.distance(*from) * 1.5);
                if self.meant {
                    self.by = apart / *before;
                }
                *before = apart;
            }
            _ => (self.since, self.meant) = (Some(([a.id, b.id], apart, apart, middle)), false),
        }
    }
}

impl super::Engine {
    /// How many times further apart two fingers on a trackpad or touch screen got this frame
    /// (1: not pinching), so what's looked at should look that many times bigger.
    pub fn pinch(&self) -> f32 {
        if self.pinch.meant { self.pinch.by } else { 1.0 }
    }

    pub fn gamepads(&self) -> &[Gamepad] {
        &self.gamepads
    }

    pub fn fingers(&self) -> &[Finger] {
        &self.fingers
    }

    /// Whether there's a touch screen (a laptop's trackpad isn't one).
    pub fn touch_screen(&self) -> bool {
        self.sdl.is_some() && touch_screens().next().is_some()
    }

    /// Shakes a gamepad: its large and small motors, 0 to 1, for a while.
    pub fn rumble(&self, id: i32, large: f32, small: f32, seconds: f32) {
        use fermium::gamecontroller::*;
        let strength = |x: f32| (x.clamp(0.0, 1.0) * 65535.0) as u16;
        unsafe {
            let pad = SDL_GameControllerFromInstanceID(fermium::joystick::SDL_JoystickID(id));
            if !pad.is_null() {
                SDL_GameControllerRumble(pad, strength(large), strength(small), (seconds * 1000.0) as u32);
            }
        }
    }

    pub fn show_cursor(&self, shown: bool) {
        if self.sdl.is_some() {
            unsafe { fermium::mouse::SDL_ShowCursor(shown as i32) };
        }
    }

    fn read_gamepads(&mut self) {
        use fermium::{gamecontroller::*, joystick::*};
        self.gamepads.clear();
        unsafe {
            for i in 0..SDL_NumJoysticks().max(0) {
                let id = SDL_JoystickGetDeviceInstanceID(i);
                let mut pad = SDL_GameControllerFromInstanceID(id);
                if pad.is_null() && SDL_IsGameController(i) == fermium::stdinc::SDL_TRUE {
                    pad = SDL_GameControllerOpen(i);
                }
                if pad.is_null() {
                    continue;
                }
                let mut state = Gamepad { id: id.0, ..Default::default() };
                for b in 0..15 {
                    state.buttons |= (SDL_GameControllerGetButton(pad, SDL_GameControllerButton(b)) as u32) << b;
                }
                for (a, axis) in state.axes.iter_mut().enumerate() {
                    *axis = (SDL_GameControllerGetAxis(pad, SDL_GameControllerAxis(a as i32)) as f32 / 32767.0).max(-1.0);
                }
                self.gamepads.push(state);
            }
        }
    }

    fn read_fingers(&mut self) {
        use fermium::touch::*;
        self.fingers.clear();
        let size = self.window_size();
        let on = |pad, size: glam::Vec2| unsafe {
            (0..SDL_GetNumTouchFingers(pad)).filter_map(move |i| SDL_GetTouchFinger(pad, i).as_ref()).map(move |f| Finger { id: f.id.0 as i64, at: glam::Vec2::new(f.x, f.y) * size })
        };
        self.fingers.extend(touch_screens().flat_map(|screen| on(screen, size)));
        //(trackpads are about this much wider than high)
        let pads: Vec<Finger> = touch_devices(false).flat_map(|pad| on(pad, glam::Vec2::new(1.6, 1.0))).collect();
        let screen: Vec<Finger> = self.fingers.iter().map(|f| Finger { at: f.at / size.y.max(1.0), ..*f }).collect();
        self.pinch.follow(if screen.is_empty() { &pads } else { &screen });
        if self.pinch.meant {
            self.mouse_wheel = glam::Vec2::ZERO;
            self.had_input = true;
        }
    }

    pub fn key_held(&self, key: Key) -> bool {
        self.keys_held.contains(&key)
    }

    /// True only on the frame the key went down.
    pub fn key_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    /// How far the mouse moved since last frame, in pixels.
    pub fn mouse_delta(&self) -> glam::Vec2 {
        self.mouse_delta
    }

    pub fn mouse_clicked(&self) -> bool {
        self.mouse_clicked
    }

    /// Where the cursor is, in window points from the top-left corner (what `ui_*` drawing uses).
    pub fn mouse_position(&self) -> glam::Vec2 {
        self.mouse_position
    }

    /// True while the button is down.
    pub fn mouse_held(&self, button: MouseButton) -> bool {
        self.mouse_held[button as usize]
    }

    /// True only on the frame the button went down.
    pub fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse_pressed[button as usize]
    }

    /// True only on the frame the button came back up.
    pub fn mouse_released(&self, button: MouseButton) -> bool {
        self.mouse_released[button as usize]
    }

    /// True on the frame the left button went down for the second time in a quick double click.
    pub fn mouse_double_clicked(&self) -> bool {
        self.mouse_double_clicked
    }

    /// How far the scroll wheel (or trackpad) moved this frame; positive y scrolls up / away.
    pub fn mouse_wheel(&self) -> glam::Vec2 {
        self.mouse_wheel
    }

    /// The characters typed this frame, with shift, keyboard layout and so on already applied.
    /// For text boxes; use key_pressed for keys like Backspace and Return.
    pub fn typed_text(&self) -> &str {
        &self.typed_text
    }

    /// The text on the system clipboard (empty if there's none).
    pub fn clipboard_text(&self) -> String {
        unsafe {
            let text = fermium::clipboard::SDL_GetClipboardText();
            if text.is_null() {
                return String::new();
            }
            let copy = std::ffi::CStr::from_ptr(text).to_string_lossy().into_owned();
            fermium::stdinc::SDL_free(text.cast());
            copy
        }
    }

    /// Puts text on the system clipboard.
    pub fn set_clipboard_text(&self, text: &str) {
        if let Ok(text) = std::ffi::CString::new(text.replace('\0', "")) {
            unsafe { fermium::clipboard::SDL_SetClipboardText(text.as_ptr()) };
        }
    }

    /// Whether a key, mouse button, the wheel or typing did anything this frame (moving the
    /// mouse alone doesn't count).
    pub fn had_input(&self) -> bool {
        self.had_input
    }

    pub fn mouse_locked(&self) -> bool {
        self.mouse_locked
    }

    /// Hides the cursor and keeps it in the window, so mouse_delta keeps working past the edges.
    /// The cursor stays where it was: `mouse_position` doesn't change while locked, and the
    /// cursor comes back at that spot when unlocked.
    pub fn set_mouse_locked(&mut self, locked: bool) {
        if locked == self.mouse_locked {
            return;
        }
        let was_locked = self.mouse_locked;
        self.mouse_locked = self.sdl.as_ref().is_some_and(|sdl| sdl.set_relative_mouse_mode(locked).is_ok()) && locked;
        if was_locked && !self.mouse_locked {
            //SDL leaves the cursor wherever the hidden motion took it; put it back
            let p = self.mouse_position;
            unsafe { fermium::mouse::SDL_WarpMouseInWindow(std::ptr::null_mut(), p.x as i32, p.y as i32) };
        }
    }

    /// LearnOpenGL's fly camera: click to grab the mouse (Escape lets go), look around with it,
    /// move with WASD at `camera.speed`.
    pub fn fly_camera(&mut self, dt: f32) {
        if self.key_pressed(Key::ESCAPE) {
            self.set_mouse_locked(false);
        }
        if self.mouse_clicked() && !self.mouse_locked() {
            self.set_mouse_locked(true);
        }

        if self.mouse_locked() {
            let mouse = self.mouse_delta();
            let camera = &mut self.camera;
            camera.yaw += mouse.x * camera.sensitivity;
            camera.pitch = (camera.pitch - mouse.y * camera.sensitivity).clamp(-89.0, 89.0);
            camera.update_front();
        }

        let front = self.camera.front;
        let right = front.cross(self.camera.up).normalize();
        let mut direction = glam::Vec3::ZERO;
        if self.key_held(Key::W) { direction += front; }
        if self.key_held(Key::S) { direction -= front; }
        if self.key_held(Key::D) { direction += right; }
        if self.key_held(Key::A) { direction -= right; }

        let camera = &mut self.camera;
        camera.position += direction.normalize_or_zero() * camera.speed * dt;
    }

    /// Reads this frame's window, keyboard and mouse events.
    pub(super) fn handle_events(&mut self) {
        use beryllium::events::Event;
        self.keys_pressed.clear();
        self.mouse_delta = glam::Vec2::ZERO;
        self.mouse_clicked = false;
        self.mouse_pressed = [false; 3];
        self.mouse_released = [false; 3];
        self.mouse_double_clicked = false;
        self.mouse_wheel = glam::Vec2::ZERO;
        self.typed_text.clear();
        self.had_input = false;

        while let Some((event, _)) = self.sdl.as_ref().and_then(|sdl| sdl.poll_events()) {
            self.had_input |= matches!(event, Event::Key { .. } | Event::MouseButton { .. } | Event::MouseWheel { .. } | Event::TextInput { .. });
            match event {
                Event::Quit => self.running = false,
                Event::WindowSizeChanged { .. } => self.update_viewport(),
                Event::WindowGainedKeyboardFocus { .. } => self.focused = true,
                Event::WindowLostKeyboardFocus { .. } => self.focused = false,
                Event::WindowMinimized { .. } | Event::WindowHidden { .. } => self.minimized = true,
                Event::WindowRestored { .. } | Event::WindowShown { .. } | Event::WindowMaximized { .. } => self.minimized = false,
                Event::Key { pressed, repeat, scancode, .. } => {
                    let key = Key(scancode.0);
                    if pressed {
                        if repeat == 0 {
                            self.keys_pressed.insert(key);
                        }
                        self.keys_held.insert(key);
                    } else {
                        self.keys_held.remove(&key);
                    }
                }
                Event::MouseButton { pressed, button, clicks, x, y, .. } => {
                    if !self.mouse_locked {
                        self.mouse_position = glam::Vec2::new(x as f32, y as f32);
                    }
                    //SDL numbers them 1 left, 2 middle, 3 right
                    if let Some(index) = (button as usize).checked_sub(1).filter(|&i| i < 3) {
                        self.mouse_held[index] = pressed;
                        if pressed {
                            self.mouse_pressed[index] = true;
                            self.mouse_double_clicked |= index == 0 && clicks >= 2;
                        } else {
                            self.mouse_released[index] = true;
                        }
                    }
                    self.mouse_clicked |= pressed;
                }
                Event::MouseMotion { x_delta, y_delta, x_win, y_win, .. } => {
                    self.mouse_delta += glam::Vec2::new(x_delta as f32, y_delta as f32);
                    if !self.mouse_locked {
                        self.mouse_position = glam::Vec2::new(x_win as f32, y_win as f32);
                    }
                }
                //reversed from what the system reports: it read the wrong way round in use
                Event::MouseWheel { x, y, .. } => self.mouse_wheel -= glam::Vec2::new(x as f32, y as f32),
                Event::TextInput { text, .. } => self.typed_text.push_str(&text),
                _ => (),
            }
        }
        if self.sdl.is_some() {
            self.read_gamepads();
            self.read_fingers();
        }
    }
}

fn touch_screens() -> impl Iterator<Item = fermium::touch::SDL_TouchID> {
    touch_devices(true)
}

/// Touch screens, or (not `screens`) trackpads.
fn touch_devices(screens: bool) -> impl Iterator<Item = fermium::touch::SDL_TouchID> {
    use fermium::touch::{SDL_GetTouchDevice, SDL_GetTouchDeviceType, SDL_TOUCH_DEVICE_DIRECT};
    //(fermium has it giving nothing back)
    unsafe extern "C" {
        fn SDL_GetNumTouchDevices() -> i32;
    }
    unsafe { (0..SDL_GetNumTouchDevices()).map(|i| SDL_GetTouchDevice(i)).filter(move |&t| (SDL_GetTouchDeviceType(t) == SDL_TOUCH_DEVICE_DIRECT) == screens) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinching_isnt_scrolling() {
        let mut pinch = Pinch::default();
        //two fingers going from one pair of places to another
        let mut go = |from: [f32; 4], to: [f32; 4]| {
            pinch.follow(&[]);
            let mut bigger = 1.0;
            for i in 0..=30 {
                let at = |k: usize| from[k] + (to[k] - from[k]) * i as f32 / 30.0;
                pinch.follow(&[Finger { id: 1, at: glam::Vec2::new(at(0), at(1)) }, Finger { id: 2, at: glam::Vec2::new(at(2), at(3)) }]);
                bigger *= pinch.by;
            }
            bigger
        };
        let apart = go([0.7, 0.5, 0.9, 0.5], [0.4, 0.5, 1.2, 0.5]);
        assert!((2.9..=4.0).contains(&apart), "spread to 4 times as far: {apart}");
        let together = go([0.4, 0.5, 1.2, 0.5], [0.7, 0.5, 0.9, 0.5]);
        assert!((0.25..0.3).contains(&together), "and back: {together}");
        assert_eq!(go([0.6, 0.2, 0.9, 0.25], [0.6, 0.8, 0.95, 0.85]), 1.0, "scrolling, a little unevenly");
    }
}
