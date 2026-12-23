#![forbid(unsafe_code)]

pub const APP_NAME: &str = "Mozzie";
pub mod audit;
pub mod benchmark;
pub mod detection;
pub mod diagnosis;
pub mod journal;
pub mod profiles;
pub mod stats;
pub use mozzie_native::NativeResult;
