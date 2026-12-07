const OCTET_STREAM: &str = "application/octet-stream";
const MATROSKA_VIDEO: &str = "video/x-matroska";

fn is_matroska_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("mkv"))
}

fn is_matroska_alias(declared: &str) -> bool {
    matches!(
        declared.to_ascii_lowercase().as_str(),
        "video/x-matroska" | "video/matroska" | "application/x-matroska"
    )
}

// A picker, a drop and a share intent each report Matroska differently (or not at all).
pub fn resolve_mime_type(name: Option<&str>, declared: &str) -> String {
    let declared = declared.trim();
    let declared_is_video = declared.to_ascii_lowercase().starts_with("video/");
    let named_mkv = name.is_some_and(is_matroska_name);
    if is_matroska_alias(declared) || (named_mkv && !declared_is_video) {
        return MATROSKA_VIDEO.to_string();
    }
    if declared.is_empty() {
        return OCTET_STREAM.to_string();
    }
    declared.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mkv_is_a_video_whatever_the_source_declares() {
        for declared in [
            "",
            "application/octet-stream",
            "application/x-matroska",
            "video/matroska",
            "video/x-matroska",
            "text/plain",
        ] {
            assert_eq!(
                resolve_mime_type(Some("Holiday.MKV"), declared),
                "video/x-matroska",
                "{declared:?}"
            );
        }
        assert_eq!(
            resolve_mime_type(None, "application/x-matroska"),
            "video/x-matroska"
        );
    }

    #[test]
    fn other_declared_types_are_kept() {
        assert_eq!(
            resolve_mime_type(Some("clip.mkv"), "video/webm"),
            "video/webm"
        );
        assert_eq!(resolve_mime_type(Some("a.mp4"), " video/mp4 "), "video/mp4");
        assert_eq!(
            resolve_mime_type(Some("a.bin"), ""),
            "application/octet-stream"
        );
        assert_eq!(resolve_mime_type(None, "image/heic"), "image/heic");
        assert_eq!(
            resolve_mime_type(Some("mkv"), ""),
            "application/octet-stream"
        );
    }
}
