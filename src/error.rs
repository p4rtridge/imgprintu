use std::fmt;
use std::path::PathBuf;

/// Errors returned by image hashing and deduplication operations.
#[derive(Debug)]
pub enum DedupError {
    /// Failed to read an image file from disk.
    Io {
        path: Option<PathBuf>,
        source: std::io::Error,
    },
    /// Failed to decode image bytes.
    ImageDecode(image::ImageError),
    /// Image has zero width or zero height.
    EmptyImage,
}

impl fmt::Display for DedupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                path: Some(path),
                source,
            } => write!(f, "I/O error reading '{}': {source}", path.display()),
            Self::Io { path: None, source } => write!(f, "I/O error: {source}"),
            Self::ImageDecode(err) => write!(f, "failed to decode image: {err}"),
            Self::EmptyImage => write!(f, "image has empty (zero) dimensions"),
        }
    }
}

impl std::error::Error for DedupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::ImageDecode(err) => Some(err),
            Self::EmptyImage => None,
        }
    }
}

impl From<std::io::Error> for DedupError {
    fn from(source: std::io::Error) -> Self {
        Self::Io { path: None, source }
    }
}

impl From<image::ImageError> for DedupError {
    fn from(err: image::ImageError) -> Self {
        Self::ImageDecode(err)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::io;
    use std::path::PathBuf;

    use super::DedupError;

    #[test]
    fn io_error_with_path_displays_path_and_exposes_source() {
        let err = DedupError::Io {
            path: Some(PathBuf::from("/tmp/missing.png")),
            source: io::Error::new(io::ErrorKind::NotFound, "file not found"),
        };
        let msg = err.to_string();
        assert!(msg.contains("/tmp/missing.png"), "got: {msg}");
        assert!(msg.contains("file not found"), "got: {msg}");
        assert!(err.source().is_some());
    }

    #[test]
    fn io_error_without_path_displays_message_and_exposes_source() {
        let err: DedupError = io::Error::new(io::ErrorKind::PermissionDenied, "denied").into();
        let msg = err.to_string();
        assert!(msg.contains("denied"), "got: {msg}");
        assert!(err.source().is_some());
    }

    #[test]
    fn image_decode_error_displays_context_and_exposes_source() {
        let decode_err = image::load_from_memory(b"not an image").unwrap_err();
        let err: DedupError = decode_err.into();
        let msg = err.to_string();
        assert!(msg.to_lowercase().contains("decode"), "got: {msg}");
        assert!(err.source().is_some());
    }

    #[test]
    fn empty_image_error_displays_message_without_source() {
        let err = DedupError::EmptyImage;
        let msg = err.to_string();
        assert!(
            msg.to_lowercase().contains("empty") || msg.contains("zero"),
            "got: {msg}"
        );
        assert!(err.source().is_none());
    }
}
