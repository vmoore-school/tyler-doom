//! What the platform tells the game, and what the game asks of the platform.

use crate::sound::Sound;

/// Keys the game uses, by physical position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    W,
    A,
    S,
    D,
    Up,
    Down,
    Left,
    Right,
    Shift,
    Ctrl,
    Space,
    E,
    G,
    Q,
    R,
    T,
    Z,
    X,
    C,
    Digit(u8), // 1..=9
    Tab,
    Escape,
    Enter,
    Backspace,
}

impl Key {
    /// From a W3C key code name ("KeyW", "ArrowUp"...), which browsers and winit share.
    pub fn from_code(code: &str) -> Option<Key> {
        Some(match code {
            "KeyW" => Key::W,
            "KeyA" => Key::A,
            "KeyS" => Key::S,
            "KeyD" => Key::D,
            "ArrowUp" => Key::Up,
            "ArrowDown" => Key::Down,
            "ArrowLeft" => Key::Left,
            "ArrowRight" => Key::Right,
            "ShiftLeft" | "ShiftRight" => Key::Shift,
            "ControlLeft" | "ControlRight" => Key::Ctrl,
            "Space" => Key::Space,
            "KeyE" => Key::E,
            "KeyG" => Key::G,
            "KeyQ" => Key::Q,
            "KeyR" => Key::R,
            "KeyT" => Key::T,
            "KeyZ" => Key::Z,
            "KeyX" => Key::X,
            "KeyC" => Key::C,
            "Tab" => Key::Tab,
            "Escape" => Key::Escape,
            "Enter" | "NumpadEnter" => Key::Enter,
            "Backspace" => Key::Backspace,
            _ => match code.strip_prefix("Digit")?.parse() {
                Ok(n @ 1..=9) => Key::Digit(n),
                _ => return None,
            },
        })
    }

    /// (forward, right) for the movement keys that can be double-tapped to slide.
    pub fn direction(self) -> Option<(f64, f64)> {
        match self {
            Key::W | Key::Up => Some((1.0, 0.0)),
            Key::S | Key::Down => Some((-1.0, 0.0)),
            Key::A => Some((0.0, -1.0)),
            Key::D => Some((0.0, 1.0)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug)]
pub enum Event {
    Key { key: Key, down: bool, repeat: bool },
    /// Typed text (for the name prompt).
    Text(String),
    /// Mouse movement while it's captured.
    MouseDelta(f64, f64),
    /// Pointer position in window pixels (for the menus).
    MousePos(f64, f64),
    Button { button: Button, down: bool },
    /// Notches; positive is up / away from you.
    Wheel(f64),
    /// The window lost focus or the mouse was released from outside the game.
    FocusLost,
    /// Fullscreen was turned on or off from outside the game.
    Fullscreen(bool),
}

/// Something for the platform to do.
#[derive(Clone, Debug)]
pub enum Cmd {
    Play { sound: Sound, voice: u32 },
    /// Quickly fade out a sound started earlier.
    FadeOut { voice: u32 },
    /// Capture (and hide) or release the mouse.
    GrabMouse(bool),
    Fullscreen(bool),
    SaveSettings(String),
    Http(HttpRequest),
    Quit,
}

#[derive(Clone, Debug)]
pub struct HttpRequest {
    /// Hand this back to `Game::http_done` with the answer.
    pub id: u32,
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<String>,
}

/// Local date and time.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub weekday: u32, // 0 = Monday
}

impl Default for Clock {
    fn default() -> Self {
        Clock { year: 2026, month: 1, day: 1, hour: 12, minute: 0, weekday: 3 }
    }
}

impl Clock {
    /// She was born on 13 December 1989.
    pub fn taylor_swift_age(&self) -> i32 {
        self.year - 1989 - ((self.month, self.day) < (12, 13)) as i32
    }

    pub fn weekday_name(&self) -> &'static str {
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][self.weekday as usize % 7]
    }
}
