//! TYLER DOOM. The whole game lives in this crate, with no idea what it's running on: a platform
//! shell (../desktop or ../web) feeds it `Event`s, calls `Game::frame` and `Game::draw` to get a
//! picture, and carries out the `Cmd`s it asks for (sounds, mouse capture, network...).

mod art;
mod boss;
mod entities;
mod font;
mod game;
mod gfx;
mod grapple;
mod hud;
mod input;
mod leaderboard;
mod menus;
mod pickups;
mod projectiles;
mod render;
mod rng;
pub mod settings;
mod sound;
#[cfg(test)]
mod tests;
mod weapons;
mod world;

pub use game::{Config, Game, Settings};
pub use gfx::Surface;
pub use input::{Button, Clock, Cmd, Event, HttpRequest, Key};
pub use sound::{load_all as load_sounds, Sound, SAMPLE_RATE};
