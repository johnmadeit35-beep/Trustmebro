//! TrustMeBro: the Telegram side, the entertainment scheduler, the simulator and the private dashboard.
pub mod api;
pub mod app;
pub mod auth;
pub mod automation;
pub mod backup;
pub mod config;
pub mod demo;
pub mod entertain;
pub mod events;
pub mod helpers;
pub mod library;
pub mod link;
pub mod media;
pub mod net;
pub mod originals;
pub mod senses;
pub mod sim;
pub mod sources;
pub mod studio;
pub mod sys;
pub mod telegram;
pub mod ui;
pub mod worker;
pub mod world;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
