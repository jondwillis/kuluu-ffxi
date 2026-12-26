use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

/// What the game's request poll returned for a request that ran out of time.
pub const REQUEST_TIMEOUT_CODE: i32 = -260;

#[derive(Debug, Error)]
pub enum Error {
    /// A service answered with a non-zero status. Both forms are kept: the
    /// raw byte is what the server actually said, and the code is what the
    /// Viewer would have surfaced for it, so a report names the same number
    /// the Viewer's own message would.
    #[error("{service} refused {transaction}: {meaning} (status 0x{status:02x}, code {code})")]
    Status {
        service: &'static str,
        transaction: &'static str,
        status: u8,
        code: i32,
        meaning: &'static str,
    },

    /// The request had no complete answer within its time limit. The game
    /// treated this like any other failed request and did not send it again.
    #[error(
        "the PlayOnline service did not answer in time (code {})",
        REQUEST_TIMEOUT_CODE
    )]
    Timeout,

    #[error("{0}")]
    Protocol(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn protocol(what: impl Into<String>) -> Self {
        Self::Protocol(what.into())
    }

    /// The Viewer's number for this failure, where it has one.
    pub fn code(&self) -> Option<i32> {
        match self {
            Self::Status { code, .. } => Some(*code),
            Self::Timeout => Some(REQUEST_TIMEOUT_CODE),
            Self::Protocol(_) | Self::Io(_) => None,
        }
    }
}
