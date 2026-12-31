pub mod audio;
mod connection;
pub mod discovery;
mod memory;
pub mod noise;
mod problem;
mod receiver;

pub use connection::{parse_address, valid_code, CODE_DIGITS};
pub use memory::Memory;
pub use problem::Problem;
pub use receiver::receive;

pub type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;
