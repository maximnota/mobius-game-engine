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

impl super::Engine {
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

    pub fn mouse_locked(&self) -> bool {
        self.mouse_locked
    }

    /// Hides the cursor and keeps it in the window, so mouse_delta keeps working past the edges.
    pub fn set_mouse_locked(&mut self, locked: bool) {
        self.mouse_locked = self.sdl.set_relative_mouse_mode(locked).is_ok() && locked;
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

        while let Some((event, _)) = self.sdl.poll_events() {
            match event {
                Event::Quit => self.running = false,
                Event::WindowSizeChanged { .. } => self.update_viewport(),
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
                Event::MouseButton { pressed: true, .. } => self.mouse_clicked = true,
                Event::MouseMotion { x_delta, y_delta, .. } => {
                    self.mouse_delta += glam::Vec2::new(x_delta as f32, y_delta as f32);
                }
                _ => (),
            }
        }
    }
}
