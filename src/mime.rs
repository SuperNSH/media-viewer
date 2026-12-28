use std::path::Path;

pub(crate) fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

pub(crate) fn static_mime(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "rtf" => "application/rtf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{extension_of, static_mime};
    use crate::viewer::ALLOWED_EXTENSIONS;

    #[test]
    fn mime_follows_the_lowercased_extension() {
        assert_eq!(
            extension_of(Path::new("/a/Photo.JPG")).as_deref(),
            Some("jpg")
        );
        assert_eq!(static_mime("jpg"), Some("image/jpeg"));
        assert_eq!(static_mime("pdf"), Some("application/pdf"));
        assert_eq!(static_mime("svg"), None);
        assert_eq!(extension_of(Path::new("/a/README")), None);
    }

    #[test]
    fn every_allowed_extension_has_a_type() {
        for extension in ALLOWED_EXTENSIONS {
            assert!(static_mime(extension).is_some(), "{extension}");
        }
    }
}
