use eframe::egui;

use crate::camera::Camera;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pad {
    N0,
    N1,
    N2,
    N3,
    N4,
    N5,
    N6,
    N7,
    N8,
    N9,
    Dot,
    Star,
    Plus,
    Minus,
    Slash,
}
const N: usize = 15;
const DIGITS: [Pad; 10] = [Pad::N0, Pad::N1, Pad::N2, Pad::N3, Pad::N4, Pad::N5, Pad::N6, Pad::N7, Pad::N8, Pad::N9];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Angles { yaw: f32, pitch: f32, axis: bool },
    Orbit { yaw: f32, pitch: f32 },
    Pan { x: f32, y: f32 },
    Zoom(f32),
    ToggleOrtho,
    Frame,
}

#[derive(Default)]
pub struct Numpad {
    down: [bool; N],
    pressed: [bool; N],
    system: Option<bool>,
    auto_ortho: Option<(f32, f32)>,
}

impl Numpad {
    pub fn poll(&mut self, ctx: &egui::Context) {
        let system = *self.system.get_or_insert_with(sys::available);
        let focused = ctx.input(|i| i.focused);
        let mut now = [false; N];
        if system && focused {
            sys::read(&mut now);
        }
        for i in 0..N {
            self.pressed[i] = now[i] && !self.down[i];
        }
        self.down = now;
        if self.pressed.iter().any(|&p| p) || self.down.iter().any(|&d| d) {
            ctx.request_repaint();
        }
    }

    pub fn system(&self) -> bool {
        self.system == Some(true)
    }

    pub fn digit_down(&self, d: usize) -> bool {
        self.system() && d < 10 && self.down[d]
    }

    pub fn actions(&self, ctx: &egui::Context, digits_free: bool) -> Vec<Action> {
        if ctx.wants_keyboard_input() {
            return Vec::new();
        }
        let (ctrl, alt) = ctx.input(|i| (i.modifiers.command, i.modifiers.alt));
        if alt {
            return Vec::new();
        }
        let mut keys: Vec<Pad> = Vec::new();
        if self.system() {
            for (i, &p) in self.pressed.iter().enumerate() {
                if p {
                    keys.push(pad(i));
                }
            }
        } else {
            let eg = [egui::Key::Num0, egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];
            ctx.input(|i| {
                for (d, k) in eg.iter().enumerate() {
                    if i.key_pressed(*k) && (digits_free || !(1..=3).contains(&d)) {
                        keys.push(DIGITS[d]);
                    }
                }
            });
        }
        let step = 15f32.to_radians();
        let pan = 60.0;
        let mut out = Vec::new();
        for k in keys {
            let a = match (k, ctrl) {
                (Pad::N1, false) => Action::Angles { yaw: 0.0, pitch: 0.0, axis: true },
                (Pad::N1, true) => Action::Angles { yaw: std::f32::consts::PI, pitch: 0.0, axis: true },
                (Pad::N3, false) => Action::Angles { yaw: std::f32::consts::FRAC_PI_2, pitch: 0.0, axis: true },
                (Pad::N3, true) => Action::Angles { yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.0, axis: true },
                (Pad::N7, false) => Action::Angles { yaw: 0.0, pitch: 1.55, axis: true },
                (Pad::N7, true) => Action::Angles { yaw: 0.0, pitch: -1.55, axis: true },
                (Pad::N9, _) => Action::Angles { yaw: f32::NAN, pitch: f32::NAN, axis: false },
                (Pad::N5, _) => Action::ToggleOrtho,
                (Pad::N4, false) => Action::Orbit { yaw: -step, pitch: 0.0 },
                (Pad::N6, false) => Action::Orbit { yaw: step, pitch: 0.0 },
                (Pad::N8, false) => Action::Orbit { yaw: 0.0, pitch: step },
                (Pad::N2, false) => Action::Orbit { yaw: 0.0, pitch: -step },
                (Pad::N4, true) => Action::Pan { x: pan, y: 0.0 },
                (Pad::N6, true) => Action::Pan { x: -pan, y: 0.0 },
                (Pad::N8, true) => Action::Pan { x: 0.0, y: -pan },
                (Pad::N2, true) => Action::Pan { x: 0.0, y: pan },
                (Pad::Plus, false) => Action::Zoom(120.0),
                (Pad::Minus, false) => Action::Zoom(-120.0),
                (Pad::Dot, _) => Action::Frame,
                _ => continue,
            };
            out.push(a);
        }
        out
    }

    pub fn apply(&mut self, cam: &mut Camera, actions: &[Action]) -> bool {
        if let Some((y, p)) = self.auto_ortho {
            if (cam.yaw - y).abs() > 1e-4 || (cam.pitch - p).abs() > 1e-4 {
                cam.ortho = false;
                self.auto_ortho = None;
            }
        }
        let mut frame = false;
        for a in actions {
            match *a {
                Action::Angles { yaw, pitch, axis } => {
                    if yaw.is_nan() {
                        cam.set_angles(cam.yaw + std::f32::consts::PI, -cam.pitch);
                    } else {
                        cam.set_angles(yaw, pitch);
                    }
                    if axis && (!cam.ortho || self.auto_ortho.is_some()) {
                        cam.ortho = true;
                        self.auto_ortho = Some((cam.yaw, cam.pitch));
                    } else if self.auto_ortho.is_some() {
                        self.auto_ortho = Some((cam.yaw, cam.pitch));
                    }
                }
                Action::Orbit { yaw, pitch } => {
                    cam.set_angles(cam.yaw + yaw, cam.pitch + pitch);
                    if self.auto_ortho.take().is_some() {
                        cam.ortho = false;
                    }
                }
                Action::Pan { x, y } => cam.pan(x, y),
                Action::Zoom(s) => cam.zoom(s),
                Action::ToggleOrtho => {
                    cam.ortho = !cam.ortho;
                    self.auto_ortho = None;
                }
                Action::Frame => frame = true,
            }
        }
        frame
    }
}

fn pad(i: usize) -> Pad {
    [Pad::N0, Pad::N1, Pad::N2, Pad::N3, Pad::N4, Pad::N5, Pad::N6, Pad::N7, Pad::N8, Pad::N9, Pad::Dot, Pad::Star, Pad::Plus, Pad::Minus, Pad::Slash][i]
}

#[cfg(windows)]
mod sys {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    const VK: [i32; super::N] = [0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6E, 0x6A, 0x6B, 0x6D, 0x6F];

    pub fn available() -> bool {
        true
    }

    pub fn read(out: &mut [bool; super::N]) {
        for (o, &vk) in out.iter_mut().zip(VK.iter()) {
            *o = (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0;
        }
    }
}

#[cfg(target_os = "macos")]
mod sys {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
    }
    const KC: [u16; super::N] = [0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5B, 0x5C, 0x41, 0x43, 0x45, 0x4E, 0x4B];

    pub fn available() -> bool {
        true
    }

    pub fn read(out: &mut [bool; super::N]) {
        for (o, &kc) in out.iter_mut().zip(KC.iter()) {
            *o = unsafe { CGEventSourceKeyState(0, kc) };
        }
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::cell::RefCell;
    use std::os::raw::c_char;

    use x11_dl::xlib::{Display, Xlib};

    struct X {
        lib: Xlib,
        dpy: *mut Display,
        codes: [u8; super::N],
    }

    thread_local! {
        static XS: RefCell<Option<X>> = const { RefCell::new(None) };
    }

    const KS: [u64; super::N] = [0xffb0, 0xffb1, 0xffb2, 0xffb3, 0xffb4, 0xffb5, 0xffb6, 0xffb7, 0xffb8, 0xffb9, 0xffae, 0xffaa, 0xffab, 0xffad, 0xffaf];

    pub fn available() -> bool {
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
            return false;
        }
        let Ok(lib) = Xlib::open() else { return false };
        let dpy = unsafe { (lib.XOpenDisplay)(std::ptr::null()) };
        if dpy.is_null() {
            return false;
        }
        let mut codes = [0u8; super::N];
        for (c, &ks) in codes.iter_mut().zip(KS.iter()) {
            *c = unsafe { (lib.XKeysymToKeycode)(dpy, ks as _) };
        }
        XS.with(|x| *x.borrow_mut() = Some(X { lib, dpy, codes }));
        true
    }

    pub fn read(out: &mut [bool; super::N]) {
        XS.with(|x| {
            let x = x.borrow();
            let Some(x) = x.as_ref() else { return };
            let mut km = [0 as c_char; 32];
            unsafe { (x.lib.XQueryKeymap)(x.dpy, km.as_mut_ptr()) };
            for (o, &c) in out.iter_mut().zip(x.codes.iter()) {
                *o = c != 0 && (km[(c / 8) as usize] as u8 >> (c % 8)) & 1 == 1;
            }
        });
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod sys {
    pub fn available() -> bool {
        false
    }
    pub fn read(_: &mut [bool; super::N]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_views_go_orthographic_and_back() {
        let mut np = Numpad::default();
        let mut c = Camera::default();
        np.apply(&mut c, &[Action::Angles { yaw: std::f32::consts::FRAC_PI_2, pitch: 0.0, axis: true }]);
        assert!(c.ortho && (c.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6 && c.pitch == 0.0);
        np.apply(&mut c, &[Action::Angles { yaw: 0.0, pitch: 1.55, axis: true }]);
        assert!(c.ortho);
        c.orbit(30.0, 0.0);
        np.apply(&mut c, &[]);
        assert!(!c.ortho);
        np.apply(&mut c, &[Action::ToggleOrtho]);
        c.orbit(30.0, 0.0);
        np.apply(&mut c, &[Action::Orbit { yaw: 0.2, pitch: 0.0 }]);
        assert!(c.ortho);
        let (y, p) = (c.yaw, c.pitch);
        np.apply(&mut c, &[Action::Angles { yaw: f32::NAN, pitch: f32::NAN, axis: false }]);
        assert!((c.yaw - y - std::f32::consts::PI).abs() < 1e-5 && (c.pitch + p).abs() < 1e-6);
    }
}
