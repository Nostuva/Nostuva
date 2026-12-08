//! Copying a pairing code or the recovery phrase: kept out of clipboard history, cloud
//! clipboards and keyboard previews where the platform has a way to say so, and cleared
//! after 60 seconds.

use std::time::Duration;

use tauri::AppHandle;

const CLEAR_AFTER: Duration = Duration::from_secs(60);

#[tauri::command]
pub async fn copy_sensitive(app: AppHandle, text: String) -> Result<(), String> {
    write_sensitive(&app, &text)?;
    clear_later(app, text);
    Ok(())
}

#[cfg(target_os = "android")]
fn write_sensitive(_app: &AppHandle, text: &str) -> Result<(), String> {
    crate::android_jni::with_env(|env, context| {
        let class =
            crate::android_jni::load_app_class(env, context, "com.nostuva.app.SensitiveClipboard")?;
        let text = env.new_string(text)?;
        env.call_static_method(
            class,
            "copy",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[(&*context).into(), (&text).into()],
        )?;
        Ok(())
    })
}

#[cfg(target_os = "ios")]
fn write_sensitive(_app: &AppHandle, text: &str) -> Result<(), String> {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSArray, NSDate, NSDictionary, NSNumber, NSObject, NSString};

    #[link(name = "UIKit", kind = "framework")]
    unsafe extern "C" {
        static UIPasteboardOptionLocalOnly: &'static NSString;
        static UIPasteboardOptionExpirationDate: &'static NSString;
    }

    let pasteboard_class = AnyClass::get(c"UIPasteboard").ok_or("No pasteboard")?;
    let plain = NSString::from_str("public.utf8-plain-text");
    let value: Retained<NSObject> = Retained::into_super(NSString::from_str(text));
    let item = NSDictionary::<NSString, NSObject>::from_retained_objects(&[&*plain], &[value]);
    let items = NSArray::from_slice(&[&*item]);
    let local_only: Retained<NSObject> =
        Retained::into_super(Retained::into_super(NSNumber::new_bool(true)));
    let expires: Retained<NSObject> = Retained::into_super(NSDate::dateWithTimeIntervalSinceNow(
        CLEAR_AFTER.as_secs_f64(),
    ));
    let options = unsafe {
        NSDictionary::<NSString, NSObject>::from_retained_objects(
            &[UIPasteboardOptionLocalOnly, UIPasteboardOptionExpirationDate],
            &[local_only, expires],
        )
    };
    unsafe {
        let pasteboard: Retained<AnyObject> = msg_send![pasteboard_class, generalPasteboard];
        let _: () = msg_send![&*pasteboard, setItems: &*items, options: &*options];
    }
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn clear_later(_app: AppHandle, _text: String) {
    // Android: SensitiveClipboard.kt clears it. iOS: the pasteboard item expires by itself.
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop {
    use std::sync::{LazyLock, Mutex};

    use arboard::Clipboard;

    /// On Linux the copied text lives only while a clipboard handle serves it.
    static CLIPBOARD: LazyLock<Mutex<Option<Clipboard>>> = LazyLock::new(|| Mutex::new(None));

    pub fn with_clipboard<T>(
        work: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<T, String> {
        let mut held = CLIPBOARD.lock().map_err(|_| "The clipboard is busy")?;
        if held.is_none() {
            *held = Some(Clipboard::new().map_err(|e| e.to_string())?);
        }
        work(held.as_mut().expect("set above")).map_err(|e| e.to_string())
    }

    pub fn write(text: &str) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        use arboard::SetExtLinux;
        #[cfg(target_os = "macos")]
        use arboard::SetExtApple;
        #[cfg(windows)]
        use arboard::SetExtWindows;

        with_clipboard(|clipboard| {
            let set = clipboard.set().exclude_from_history();
            #[cfg(windows)]
            let set = set.exclude_from_cloud();
            set.text(text)
        })
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn write_sensitive(_app: &AppHandle, text: &str) -> Result<(), String> {
    desktop::write(text)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn clear_later(_app: AppHandle, text: String) {
    let text = zeroize::Zeroizing::new(text);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CLEAR_AFTER).await;
        let cleared = desktop::with_clipboard(|clipboard| {
            let still_there = clipboard
                .get_text()
                .is_ok_and(|current| zeroize::Zeroizing::new(current) == text);
            if still_there {
                clipboard.clear()?;
            }
            Ok(())
        });
        if let Err(error) = cleared {
            log::warn!("Couldn't clear the copied code: {error}");
        }
    });
}
