//! TYLER DOOM in a desktop window. The game itself is in ../../game.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
#[cfg(feature = "webcam")]
mod webcam;

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Timelike};
use tylerdoom::settings::{FPS, H, SCALE, W};
use tylerdoom::{Button, Clock, Cmd, Config, Event, Game, HttpRequest, Key, Settings, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    game: Game,
    screen: Option<Screen>,
    audio: Option<audio::Audio>,
    faces: Option<Receiver<Surface>>,
    replies: (Sender<(u32, u16, String)>, Receiver<(u32, u16, String)>),
    grabbed: bool,
    fullscreen: bool,
    last_frame: Instant,
    next_frame: Instant,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_json(&std::fs::read_to_string(settings_file()).unwrap_or_default());
    let fullscreen = settings.fullscreen;
    let env = |name| std::env::var(name).ok();
    let game = Game::new(Config {
        settings,
        web: false,
        seed: SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32),
        username: env("USER").or_else(|| env("USERNAME")).unwrap_or("friend".into()),
        size: (W * SCALE, H * SCALE),
        leaderboard: env("LEADERBOARD_URL").zip(env("LEADERBOARD_KEY")), // for testing against a mock server
    });
    let now = Instant::now();
    let mut app = App {
        game,
        screen: None,
        audio: audio::Audio::new().map_err(|e| eprintln!("no sound: {e}")).ok(),
        #[cfg(feature = "webcam")]
        faces: Some(webcam::start()),
        #[cfg(not(feature = "webcam"))]
        faces: None,
        replies: channel(),
        grabbed: false,
        fullscreen,
        last_frame: now,
        next_frame: now,
    };
    Ok(EventLoop::new()?.run_app(&mut app)?)
}

/// settings.json in the usual place for this system's per-user config.
fn settings_file() -> PathBuf {
    let dir = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        dir("APPDATA")
    } else if cfg!(target_os = "macos") {
        dir("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        dir("XDG_CONFIG_HOME").or_else(|| dir("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_default().join("tylerdoom").join("settings.json")
}

fn save_settings(json: &str) -> std::io::Result<()> {
    let path = settings_file();
    std::fs::create_dir_all(path.parent().expect("has a folder"))?;
    std::fs::write(path, json)
}

/// -> (HTTP status, or 0 if it couldn't be reached; response text)
fn send(req: HttpRequest) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut builder = ureq::http::Request::builder().method(req.method).uri(req.url);
    for (name, value) in req.headers {
        builder = builder.header(name, value);
    }
    let result = match req.body {
        Some(body) => builder.body(body).map_err(ureq::Error::from).and_then(|r| agent.run(r)),
        None => builder.body(()).map_err(ureq::Error::from).and_then(|r| agent.run(r)),
    };
    match result {
        Ok(mut r) => (r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default()),
        Err(_) => (0, String::new()), // offline, DNS, timeout...
    }
}

impl App {
    fn grab_mouse(&mut self, on: bool) {
        self.grabbed = on;
        let Some(Screen { window, .. }) = &self.screen else { return };
        window.set_cursor_visible(!on);
        let result = if on {
            window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(e) = result {
            eprintln!("couldn't capture the mouse: {e}");
        }
    }

    fn run_cmds(&mut self, el: &ActiveEventLoop) {
        for cmd in self.game.take_cmds() {
            match cmd {
                Cmd::Play { sound, voice } => self.audio.iter().for_each(|a| a.play(sound, voice)),
                Cmd::FadeOut { voice } => self.audio.iter().for_each(|a| a.fade_out(voice)),
                Cmd::GrabMouse(on) => self.grab_mouse(on),
                Cmd::Fullscreen(on) => {
                    self.fullscreen = on;
                    if let Some(s) = &self.screen {
                        s.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                    }
                }
                Cmd::SaveSettings(json) => {
                    if let Err(e) = save_settings(&json) {
                        eprintln!("couldn't save settings: {e}"); // they still apply for this session
                    }
                }
                Cmd::Http(req) => {
                    let tx = self.replies.0.clone();
                    std::thread::spawn(move || {
                        let id = req.id;
                        let (status, text) = send(req);
                        let _ = tx.send((id, status, text));
                    });
                }
                Cmd::Quit => el.exit(),
            }
        }
    }

    fn draw(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let Some(Screen { window, surface }) = &mut self.screen else { return Ok(()) };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return Ok(()) };
        self.game.resize(size.width as i32, size.height as i32);
        surface.resize(w, h)?;
        let mut buffer = surface.buffer_mut()?;
        for (out, p) in buffer.iter_mut().zip(&self.game.draw().px) {
            *out = p & 0xff_ffff;
        }
        window.pre_present_notify();
        buffer.present()
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("TYLER DOOM")
            .with_inner_size(LogicalSize::new(W * SCALE, H * SCALE))
            .with_min_inner_size(LogicalSize::new(W, H))
            .with_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)));
        let window = Rc::new(el.create_window(attrs).expect("a window"));
        let context = softbuffer::Context::new(window.clone()).expect("a display");
        let surface = softbuffer::Surface::new(&context, window.clone()).expect("a drawing surface");
        self.screen = Some(Screen { window, surface });
        self.grab_mouse(self.grabbed);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    eprintln!("couldn't draw: {e}");
                }
            }
            WindowEvent::Focused(false) => self.game.event(Event::FocusLost),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(key) = Key::from_code(&format!("{code:?}")) {
                        self.game.event(Event::Key { key, down, repeat: event.repeat });
                    }
                }
                if let (true, false, Some(text)) = (down, event.repeat, event.text) {
                    self.game.event(Event::Text(text.to_string()));
                }
            }
            WindowEvent::CursorMoved { position, .. } => self.game.event(Event::MousePos(position.x, position.y)),
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Right => Button::Right,
                    _ => return,
                };
                self.game.event(Event::Button { button, down: state == ElementState::Pressed });
            }
            WindowEvent::MouseWheel { delta, .. } => self.game.event(Event::Wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y as f64,
                MouseScrollDelta::PixelDelta(p) => p.y / 40.0,
            })),
            _ => {}
        }
        self.run_cmds(el);
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (true, DeviceEvent::MouseMotion { delta: (dx, dy) }) = (self.grabbed, event) {
            self.game.event(Event::MouseDelta(dx, dy));
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_frame {
            let gap = Duration::from_secs(1) / FPS;
            self.next_frame = (self.next_frame + gap).max(now); // don't rush to catch up after a stall
            let local = chrono::Local::now();
            self.game.set_clock(Clock {
                year: local.year(),
                month: local.month(),
                day: local.day(),
                hour: local.hour(),
                minute: local.minute(),
                weekday: local.weekday().num_days_from_monday(),
            });
            while let Ok((id, status, text)) = self.replies.1.try_recv() {
                self.game.http_done(id, status, &text);
            }
            if let Some(face) = self.faces.as_ref().and_then(|f| f.try_iter().last()) {
                self.game.set_webcam(face);
            }
            self.game.frame((now - self.last_frame).as_secs_f64());
            self.last_frame = now;
            self.run_cmds(el);
            if let Some(s) = &self.screen {
                s.window.request_redraw();
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}
