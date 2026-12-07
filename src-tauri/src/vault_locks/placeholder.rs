pub const SEALED_PLACEHOLDER_MIME: &str = "image/svg+xml";

const SEALED_PLACEHOLDER: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" preserveAspectRatio="xMidYMid slice" data-sealed="true">"##,
    r##"<rect width="400" height="300" fill="#16161a"/>"##,
    r##"<rect x="0.5" y="0.5" width="399" height="299" fill="none" stroke="#ffffff" stroke-opacity="0.08"/>"##,
    r##"<g fill="none" stroke="#ffffff" stroke-opacity="0.55" stroke-width="6" stroke-linecap="round" stroke-linejoin="round">"##,
    r##"<rect x="170" y="136" width="60" height="48" rx="8"/>"##,
    r##"<path d="M182 136v-14a18 18 0 0 1 36 0v14"/>"##,
    r##"</g>"##,
    r##"<circle cx="200" cy="160" r="5" fill="#ffffff" fill-opacity="0.55"/>"##,
    r##"</svg>"##,
);

pub fn sealed_placeholder() -> &'static [u8] {
    SEALED_PLACEHOLDER.as_bytes()
}
