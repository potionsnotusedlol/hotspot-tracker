//! Contracts of the catalog, the statistics and the load model. Every client (REST, web, Telegram,
//! chat) goes through them, so an implementation checks the rights of the viewer itself.

pub mod catalog;
pub mod load;
pub mod stats;
pub mod stubs;
