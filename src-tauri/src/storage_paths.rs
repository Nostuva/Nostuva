pub fn extension_for_mime(mime_type: &str) -> &str {
    match mime_type {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/heic" => "heic",
        "image/heif" => "heif",
        "image/avif" => "avif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-msvideo" => "avi",
        "video/x-matroska" => "mkv",
        "video/3gpp" => "3gp",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/aac" => "aac",
        "audio/flac" => "flac",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "application/pdf" => "pdf",
        crate::pdf_annotations::LAYER_MIME => "nkpdf",
        "application/zip" => "zip",
        "application/x-tar" => "tar",
        "application/gzip" => "gz",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/json" => "json",
        "text/plain" => "txt",
        "text/html" => "html",
        "text/css" => "css",
        "text/javascript" => "js",
        "text/markdown" => "md",
        _ => "bin",
    }
}

pub fn attachment_relpath(content_hash: &str, mime_type: &str) -> String {
    format!(
        "{}/{}/{}.{}",
        &content_hash[0..2],
        &content_hash[2..4],
        content_hash,
        extension_for_mime(mime_type)
    )
}

pub fn thumbnail_relpath(content_hash: &str) -> String {
    format!(
        "thumbs/{}/{}/{}_thumb.webp",
        &content_hash[0..2],
        &content_hash[2..4],
        content_hash
    )
}

pub fn display_relpath(content_hash: &str) -> String {
    format!(
        "display/{}/{}/{}_display.jpg",
        &content_hash[0..2],
        &content_hash[2..4],
        content_hash
    )
}

pub fn derived_relpath(content_hash: &str, edge: u32, extension: &str) -> String {
    format!(
        "derived/{}/{}/{}_{}.{}",
        &content_hash[0..2],
        &content_hash[2..4],
        content_hash,
        edge,
        extension
    )
}

pub fn derived_marker_relpath(content_hash: &str) -> String {
    format!(
        "derived/{}/{}/{}_done",
        &content_hash[0..2],
        &content_hash[2..4],
        content_hash
    )
}
