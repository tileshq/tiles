//! The invisible screen: the harness draws on a screen only Tiles sees, and
//! the terminal receives finished frames, cards included. Built with the
//! `compose` feature and chosen by `TILES_COMPOSE=1`.
//!
//! No byte of the harness's reaches the terminal: [`Pipe`] builds every one.
//! This file is the part that cannot be pure: the pseudo-terminal, the
//! threads, the clock and the way out.
pub mod guard;
pub mod input;
pub mod life;
