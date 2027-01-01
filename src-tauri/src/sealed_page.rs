//! The frame for a page that an agent wrote in a chat, such as a small tool or a drawing. Its words are not
//! trusted, so it is at an address of its own, with rules of its own: it can run its scripts, and that is all.
//! It reaches no server, no file, no frame and nothing of the app. `SealedPage.vue` gives it the page.

use tauri::http::{Response, header};

pub const SCHEME: &str = "kraken-page";

/// The app allows no script in its own pages that is not one of its files. This policy is only for the frame.
/// `sandbox` makes it a stranger to the app, also when it is opened in another way.
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; \
    font-src data:; media-src data: blob:; connect-src 'none'; frame-src 'none'; worker-src 'none'; form-action 'none'; \
    base-uri 'none'; webrtc 'block'; sandbox allow-scripts allow-forms";

/// Always the same. It asks for the page, and becomes it. The policy stays.
const SHELL: &str = r#"<!doctype html><meta charset="utf-8"><script>
addEventListener("message", ({ source, data }) => {
  if (source !== parent || typeof data?.html !== "string") return;
  document.open();
  document.write(data.html);
  document.close();
});
parent.postMessage({ kind: "ready" }, "*");
</script>"#;

pub fn respond() -> Response<Vec<u8>> {
    let mut response = Response::new(SHELL.as_bytes().to_vec());
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_DNS_PREFETCH_CONTROL, "off"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, header::HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reaches_nothing() {
        let response = respond();
        let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        for rule in ["default-src 'none'", "connect-src 'none'", "frame-src 'none'", "form-action 'none'", "sandbox allow-scripts"] {
            assert!(policy.contains(rule), "{rule}");
        }
        assert!(!policy.contains("allow-same-origin") && !policy.contains("http"));
    }
}
