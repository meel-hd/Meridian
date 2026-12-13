pub mod admin;
mod app;
pub mod availability;
pub mod catalog;
pub mod config;
mod console;
pub mod events;
pub mod http;
pub mod listeners;
pub mod models;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod testing;
pub mod torrents;
pub mod web;
pub mod worker;

pub use app::{configure, create};
