//! Main menu, pause menu, settings, leaderboard and help screens. Drawn straight onto the window
//! (not the low-res game picture) so text stays sharp at any size: the layout is written for a
//! 960x600 canvas and scaled. Keyboard (W/S or arrows, Enter) and mouse both work.

use crate::font::Font;
use crate::game::{Game, Resolution};
use crate::gfx::{rgb, round, Rect, Rgb, Surface};
use crate::input::{Button, Cmd, Event, Key};
use crate::leaderboard::Reply;

const RED: Rgb = (220, 30, 30);
const YELLOW: Rgb = (255, 215, 0);
const WHITE: Rgb = (235, 235, 235);
const GREY: Rgb = (150, 150, 150);

const LW: i32 = 960; // the canvas the layout is written for
const LH: i32 = 600;

const CONTROLS: [(&str, &str); 14] = [
    ("WASD / arrows", "Move / turn"),
    ("Mouse", "Look around"),
    ("Left click", "Fire"),
    ("1 / 2 / 3 / 4", "Fist / pistol / shotgun (wave 7) / rifle (wave 21)"),
    ("Scroll wheel", "Next / previous unlocked weapon"),
    ("R", "Reload (or restart after dying)"),
    ("T", "Tyler Death Beam on / off. Using it means that round's leaderboard entry won't count"),
    ("Space", "Jump"),
    ("Shift (hold)", "Sprint"),
    ("Ctrl / double-tap a direction", "Slide (Ctrl slides the way you're moving; steer with WASD). In the air: dive"),
    ("Right click / E (hold)", "Grapple"),
    ("Middle click / G / Q", "Throw a David grenade"),
    ("Z / X / C", "Answer Verity's pop quiz"),
    ("Tab / Esc", "Pause (settings are in the pause and main menus)"),
];

const HOW_TO_PLAY: [&str; 9] = [
    "Survive waves of your friends. Each wave has one more enemy than the last. Clearing a wave refills your \
     health and grenades and reloads your guns. Ammo is unlimited, but every gun has to reload when its clip runs out.",
    "Every enemy shows its attack before it lands. Dodge it:",
    "  Brawler (sword): raises the sword, then swings. Back off. It's a bit slower than you.",
    "  Archer (bow): glints, then shoots where you are. Strafe or jump the arrow.",
    "  Mage (staff): slow homing orbs (sidestep late) and runes under your feet (the screen glows purple: move!).",
    "Shooting an enemy makes it flinch and cancels its attack. Headshots do 2.5x damage. The radar (top right) \
     points to every enemy; bigger dots are closer.",
    "Grapple: hold to throw your hand at a wall or the floor and get pulled to it. Grab high on a wall to climb.",
    "Al Gore's Tree of Life drops golden apples with random power-ups. Every 7th wave, Verity arrives, stronger \
     each time.",
    "When you die, enter your name to post your wave and kills to the global leaderboard (rounds with the Tyler \
     Death Beam don't count).",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Main,
    Pause,
    Help,
    Settings,
    Leaderboard,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Play,
    Resume,
    Open(Screen),
    Back,
    MainMenu,
    Page(usize),
    ToggleFullscreen,
    CycleResolution,
    Quit,
}

#[derive(Clone, Copy)]
enum Align {
    Left, // middle left
    TopLeft,
    Center,
    Right, // middle right
}

pub struct Menu {
    pub screen: Option<Screen>, // None while playing
    back_to: Option<Screen>,    // where help / settings / leaderboard return to
    sel: usize,
    page: usize,
    buttons: Vec<(Rect, Action)>, // what's on screen, for the mouse
    pointer: (f64, f64),
    m: f64, // window pixels per canvas pixel
    origin: (i32, i32),
    title_font: Font,
    item_font: Font,
    option_font: Font,
    text_font: Font,
    small_font: Font,
    logo: Surface,
}

impl Menu {
    /// Fit the layout to the area the game picture occupies in the window.
    pub fn new(area: Rect, logo: &Surface) -> Self {
        let m = area.w as f64 / LW as f64;
        let font = |px: f64| Font::new(round(px * m).max(8));
        let k = 190.0 * m / logo.h as f64;
        Menu {
            screen: None,
            back_to: None,
            sel: 0,
            page: 0,
            buttons: Vec::new(),
            pointer: (0.0, 0.0),
            m,
            origin: (area.x, area.y),
            title_font: font(110.0),
            item_font: font(48.0),
            option_font: font(36.0),
            text_font: font(26.0),
            small_font: font(22.0),
            logo: logo.scaled(round(logo.w as f64 * k).max(1), round(logo.h as f64 * k).max(1)), // hard pixel edges
        }
    }

    /// The same menu laid out for another window size.
    pub fn resized(&self, area: Rect, logo: &Surface) -> Self {
        let Menu { screen, back_to, sel, page, pointer, .. } = *self;
        Menu { screen, back_to, sel, page, pointer, ..Menu::new(area, logo) }
    }

    pub fn active(&self) -> bool {
        self.screen.is_some()
    }

    /// On the main menu, or a screen opened from it: no game running behind it.
    pub fn title_screen(&self) -> bool {
        match self.screen {
            Some(Screen::Main) => true,
            Some(Screen::Pause) | None => false,
            _ => self.back_to == Some(Screen::Main),
        }
    }

    /// How much the game behind is darkened.
    pub fn shade(&self) -> i32 {
        if matches!(self.screen, Some(Screen::Help | Screen::Leaderboard)) { 225 } else { 150 }
    }

    /// Where a canvas position is in the window.
    fn at(&self, x: i32, y: i32) -> (i32, i32) {
        (self.origin.0 + round(x as f64 * self.m), self.origin.1 + round(y as f64 * self.m))
    }

    /// Draw text at a canvas position; returns where it went, in window pixels.
    fn text(&self, win: &mut Surface, font: &Font, s: &str, color: Rgb, (x, y): (i32, i32), align: Align) -> Rect {
        let (px, py) = self.at(x, y);
        let (w, h) = (font.width(s), font.height);
        let (x, y) = match align {
            Align::TopLeft => (px, py),
            Align::Left => (px, py - h / 2),
            Align::Center => (px - w / 2, py - h / 2),
            Align::Right => (px - w, py - h / 2),
        };
        font.draw(win, s, color, x, y);
        Rect::new(x, y, w, h)
    }

    fn center(&self, win: &mut Surface, font: &Font, s: &str, color: Rgb, x: i32, y: i32) -> Rect {
        self.text(win, font, s, color, (x, y), Align::Center)
    }

    /// Centred text with a drop shadow.
    fn heading(&self, win: &mut Surface, font: &Font, s: &str, x: i32, y: i32) {
        let (px, py) = self.at(x, y);
        let off = round(4.0 * self.m).max(1);
        font.center(win, s, (0, 0, 0), px + off, py + off);
        font.center(win, s, RED, px, py);
    }

    /// Something clickable around some text.
    fn button(&mut self, r: Rect, dw: f64, dh: f64, action: Action) {
        self.buttons.push((r.inflate(round(dw * self.m), round(dh * self.m)), action));
    }
}

/// Split text into lines that fit `width`, keeping any leading indent on wrapped lines.
fn wrap(text: &str, font: &Font, width: f64) -> Vec<String> {
    let indent = &text[..text.len() - text.trim_start().len()];
    let (mut lines, mut line) = (Vec::new(), String::new());
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { format!("{indent}{word}") } else { format!("{line} {word}") };
        if !line.is_empty() && font.width(&longer) as f64 > width {
            lines.push(std::mem::replace(&mut line, format!("{indent}  {word}")));
        } else {
            line = longer;
        }
    }
    lines.push(line);
    lines
}

impl Game {
    pub fn open_menu(&mut self, screen: Screen) {
        if !matches!(screen, Screen::Main | Screen::Pause) {
            self.menu.back_to = self.menu.screen;
            self.menu.page = 0;
        }
        self.menu.screen = Some(screen);
        self.menu.sel = 0;
        if screen == Screen::Leaderboard {
            self.fetch_scores();
        }
        self.cmds.push(Cmd::GrabMouse(false));
    }

    pub fn close_menu(&mut self) {
        self.menu.screen = None;
        self.cmds.push(Cmd::GrabMouse(true));
    }

    fn fetch_scores(&mut self) {
        if self.leaderboard.enabled() {
            let req = self.leaderboard.fetch_top();
            self.cmds.push(Cmd::Http(req));
        }
    }

    fn menu_items(&self) -> Vec<(String, Action)> {
        let item = |label: &str, action| (label.to_string(), action);
        let mut items = match self.menu.screen {
            Some(Screen::Main) => vec![item("PLAY", Action::Play)],
            Some(Screen::Pause) => vec![item("RESUME", Action::Resume)],
            Some(Screen::Settings) => {
                let display = if self.settings.fullscreen { "FULLSCREEN" } else { "WINDOWED" };
                let res = self.settings.resolution;
                let (w, h) = self.view_size(res);
                return vec![
                    (format!("DISPLAY: {display}"), Action::ToggleFullscreen),
                    (format!("RESOLUTION: {} ({w}x{h})", res.name().to_uppercase()), Action::CycleResolution),
                    item("BACK", Action::Back),
                ];
            }
            _ => return Vec::new(),
        };
        items.extend([
            item("LEADERBOARD", Action::Open(Screen::Leaderboard)),
            item("HELP", Action::Open(Screen::Help)),
            item("SETTINGS", Action::Open(Screen::Settings)),
        ]);
        if self.menu.screen == Some(Screen::Pause) {
            items.push(item("MAIN MENU", Action::MainMenu));
        }
        if !self.web {
            items.push(item("QUIT", Action::Quit)); // a web page can't quit
        }
        items
    }

    // --- input ---

    pub fn menu_event(&mut self, ev: &Event) {
        match *ev {
            Event::Key { key, down: true, repeat: false } => self.menu_key(key),
            Event::MousePos(x, y) => {
                self.menu.pointer = (x, y);
                if let Some(i) = self.hovered().filter(|&i| i < self.menu_items().len()) {
                    self.menu.sel = i;
                }
            }
            Event::Button { button: Button::Left, down: true } => {
                if let Some(i) = self.hovered() {
                    self.menu_act(self.menu.buttons[i].1, 1);
                }
            }
            _ => {}
        }
    }

    fn hovered(&self) -> Option<usize> {
        let (x, y) = self.menu.pointer;
        self.menu.buttons.iter().position(|b| b.0.contains(x as i32, y as i32))
    }

    fn menu_key(&mut self, key: Key) {
        let items = self.menu_items();
        let back = matches!(key, Key::Escape | Key::Backspace);
        let confirm = matches!(key, Key::Enter | Key::Space);
        let sideways = match key {
            Key::A | Key::Left => -1,
            Key::D | Key::Right => 1,
            _ => 0,
        };
        match self.menu.screen {
            Some(Screen::Help) if sideways != 0 || key == Key::Tab => self.menu.page = 1 - self.menu.page,
            Some(Screen::Leaderboard) if key == Key::R => self.fetch_scores(),
            Some(Screen::Help | Screen::Leaderboard) => {
                if back || confirm {
                    self.menu_act(Action::Back, 1);
                }
            }
            Some(Screen::Pause) if back || key == Key::Tab => self.menu_act(Action::Resume, 1),
            Some(Screen::Settings) if back => self.menu_act(Action::Back, 1),
            _ if items.is_empty() => {}
            _ if matches!(key, Key::W | Key::Up) => self.menu.sel = (self.menu.sel + items.len() - 1) % items.len(),
            _ if matches!(key, Key::S | Key::Down) => self.menu.sel = (self.menu.sel + 1) % items.len(),
            _ if confirm => self.menu_act(items[self.menu.sel].1, 1),
            Some(Screen::Settings) if sideways != 0 && items[self.menu.sel].1 != Action::Back => {
                self.menu_act(items[self.menu.sel].1, sideways)
            }
            _ => {}
        }
    }

    fn menu_act(&mut self, action: Action, step: i32) {
        match action {
            Action::Play => {
                self.reset();
                self.close_menu();
            }
            Action::Resume => self.close_menu(),
            Action::Open(screen) => self.open_menu(screen),
            Action::Back => {
                self.menu.screen = self.menu.back_to;
                self.menu.sel = 0;
            }
            Action::MainMenu => {
                self.reset();
                self.open_menu(Screen::Main);
            }
            Action::Page(i) => self.menu.page = i,
            Action::ToggleFullscreen => {
                self.settings.fullscreen = !self.settings.fullscreen;
                self.save_settings();
                self.cmds.push(Cmd::Fullscreen(self.settings.fullscreen));
            }
            Action::CycleResolution => {
                let all = Resolution::ALL;
                let i = all.iter().position(|&r| r == self.settings.resolution).unwrap_or(0) as i32;
                self.settings.resolution = all[(i + step).rem_euclid(all.len() as i32) as usize];
                self.save_settings();
                self.apply_display();
            }
            Action::Quit => self.cmds.push(Cmd::Quit),
        }
    }

    // --- drawing ---

    pub fn draw_menu(&mut self, win: &mut Surface) {
        self.menu.buttons.clear();
        match self.menu.screen {
            Some(Screen::Help) => return self.draw_help(win),
            Some(Screen::Leaderboard) => return self.draw_leaderboard(win),
            _ => {}
        }
        let items = self.menu_items();
        let wave = self.wave;
        let menu = &mut self.menu;
        let cx = LW / 2;
        let mut top = 255; // first menu item
        if menu.screen == Some(Screen::Main) {
            let (x, y) = menu.at(cx, 122);
            win.blit_center(&menu.logo, x, y, 255);
            menu.center(win, &menu.text_font, "Wave survival against your friends", GREY, cx, 232);
            top = 285;
        } else {
            let (heading, sub) = match menu.screen {
                Some(Screen::Pause) => ("PAUSED", format!("Wave {wave}")),
                _ => ("SETTINGS", "Enter / click or A/D to change".into()),
            };
            menu.heading(win, &menu.title_font, heading, cx, 130);
            menu.center(win, &menu.text_font, &sub, GREY, cx, 190);
        }
        let settings = menu.screen == Some(Screen::Settings);
        let gap = if items.len() <= 5 { 50 } else { 38 };
        for (i, (label, action)) in items.iter().enumerate() {
            let font = if settings { &menu.option_font } else { &menu.item_font };
            let y = top + i as i32 * gap;
            let r = if i == menu.sel {
                menu.center(win, font, &format!("> {label} <"), YELLOW, cx, y)
            } else {
                menu.center(win, font, label, WHITE, cx, y)
            };
            menu.button(r, 60.0, 12.0, *action);
        }
        if settings {
            let note = "Higher resolutions look sharper but run slower (the HUD stays pixel art)";
            menu.center(win, &menu.small_font, note, GREY, cx, top + items.len() as i32 * gap + 10);
        }
        let hint = "W/S or mouse to choose, Enter or click to select";
        if menu.screen == Some(Screen::Pause) {
            // sits above the status bar
            menu.center(win, &menu.small_font, &format!("{hint},  Tab to resume"), GREY, cx, 482);
        } else {
            menu.center(win, &menu.small_font, hint, GREY, cx, LH - 30);
        }
    }

    fn draw_leaderboard(&mut self, win: &mut Surface) {
        let menu = &mut self.menu;
        menu.heading(win, &menu.item_font, "LEADERBOARD", LW / 2, 45);
        menu.center(win, &menu.small_font, "Highest wave reached, then most kills", GREY, LW / 2, 85);
        let msg = match &self.leaderboard.board {
            _ if !self.leaderboard.enabled() => "The leaderboard isn't set up (see leaderboard.rs)".into(),
            Reply::NotAsked | Reply::Pending(_) => "Loading...".into(),
            Reply::Failed(e) => format!("Couldn't load the leaderboard: {e}"),
            Reply::Done(rows) if rows.is_empty() => "No scores yet. Be the first!".into(),
            Reply::Done(rows) => {
                let columns = [(250, Align::Right), (290, Align::Left), (600, Align::Right), (720, Align::Right)];
                for ((x, align), label) in columns.into_iter().zip(["#", "NAME", "WAVE", "KILLS"]) {
                    menu.text(win, &menu.small_font, label, GREY, (x, 130), align);
                }
                for (i, row) in rows.iter().enumerate() {
                    let color = if i == 0 { YELLOW } else { WHITE };
                    let cells = [format!("{}.", i + 1), row.name.clone(), row.wave.to_string(), row.kills.to_string()];
                    for ((x, align), cell) in columns.into_iter().zip(cells) {
                        menu.text(win, &menu.option_font, &cell, color, (x, 165 + i as i32 * 34), align);
                    }
                }
                String::new()
            }
        };
        menu.center(win, &menu.text_font, &msg, WHITE, LW / 2, 250);
        menu.back_button(win, "R to refresh, Esc to go back");
    }

    fn draw_help(&mut self, win: &mut Surface) {
        let menu = &mut self.menu;
        menu.heading(win, &menu.item_font, "HELP", LW / 2, 38);
        for (i, label) in ["CONTROLS", "HOW TO PLAY"].into_iter().enumerate() {
            let on = i == menu.page;
            let x = LW / 2 + (i as i32 * 2 - 1) * 110;
            let r = menu.center(win, &menu.text_font, label, if on { YELLOW } else { GREY }, x, 82);
            if on {
                let (y, thick) = (r.bottom() + round(3.0 * menu.m), round(2.0 * menu.m).max(1));
                win.fill_rect(rgb(YELLOW), Rect::new(r.x, y, r.w, thick));
            }
            menu.button(r, 30.0, 16.0, Action::Page(i));
        }
        let (mut y, left) = (118, 80);
        let font = &menu.text_font;
        if menu.page == 0 {
            for (key, what) in CONTROLS {
                menu.text(win, font, key, YELLOW, (left, y), Align::TopLeft);
                for line in wrap(what, font, (LW - 340 - left) as f64 * menu.m) {
                    menu.text(win, font, &line, WHITE, (330, y), Align::TopLeft);
                    y += 22;
                }
                y += 4;
            }
        } else {
            for para in HOW_TO_PLAY {
                for line in wrap(para, font, (LW - 2 * left) as f64 * menu.m) {
                    menu.text(win, font, &line, WHITE, (left, y), Align::TopLeft);
                    y += 23;
                }
                y += 5;
            }
        }
        menu.back_button(win, "A/D to switch tabs, Esc to go back");
    }
}

impl Menu {
    fn back_button(&mut self, win: &mut Surface, hint: &str) {
        let r = self.center(win, &self.text_font, "> BACK <", YELLOW, LW / 2, LH - 42);
        self.button(r, 60.0, 16.0, Action::Back);
        self.center(win, &self.small_font, hint, GREY, LW / 2, LH - 16);
    }
}
