use std::fmt;

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    NotAvailable,
    InvalidArgument,
    UnsupportedType,
    FileNotFound,
    InProgress,
    NoWindow,
    NoApp,
    AccessDenied,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .kind.message())]
pub struct ViewerError {
    kind: ErrorKind,
    status: Option<i64>,
}

impl ViewerError {
    pub fn new(kind: ErrorKind) -> Self {
        Self { kind, status: None }
    }

    #[must_use]
    pub fn with_status(mut self, status: i64) -> Self {
        self.status = Some(status);
        self
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn status(&self) -> Option<i64> {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    pub fn message(&self) -> &'static str {
        self.kind.message()
    }
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "ERR_MEDIA_VIEWER_NOT_AVAILABLE",
            ErrorKind::InvalidArgument => "ERR_MEDIA_VIEWER_INVALID_ARGUMENT",
            ErrorKind::UnsupportedType => "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE",
            ErrorKind::FileNotFound => "ERR_MEDIA_VIEWER_FILE_NOT_FOUND",
            ErrorKind::InProgress => "ERR_MEDIA_VIEWER_IN_PROGRESS",
            ErrorKind::NoWindow => "ERR_MEDIA_VIEWER_NO_WINDOW",
            ErrorKind::NoApp => "ERR_MEDIA_VIEWER_NO_APP",
            ErrorKind::AccessDenied => "ERR_MEDIA_VIEWER_ACCESS_DENIED",
            ErrorKind::Failed => "ERR_MEDIA_VIEWER_FAILED",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "No system viewer is available on this device.",
            ErrorKind::InvalidArgument => {
                "Give 1 to 100 absolute file paths, and an index that points at one of them."
            }
            ErrorKind::UnsupportedType => {
                "Only photos, videos, audio, PDFs and documents on the allow list can be shown."
            }
            ErrorKind::FileNotFound => "A file to show does not exist, or is not a file.",
            ErrorKind::InProgress => "Another show is already running. Wait for it to finish.",
            ErrorKind::NoWindow => "There is no window to show the viewer in right now.",
            ErrorKind::NoApp => "No app on this device can open this file.",
            ErrorKind::AccessDenied => {
                "The app may not read this file. Grant it in capabilities.fs.read in nsh.json."
            }
            ErrorKind::Failed => "The platform's viewer failed.",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
