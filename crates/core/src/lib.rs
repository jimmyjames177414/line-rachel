//! touches: nothing
//! The thinking part of Talk It Done Desktop. It cannot reach the screen, the mouse, the disk or the internet by itself:
//! everything outside comes in through the traits in `world`, so every test runs on a pretend PC.
#![forbid(unsafe_code)]

pub mod aloud;
pub mod called;
pub mod commands;
pub mod deeds;
pub mod echo;
pub mod gate;
pub mod grip;
pub mod guest;
pub mod look;
pub mod newer;
pub mod prompt;
pub mod proof;
pub mod raise;
pub mod reply;
pub mod screen;
pub mod session;
pub mod step;
pub mod words;
pub mod world;
