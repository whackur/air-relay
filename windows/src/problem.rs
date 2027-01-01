//! Failures the window explains in the user's language.
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    FirstCode,
    LegacyCode,
    WrongCode,
    WrongFormat,
    UnknownPhone,
    BadCode,
    BadAddress,
    NoAnswer,
    Cancelled,
    SavePhone,
    NoCable,
    DeviceLost,
    ConnectionLost,
    PhoneSilent,
    PhoneStopped,
    NoHome,
    SearchFailed,
    Network,
    NoLan,
}
impl Problem {
    /// The phone could not be accepted without a (different) connection code.
    pub fn code_rejected(self) -> bool {
        use Problem::*;
        matches!(
            self,
            FirstCode | LegacyCode | WrongCode | WrongFormat | UnknownPhone
        )
    }
    pub fn of(error: &(dyn std::error::Error + 'static)) -> Option<Self> {
        let inner = error
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .and_then(|e| e.downcast_ref());
        error.downcast_ref().or(inner).copied()
    }
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for Problem {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn found_directly_or_inside_an_io_error() {
        let wrapped = std::io::Error::other(Problem::NoHome);
        assert_eq!(Problem::of(&wrapped), Some(Problem::NoHome));
        assert_eq!(Problem::of(&Problem::NoLan), Some(Problem::NoLan));
        assert_eq!(Problem::of(&std::io::Error::other("raw")), None);
    }
}
