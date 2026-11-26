//! Platform probes for the Minu prototype.
//!
//! - [`idle`]: how long since the last keyboard or mouse input.
//! - [`signals`]: quiet-time signals, hints that a break should wait
//!   (a microphone or camera in use, a full-screen app, a presentation).

pub mod idle;
pub mod signals;
