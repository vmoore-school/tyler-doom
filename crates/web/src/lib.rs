//! TYLER DOOM in a web page. The game itself is in ../../game; the page's half of this is
//! ../../../web/main.js. They talk through plain numbers and (pointer, length) pairs, so no
//! binding generator is needed: strings from the page go in memory it gets from `alloc`.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use tylerdoom::{load_sounds, Button, Clock, Cmd, Config, Event, Game, Key, Settings};

#[link(wasm_import_module = "page")]
extern "C" {
    fn log_error(ptr: *const u8, len: usize);
    fn play(sound: u32, voice: u32);
    fn fade_out(voice: u32);
    fn grab_mouse(on: bool);
    fn set_fullscreen(on: bool);
    fn save_settings(ptr: *const u8, len: usize);
    /// The request as lines: method, URL, then a header per line; and separately the body.
    fn http(id: u32, head: *const u8, head_len: usize, body: *const u8, body_len: usize);
}

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
    static SOUNDS: RefCell<Vec<Vec<i16>>> = const { RefCell::new(Vec::new()) };
}

/// Use the game, then do whatever it asked for.
fn with_game<T>(f: impl FnOnce(&mut Game) -> T) -> T {
    let (result, cmds) = GAME.with_borrow_mut(|g| {
        let g = g.as_mut().expect("init comes first");
        (f(g), g.take_cmds())
    });
    for cmd in cmds {
        // SAFETY: the page only reads the strings, before returning.
        unsafe {
            match cmd {
                Cmd::Play { sound, voice } => play(sound as u32, voice),
                Cmd::FadeOut { voice } => fade_out(voice),
                Cmd::GrabMouse(on) => grab_mouse(on),
                Cmd::Fullscreen(on) => set_fullscreen(on),
                Cmd::SaveSettings(json) => save_settings(json.as_ptr(), json.len()),
                Cmd::Http(req) => {
                    let mut head = format!("{}\n{}", req.method, req.url);
                    for (name, value) in &req.headers {
                        head += &format!("\n{name}: {value}");
                    }
                    let body = req.body.unwrap_or_default();
                    http(req.id, head.as_ptr(), head.len(), body.as_ptr(), body.len());
                }
                Cmd::Quit => {}
            }
        }
    }
    result
}

fn event(ev: Event) {
    with_game(|g| g.event(ev));
}

/// Memory for the page to put a string in. Passing it to a function here frees it.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` must come from `alloc(len)`, and not have been used already.
unsafe fn take_string(ptr: *mut u8, len: usize) -> String {
    let bytes = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    String::from_utf8_lossy(&bytes).into_owned()
}

/// # Safety
/// See `take_string` for the saved settings (empty if there are none).
#[no_mangle]
pub unsafe extern "C" fn init(settings: *mut u8, settings_len: usize, w: i32, h: i32, seed: u32) {
    std::panic::set_hook(Box::new(|info| {
        let msg = info.to_string();
        unsafe { log_error(msg.as_ptr(), msg.len()) };
    }));
    let mut settings = Settings::from_json(&take_string(settings, settings_len));
    settings.fullscreen = false; // a page always starts in its tab
    let config = Config { settings, web: true, seed, username: "friend".into(), size: (w, h), leaderboard: None };
    GAME.set(Some(Game::new(config)));
    SOUNDS.set(load_sounds());
    with_game(|_| ());
}

#[no_mangle]
pub extern "C" fn sound_count() -> usize {
    SOUNDS.with_borrow(|s| s.len())
}

#[no_mangle]
pub extern "C" fn sound_ptr(i: usize) -> *const i16 {
    SOUNDS.with_borrow(|s| s[i].as_ptr())
}

#[no_mangle]
pub extern "C" fn sound_len(i: usize) -> usize {
    SOUNDS.with_borrow(|s| s[i].len())
}

/// Returns whether the game uses this key.
///
/// # Safety
/// See `take_string` for the key code.
#[no_mangle]
pub unsafe extern "C" fn key(code: *mut u8, len: usize, down: bool, repeat: bool) -> bool {
    let key = Key::from_code(&take_string(code, len));
    if let Some(key) = key {
        event(Event::Key { key, down, repeat });
    }
    key.is_some()
}

/// # Safety
/// See `take_string`.
#[no_mangle]
pub unsafe extern "C" fn text(ptr: *mut u8, len: usize) {
    event(Event::Text(take_string(ptr, len)));
}

#[no_mangle]
pub extern "C" fn mouse_delta(dx: f64, dy: f64) {
    event(Event::MouseDelta(dx, dy));
}

#[no_mangle]
pub extern "C" fn mouse_pos(x: f64, y: f64) {
    event(Event::MousePos(x, y));
}

#[no_mangle]
pub extern "C" fn mouse_button(button: u32, down: bool) {
    let button = match button {
        0 => Button::Left,
        1 => Button::Middle,
        2 => Button::Right,
        _ => return,
    };
    event(Event::Button { button, down });
}

#[no_mangle]
pub extern "C" fn wheel(notches: f64) {
    event(Event::Wheel(notches));
}

#[no_mangle]
pub extern "C" fn focus_lost() {
    event(Event::FocusLost);
}

#[no_mangle]
pub extern "C" fn fullscreen_changed(on: bool) {
    event(Event::Fullscreen(on));
}

/// `weekday`: 0 = Monday.
#[no_mangle]
pub extern "C" fn set_clock(year: i32, month: u32, day: u32, hour: u32, minute: u32, weekday: u32) {
    with_game(|g| g.set_clock(Clock { year, month, day, hour, minute, weekday }));
}

/// # Safety
/// See `take_string` for the response text.
#[no_mangle]
pub unsafe extern "C" fn http_done(id: u32, status: u32, ptr: *mut u8, len: usize) {
    let text = take_string(ptr, len);
    with_game(|g| g.http_done(id, status as u16, &text));
}

#[no_mangle]
pub extern "C" fn resize(w: i32, h: i32) {
    with_game(|g| g.resize(w, h));
}

/// Advance by `elapsed` seconds and draw. Returns the pixels: width * height * 4 bytes, BGRA.
#[no_mangle]
pub extern "C" fn frame(elapsed: f64) -> *const u32 {
    with_game(|g| {
        g.frame(elapsed);
        g.draw().px.as_ptr()
    })
}

/// Would closing the page interrupt a round?
#[no_mangle]
pub extern "C" fn in_round() -> bool {
    with_game(|g| g.in_round())
}
