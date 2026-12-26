//! Global leaderboard client (Supabase REST). It only builds requests and reads answers: the
//! platform does the networking, without ever holding up the game.

use serde_json::{json, Value};

use crate::input::HttpRequest;

/// Where the leaderboard lives. Leave blank to turn it off.
///
/// The key is the project's *anon* / *publishable* key. It's meant to be public: it ships inside
/// the web page anyway, and Row Level Security in the database decides what it can do (see the
/// README). Never put the service_role / secret key here.
pub const SUPABASE_URL: &str = "https://yuyjuctxnmubsnglceqh.supabase.co";
pub const SUPABASE_KEY: &str = "sb_publishable_0tZaJMJOok94znTNIaVZlA_lr3251k6";

pub const NAME_MAX: usize = 12;

/// What gets submitted: printable, trimmed, ALL CAPS (so "Harry" and "HARRY" are one player).
pub fn clean_name(name: &str) -> String {
    let printable: String = name.chars().filter(|c| !c.is_control()).collect();
    printable.trim().to_uppercase().chars().take(NAME_MAX).collect::<String>().trim_end().to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub name: String,
    pub wave: i64,
    pub kills: i64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Reply<T> {
    #[default]
    NotAsked,
    Pending(u32),
    Done(T),
    Failed(String),
}

pub struct Leaderboard {
    url: String,
    key: String,
    next_id: u32,
    pub board: Reply<Vec<Score>>,
    pub submitted: Reply<()>,
}

impl Leaderboard {
    pub fn new(url: &str, key: &str) -> Self {
        Leaderboard {
            url: url.trim_end_matches('/').into(),
            key: key.into(),
            next_id: 0,
            board: Reply::NotAsked,
            submitted: Reply::NotAsked,
        }
    }

    pub fn enabled(&self) -> bool {
        !self.url.is_empty() && !self.key.is_empty()
    }

    fn request(&mut self, method: &'static str, path: &str, body: Option<String>) -> HttpRequest {
        self.next_id += 1;
        let mut headers = vec![
            ("apikey", self.key.clone()),
            ("Authorization", format!("Bearer {}", self.key)),
            ("Content-Type", "application/json".into()),
        ];
        if body.is_some() {
            headers.push(("Prefer", "return=minimal".into()));
        }
        HttpRequest { id: self.next_id, method, url: format!("{}{path}", self.url), headers, body }
    }

    pub fn submit(&mut self, name: &str, wave: i32, kills: i32) -> HttpRequest {
        let body = json!({"name": clean_name(name), "wave": wave, "kills": kills}).to_string();
        let req = self.request("POST", "/rest/v1/scores", Some(body));
        self.submitted = Reply::Pending(req.id);
        req
    }

    pub fn fetch_top(&mut self) -> HttpRequest {
        let path = "/rest/v1/scores?select=name%2Cwave%2Ckills&order=wave.desc%2Ckills.desc%2Ccreated_at.asc&limit=10";
        let req = self.request("GET", path, None);
        self.board = Reply::Pending(req.id);
        req
    }

    /// The answer to a request; status 0 means it couldn't be reached.
    pub fn answer(&mut self, id: u32, status: u16, text: &str) {
        let error = match status {
            200..=299 => None,
            0 => Some("can't reach the leaderboard".to_string()),
            _ => Some(format!("HTTP {status}: {}", text.chars().take(80).collect::<String>())),
        };
        if self.board == Reply::Pending(id) {
            self.board = match (error, parse_scores(text)) {
                (Some(e), _) => Reply::Failed(e),
                (None, Some(rows)) => Reply::Done(rows),
                (None, None) => Reply::Failed("bad response".into()),
            };
        } else if self.submitted == Reply::Pending(id) {
            self.submitted = error.map_or(Reply::Done(()), Reply::Failed);
        }
    }
}

fn parse_scores(text: &str) -> Option<Vec<Score>> {
    let rows: Value = serde_json::from_str(text).ok()?;
    let score = |r: &Value| Score {
        name: r["name"].as_str().unwrap_or("?").to_uppercase(),
        wave: r["wave"].as_i64().unwrap_or(0),
        kills: r["kills"].as_i64().unwrap_or(0),
    };
    Some(rows.as_array()?.iter().map(score).collect())
}
