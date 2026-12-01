//! The local viewer: a page and a small JSON API over the tracker of the clone it runs in, or over
//! every registered repo's, on 127.0.0.1 only.

mod app;
mod http;
mod repo;
mod routes;
#[cfg(test)]
mod tests;

pub use app::App;
pub use http::{bind, serve};
pub use repo::{Configure, Open, Repo};

/// The version of the JSON shapes this module answers with, besides `/api/tree`'s, which is `tree`'s.
pub const JSON_VERSION: u32 = 5;
pub const DEFAULT_PORT: u16 = 7420;
