pub mod audio;
mod connection;
pub mod discovery;
mod memory;
mod receiver;

pub use connection::{parse_address, valid_code, CodeRejected, CODE_DIGITS};
pub use memory::Memory;
pub use receiver::receive;

pub type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;
