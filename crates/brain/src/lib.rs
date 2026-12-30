//! The TrustMeBro intelligence engine. No Telegram, no web server, no clock:
//! the live bot, demo mode and the simulator all call the same code.
pub mod classify;
pub mod context;
pub mod db;
pub mod dedupe;
pub mod engine;
pub mod gate;
pub mod groups;
pub mod humor;
pub mod lexicon;
pub mod memory;
pub mod offline;
pub mod persona;
pub mod prompt;
pub mod providers;
pub mod quality;
pub mod rules;
pub mod safety;
pub mod schedule;
pub mod secrets;
pub mod settings;
pub mod stickers;
pub mod text;

pub use engine::{Action, Brain, Incoming, Outcome};
pub use settings::{GroupSettings, Mood, Personality};

/// Seconds in a day. Used everywhere times are compared.
pub const DAY: i64 = 86_400;
