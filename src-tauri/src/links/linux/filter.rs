use std::path::Path;

use super::admission::NavigationAdmission;
use gtk::glib::{self, translate::*};
use gtk::prelude::*;
use tokio::sync::oneshot;
use webkit2gtk::{ffi, UserContentManager};

struct ContentFilter(*mut ffi::WebKitUserContentFilter);

impl Drop for ContentFilter {
    fn drop(&mut self) {
        unsafe {
            ffi::webkit_user_content_filter_unref(self.0);
        }
    }
}

pub(super) async fn install(
    manager: &UserContentManager,
    path: &Path,
    admission: &NavigationAdmission,
) -> Result<(), String> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| "Invalid capture filter cache path")?;
    let store: glib::Object =
        unsafe { from_glib_full(ffi::webkit_user_content_filter_store_new(path.as_ptr()).cast()) };
    let source = glib::Bytes::from_owned(rules(admission).into_bytes());
    let (send, receive) = oneshot::channel::<Result<ContentFilter, String>>();
    unsafe {
        ffi::webkit_user_content_filter_store_save(
            store.as_ptr().cast(),
            c"nostuva-public-literals-v1".as_ptr(),
            source.to_glib_none().0,
            std::ptr::null_mut(),
            Some(saved),
            Box::into_raw(Box::new(send)).cast(),
        );
    }
    let filter = receive
        .await
        .map_err(|_| "Capture filter callback stopped")??;
    unsafe {
        ffi::webkit_user_content_manager_add_filter(manager.to_glib_none().0, filter.0);
    }
    Ok(())
}

unsafe extern "C" fn saved(
    store: *mut glib::gobject_ffi::GObject,
    result: *mut gtk::gio::ffi::GAsyncResult,
    data: glib::ffi::gpointer,
) {
    let send = Box::from_raw(data.cast::<oneshot::Sender<Result<ContentFilter, String>>>());
    let mut error = std::ptr::null_mut();
    let filter =
        ffi::webkit_user_content_filter_store_save_finish(store.cast(), result, &mut error);
    let result = if !error.is_null() {
        let _: glib::Error = from_glib_full(error);
        Err("Linux capture privacy filter could not compile".into())
    } else if filter.is_null() {
        Err("Linux capture privacy filter is unavailable".into())
    } else {
        Ok(ContentFilter(filter))
    };
    let _ = send.send(result);
}

fn rules(admission: &NavigationAdmission) -> String {
    let mut prefixes = [
        "0.",
        "10.",
        "127.",
        "169.254.",
        "192.168.",
        "192.0.0.",
        "192.0.2.",
        "192.88.99.",
        "198.18.",
        "198.19.",
        "198.51.100.",
        "203.0.113.",
    ]
    .map(String::from)
    .to_vec();
    prefixes.extend((64..=127).map(|part| format!("100.{part}.")));
    prefixes.extend((16..=31).map(|part| format!("172.{part}.")));
    prefixes.extend((224..=255).map(|part| format!("{part}.")));
    let mut patterns = prefixes
        .into_iter()
        .map(|prefix| {
            format!(
                "^[a-z][a-z0-9+.-]*://([^/@]+@)?{}",
                prefix.replace('.', r"\.")
            )
        })
        .collect::<Vec<_>>();
    patterns.extend([
        r"^[a-z][a-z0-9+.-]*://([^/@]+@)?([^/]*\.)?localhost\.?[:/]".into(),
        r"^[a-z][a-z0-9+.-]*://([^/@]+@)?([^/]*\.)?local\.?[:/]".into(),
        r"^[a-z][a-z0-9+.-]*://([^/@]+@)?\[".into(),
    ]);
    let rules = patterns
        .into_iter()
        .map(|pattern| {
            serde_json::json!({
                "trigger": { "url-filter": pattern, "url-filter-is-case-sensitive": false },
                "action": { "type": "block" }
            })
        })
        .collect::<Vec<_>>();
    admission.filter_rules(rules)
}
