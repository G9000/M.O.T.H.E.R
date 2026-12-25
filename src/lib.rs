//! Independent personal context and local MCP interfaces for M.O.T.H.E.R.
#![deny(clippy::disallowed_methods)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod access;
pub mod capture;
pub mod config;
pub mod contracts;
pub mod embedding;
pub mod error;
pub mod garden;
pub mod gardening;
mod handoffs;
mod inbox;
pub(crate) mod lexical;
pub mod limits;
pub mod media;
pub mod memory_controls;
pub mod pagination;
mod pins;
mod portability;
mod private_paths;
pub mod recall_profiles;
pub mod recall_status;
pub mod search;
pub mod service;
mod tags;
mod word_forms;
