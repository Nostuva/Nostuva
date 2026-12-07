use serde::{Deserialize, Serialize};
use tauri::{Manager, Webview};
use tauri_plugin_store::StoreExt;

#[derive(Clone, Deserialize, Serialize)]
pub struct SpellingPreferences {
    enabled: bool,
    language: String,
}

impl Default for SpellingPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            language: "device".into(),
        }
    }
}

#[derive(Serialize)]
pub struct SpellingSettings {
    preferences: SpellingPreferences,
    languages: Vec<String>,
    can_choose_language: bool,
}

#[tauri::command]
pub async fn get_spelling_settings(webview: Webview) -> Result<SpellingSettings, String> {
    let store = webview
        .app_handle()
        .store("spelling.json")
        .map_err(|e| e.to_string())?;
    let preferences = store
        .get("preferences")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    apply(&webview, &preferences).await?;
    Ok(SpellingSettings {
        preferences,
        languages: languages(),
        can_choose_language: cfg!(target_os = "linux"),
    })
}

#[tauri::command]
pub async fn set_spelling_settings(
    webview: Webview,
    preferences: SpellingPreferences,
) -> Result<SpellingSettings, String> {
    let available = languages();
    if preferences.language != "device" && !available.contains(&preferences.language) {
        return Err("That spelling dictionary is not installed on this device".into());
    }
    apply(&webview, &preferences).await?;
    let store = webview
        .app_handle()
        .store("spelling.json")
        .map_err(|e| e.to_string())?;
    store.set(
        "preferences",
        serde_json::to_value(&preferences).map_err(|e| e.to_string())?,
    );
    store.save().map_err(|e| e.to_string())?;
    Ok(SpellingSettings {
        preferences,
        languages: available,
        can_choose_language: cfg!(target_os = "linux"),
    })
}

async fn apply(webview: &Webview, preferences: &SpellingPreferences) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{WebContextExt, WebViewExt};
        let preferences = preferences.clone();
        let (send, receive) = tokio::sync::oneshot::channel();
        webview
            .with_webview(move |platform| {
                let result = platform
                    .inner()
                    .context()
                    .ok_or_else(|| "The spelling context is unavailable".to_string())
                    .map(|context| {
                        if preferences.language == "device" {
                            context.set_spell_checking_languages(&[]);
                        } else {
                            context.set_spell_checking_languages(&[&preferences.language]);
                        }
                        context.set_spell_checking_enabled(preferences.enabled);
                    });
                let _ = send.send(result);
            })
            .map_err(|e| e.to_string())?;
        receive.await.map_err(|e| e.to_string())?
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::{
            class, msg_send,
            rc::Retained,
            runtime::{AnyObject, Bool},
            sel,
        };
        let enabled = preferences.enabled;
        let (send, receive) = tokio::sync::oneshot::channel();
        webview
            .with_webview(move |platform| unsafe {
                let view = platform.inner().cast::<AnyObject>();
                let item: Retained<AnyObject> = msg_send![class!(NSMenuItem), new];
                let _: () = msg_send![&*item, setAction: sel!(toggleContinuousSpellChecking:)];
                let allowed: Bool = msg_send![view, validateUserInterfaceItem: &*item];
                let state: isize = msg_send![&*item, state];
                let result = if enabled && !allowed.as_bool() {
                    Err("Continuous spell checking is disabled by macOS".to_string())
                } else {
                    if (state != 0) != enabled {
                        let _: () = msg_send![view, toggleContinuousSpellChecking: std::ptr::null::<AnyObject>()];
                    }
                    Ok(())
                };
                let _ = send.send(result);
            })
            .map_err(|e| e.to_string())?;
        receive.await.map_err(|e| e.to_string())?
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (webview, preferences);
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
fn languages() -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn languages() -> Vec<String> {
    use std::ffi::{c_char, c_void, CStr};
    type Callback = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
    );
    unsafe extern "C" fn collect(
        tag: *const c_char,
        _: *const c_char,
        _: *const c_char,
        _: *const c_char,
        data: *mut c_void,
    ) {
        if !tag.is_null() {
            let found = &mut *data.cast::<Vec<String>>();
            found.push(CStr::from_ptr(tag).to_string_lossy().into_owned());
        }
    }
    let read = || -> Result<Vec<String>, Box<dyn std::error::Error>> {
        unsafe {
            let library = libloading::Library::new("libenchant-2.so.2")?;
            let init =
                library.get::<unsafe extern "C" fn() -> *mut c_void>(b"enchant_broker_init")?;
            let list = library.get::<unsafe extern "C" fn(*mut c_void, Callback, *mut c_void)>(
                b"enchant_broker_list_dicts",
            )?;
            let free = library.get::<unsafe extern "C" fn(*mut c_void)>(b"enchant_broker_free")?;
            let broker = init();
            if broker.is_null() {
                return Err("Spelling dictionaries are unavailable".into());
            }
            let mut found = Vec::<String>::new();
            list(broker, collect, (&mut found as *mut Vec<String>).cast());
            free(broker);
            found.sort();
            found.dedup();
            Ok(found)
        }
    };
    read().unwrap_or_else(|error| {
        log::warn!("Cannot list spelling dictionaries: {error}");
        Vec::new()
    })
}

const SUGGESTION_LIMIT: usize = 5;

#[derive(Serialize, Default)]
pub struct WordCheck {
    misspelled: bool,
    suggestions: Vec<String>,
}

fn stored_preferences(webview: &Webview) -> SpellingPreferences {
    webview
        .app_handle()
        .store("spelling.json")
        .ok()
        .and_then(|store| store.get("preferences"))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

fn checkable(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= 64
        && word.chars().any(char::is_alphabetic)
        && !word.chars().any(char::is_whitespace)
}

#[tauri::command]
pub async fn spelling_check_word(webview: Webview, word: String) -> Result<WordCheck, String> {
    let preferences = stored_preferences(&webview);
    if !preferences.enabled || !checkable(&word) {
        return Ok(WordCheck::default());
    }
    checker::check(&webview, &preferences.language, word).await
}

pub type Ranges = Vec<[u32; 2]>;

const BATCH_LIMIT: usize = 400;

fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

fn utf16_len(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

fn words(text: &str) -> Vec<(u32, u32, &str)> {
    let is_apostrophe = |c: char| c == '\'' || c == '\u{2019}';
    let is_word = |c: char| c.is_alphanumeric() || is_combining_mark(c) || is_apostrophe(c);
    let mut found = Vec::new();
    let mut units = 0u32;
    let mut start: Option<(usize, u32)> = None;
    let mut push = |from: usize, from_units: u32, to: usize, to_units: u32| {
        let word = &text[from..to];
        let trimmed_start = word.trim_start_matches(is_apostrophe);
        let lead = utf16_len(&word[..word.len() - trimmed_start.len()]);
        let trimmed = trimmed_start.trim_end_matches(is_apostrophe);
        let tail = utf16_len(&trimmed_start[trimmed.len()..]);
        if trimmed.chars().any(char::is_alphabetic) {
            found.push((from_units + lead, to_units - tail, trimmed));
        }
    };
    for (index, c) in text.char_indices() {
        match (is_word(c), start) {
            (true, None) => start = Some((index, units)),
            (false, Some((from, from_units))) => {
                push(from, from_units, index, units);
                start = None;
            }
            _ => {}
        }
        units += c.len_utf16() as u32;
    }
    if let Some((from, from_units)) = start {
        push(from, from_units, text.len(), units);
    }
    found
}

#[tauri::command]
pub async fn spelling_misspellings(
    webview: Webview,
    texts: Vec<String>,
) -> Result<Vec<Ranges>, String> {
    if texts.len() > BATCH_LIMIT {
        return Err("Too many paragraphs in one spelling check".into());
    }
    let preferences = stored_preferences(&webview);
    if !preferences.enabled {
        return Ok(vec![Vec::new(); texts.len()]);
    }
    checker::misspellings(&webview, &preferences.language, texts).await
}

#[tauri::command]
pub async fn spelling_learn_word(webview: Webview, word: String) -> Result<(), String> {
    if !checkable(&word) {
        return Err("That is not a word".into());
    }
    let preferences = stored_preferences(&webview);
    checker::learn(&webview, &preferences.language, word).await
}

#[tauri::command]
pub async fn spelling_ignore_word(webview: Webview, word: String) -> Result<(), String> {
    if !checkable(&word) {
        return Err("That is not a word".into());
    }
    let preferences = stored_preferences(&webview);
    checker::ignore(&webview, &preferences.language, word).await
}

#[cfg(target_os = "linux")]
mod checker {
    use super::{languages, WordCheck, SUGGESTION_LIMIT};
    use std::collections::HashSet;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::sync::{LazyLock, Mutex};
    use tauri::Webview;

    struct Dictionary {
        library: libloading::Library,
        broker: *mut c_void,
        dict: *mut c_void,
        requested: String,
    }

    // The broker and dictionary are only touched while the mutex is held.
    unsafe impl Send for Dictionary {}

    impl Drop for Dictionary {
        fn drop(&mut self) {
            unsafe {
                if let Ok(free_dict) = self
                    .library
                    .get::<unsafe extern "C" fn(*mut c_void, *mut c_void)>(
                        b"enchant_broker_free_dict",
                    )
                {
                    free_dict(self.broker, self.dict);
                }
                if let Ok(free) = self
                    .library
                    .get::<unsafe extern "C" fn(*mut c_void)>(b"enchant_broker_free")
                {
                    free(self.broker);
                }
            }
        }
    }

    struct State {
        dictionary: Option<Dictionary>,
        ignored: HashSet<String>,
    }

    static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
        Mutex::new(State {
            dictionary: None,
            ignored: HashSet::new(),
        })
    });

    fn locale_tags() -> Vec<String> {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty() && value != "C" && value != "POSIX")
            .unwrap_or_default();
        let tag = locale
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .to_string();
        let language = tag.split('_').next().unwrap_or_default().to_string();
        [tag, language]
            .into_iter()
            .filter(|tag| !tag.is_empty())
            .collect()
    }

    fn wanted_tags(language: &str) -> Vec<String> {
        let mut tags = if language == "device" {
            locale_tags()
        } else {
            vec![language.to_string()]
        };
        let installed = languages();
        tags.extend(
            installed
                .iter()
                .filter(|tag| tag.starts_with("en"))
                .cloned(),
        );
        tags.extend(installed);
        tags
    }

    fn open(language: &str) -> Result<Dictionary, String> {
        unsafe {
            let library =
                libloading::Library::new("libenchant-2.so.2").map_err(|e| e.to_string())?;
            let init = library
                .get::<unsafe extern "C" fn() -> *mut c_void>(b"enchant_broker_init")
                .map_err(|e| e.to_string())?;
            let exists = library
                .get::<unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int>(
                    b"enchant_broker_dict_exists",
                )
                .map_err(|e| e.to_string())?;
            let request = library
                .get::<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>(
                    b"enchant_broker_request_dict",
                )
                .map_err(|e| e.to_string())?;
            let free = library
                .get::<unsafe extern "C" fn(*mut c_void)>(b"enchant_broker_free")
                .map_err(|e| e.to_string())?;
            let broker = init();
            if broker.is_null() {
                return Err("Spelling dictionaries are unavailable".into());
            }
            for tag in wanted_tags(language) {
                let Ok(name) = CString::new(tag) else {
                    continue;
                };
                if exists(broker, name.as_ptr()) == 0 {
                    continue;
                }
                let dict = request(broker, name.as_ptr());
                if !dict.is_null() {
                    return Ok(Dictionary {
                        library,
                        broker,
                        dict,
                        requested: language.to_string(),
                    });
                }
            }
            free(broker);
            Err("No spelling dictionary is installed".into())
        }
    }

    fn with_dictionary<T>(
        language: &str,
        work: impl FnOnce(&Dictionary, &HashSet<String>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut state = STATE.lock().map_err(|e| e.to_string())?;
        let reusable = state
            .dictionary
            .as_ref()
            .is_some_and(|dictionary| dictionary.requested == language);
        if !reusable {
            state.dictionary = Some(open(language)?);
        }
        let state = &*state;
        work(
            state.dictionary.as_ref().expect("opened above"),
            &state.ignored,
        )
    }

    fn is_misspelled(dictionary: &Dictionary, word: &str) -> Result<bool, String> {
        unsafe {
            let check = dictionary
                .library
                .get::<unsafe extern "C" fn(*mut c_void, *const c_char, isize) -> c_int>(
                    b"enchant_dict_check",
                )
                .map_err(|e| e.to_string())?;
            Ok(check(
                dictionary.dict,
                word.as_ptr().cast::<c_char>(),
                word.len() as isize,
            ) > 0)
        }
    }

    fn check_word(dictionary: &Dictionary, word: &str) -> Result<WordCheck, String> {
        unsafe {
            let check = dictionary
                .library
                .get::<unsafe extern "C" fn(*mut c_void, *const c_char, isize) -> c_int>(
                    b"enchant_dict_check",
                )
                .map_err(|e| e.to_string())?;
            let suggest = dictionary
                .library
                .get::<unsafe extern "C" fn(
                    *mut c_void,
                    *const c_char,
                    isize,
                    *mut usize,
                ) -> *mut *mut c_char>(b"enchant_dict_suggest")
                .map_err(|e| e.to_string())?;
            let free_list = dictionary
                .library
                .get::<unsafe extern "C" fn(*mut c_void, *mut *mut c_char)>(
                    b"enchant_dict_free_string_list",
                )
                .map_err(|e| e.to_string())?;
            let bytes = word.as_bytes();
            let length = bytes.len() as isize;
            let pointer = bytes.as_ptr().cast::<c_char>();
            if check(dictionary.dict, pointer, length) <= 0 {
                return Ok(WordCheck::default());
            }
            let mut count = 0usize;
            let list = suggest(dictionary.dict, pointer, length, &mut count);
            let mut suggestions = Vec::new();
            if !list.is_null() {
                for index in 0..count.min(SUGGESTION_LIMIT) {
                    let entry = *list.add(index);
                    if !entry.is_null() {
                        suggestions.push(CStr::from_ptr(entry).to_string_lossy().into_owned());
                    }
                }
                free_list(dictionary.dict, list);
            }
            Ok(WordCheck {
                misspelled: true,
                suggestions,
            })
        }
    }

    fn remember(dictionary: &Dictionary, word: &str) -> Result<(), String> {
        unsafe {
            let add = dictionary
                .library
                .get::<unsafe extern "C" fn(*mut c_void, *const c_char, isize)>(b"enchant_dict_add")
                .map_err(|e| e.to_string())?;
            add(
                dictionary.dict,
                word.as_ptr().cast::<c_char>(),
                word.len() as isize,
            );
            Ok(())
        }
    }

    pub async fn check(
        _webview: &Webview,
        language: &str,
        word: String,
    ) -> Result<WordCheck, String> {
        let language = language.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            with_dictionary(&language, |dictionary, ignored| {
                if ignored.contains(&word) {
                    return Ok(WordCheck::default());
                }
                check_word(dictionary, &word)
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub(super) fn misspelled_ranges(
        language: &str,
        texts: &[String],
    ) -> Result<Vec<super::Ranges>, String> {
        with_dictionary(language, |dictionary, ignored| {
            let mut known = std::collections::HashMap::<&str, bool>::new();
            texts
                .iter()
                .map(|text| {
                    let mut ranges = Vec::new();
                    for (from, to, word) in super::words(text) {
                        if ignored.contains(word) {
                            continue;
                        }
                        let wrong = match known.get(word) {
                            Some(wrong) => *wrong,
                            None => {
                                let wrong = is_misspelled(dictionary, word)?;
                                known.insert(word, wrong);
                                wrong
                            }
                        };
                        if wrong {
                            ranges.push([from, to]);
                        }
                    }
                    Ok(ranges)
                })
                .collect()
        })
    }

    pub async fn misspellings(
        _webview: &Webview,
        language: &str,
        texts: Vec<String>,
    ) -> Result<Vec<super::Ranges>, String> {
        let language = language.to_string();
        tauri::async_runtime::spawn_blocking(move || misspelled_ranges(&language, &texts))
            .await
            .map_err(|e| e.to_string())?
    }

    pub(super) fn ignored_count() -> usize {
        STATE.lock().map(|state| state.ignored.len()).unwrap_or(0)
    }

    pub async fn learn(_webview: &Webview, language: &str, word: String) -> Result<(), String> {
        let language = language.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            with_dictionary(&language, |dictionary, _| remember(dictionary, &word))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    pub async fn ignore(_webview: &Webview, _language: &str, word: String) -> Result<(), String> {
        STATE
            .lock()
            .map_err(|e| e.to_string())?
            .ignored
            .insert(word);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod checker {
    use super::{WordCheck, SUGGESTION_LIMIT};
    use objc2::{
        class, msg_send,
        rc::Retained,
        runtime::{AnyObject, Bool},
    };
    use objc2_foundation::{NSArray, NSRange, NSString};
    use tauri::{Manager, Webview};

    const NOT_FOUND: usize = isize::MAX as usize;

    async fn on_main<T: Send + 'static>(
        webview: &Webview,
        work: impl FnOnce(&AnyObject) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (send, receive) = tokio::sync::oneshot::channel();
        webview
            .app_handle()
            .run_on_main_thread(move || {
                let caught = objc2::exception::catch(std::panic::AssertUnwindSafe(|| unsafe {
                    let checker: *mut AnyObject =
                        msg_send![class!(NSSpellChecker), sharedSpellChecker];
                    work(&*checker)
                }));
                let _ = send.send(caught.map_err(|exception| {
                    let reason = exception
                        .map(|exception| exception.to_string())
                        .unwrap_or_default();
                    log::error!("NSSpellChecker raised an exception: {reason}");
                    "The spelling checker failed".to_string()
                }));
            })
            .map_err(|e| e.to_string())?;
        receive.await.map_err(|e| e.to_string())?
    }

    fn document_tag() -> isize {
        static TAG: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
        *TAG.get_or_init(|| unsafe { msg_send![class!(NSSpellChecker), uniqueSpellDocumentTag] })
    }

    pub async fn check(
        webview: &Webview,
        _language: &str,
        word: String,
    ) -> Result<WordCheck, String> {
        on_main(webview, move |checker| unsafe {
            let text = NSString::from_str(&word);
            let tag = document_tag();
            let found: NSRange = msg_send![
                checker,
                checkSpellingOfString: &*text,
                startingAt: 0isize,
                language: std::ptr::null::<NSString>(),
                wrap: Bool::NO,
                inSpellDocumentWithTag: tag,
                wordCount: std::ptr::null_mut::<isize>()
            ];
            if found.location == NOT_FOUND || found.length == 0 {
                return WordCheck::default();
            }
            let guesses: Option<Retained<NSArray<NSString>>> = msg_send![
                checker,
                guessesForWordRange: NSRange::new(0, text.length()),
                inString: &*text,
                language: std::ptr::null::<NSString>(),
                inSpellDocumentWithTag: tag
            ];
            let suggestions = guesses
                .map(|guesses| {
                    guesses
                        .iter()
                        .take(SUGGESTION_LIMIT)
                        .map(|guess| guess.to_string())
                        .collect()
                })
                .unwrap_or_default();
            WordCheck {
                misspelled: true,
                suggestions,
            }
        })
        .await
    }

    pub async fn misspellings(
        webview: &Webview,
        _language: &str,
        texts: Vec<String>,
    ) -> Result<Vec<super::Ranges>, String> {
        on_main(webview, move |checker| unsafe {
            let tag = document_tag();
            texts
                .iter()
                .map(|text| {
                    let string = NSString::from_str(text);
                    let length = string.length();
                    let mut ranges = Vec::new();
                    let mut start = 0usize;
                    while start < length {
                        let found: NSRange = msg_send![
                            checker,
                            checkSpellingOfString: &*string,
                            startingAt: start as isize,
                            language: std::ptr::null::<NSString>(),
                            wrap: Bool::NO,
                            inSpellDocumentWithTag: tag,
                            wordCount: std::ptr::null_mut::<isize>()
                        ];
                        if found.location == NOT_FOUND || found.length == 0 {
                            break;
                        }
                        let end = found.location + found.length;
                        ranges.push([found.location as u32, end as u32]);
                        start = end;
                    }
                    ranges
                })
                .collect()
        })
        .await
    }

    pub async fn learn(webview: &Webview, _language: &str, word: String) -> Result<(), String> {
        on_main(webview, move |checker| unsafe {
            let text = NSString::from_str(&word);
            let _: () = msg_send![checker, learnWord: &*text];
        })
        .await
    }

    pub async fn ignore(webview: &Webview, _language: &str, word: String) -> Result<(), String> {
        on_main(webview, move |checker| unsafe {
            let text = NSString::from_str(&word);
            let _: () =
                msg_send![checker, ignoreWord: &*text, inSpellDocumentWithTag: document_tag()];
        })
        .await
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod checker {
    use super::WordCheck;
    use tauri::Webview;

    pub async fn check(
        _webview: &Webview,
        _language: &str,
        _word: String,
    ) -> Result<WordCheck, String> {
        Ok(WordCheck::default())
    }

    pub async fn misspellings(
        _webview: &Webview,
        _language: &str,
        texts: Vec<String>,
    ) -> Result<Vec<super::Ranges>, String> {
        Ok(vec![Vec::new(); texts.len()])
    }

    pub async fn learn(_webview: &Webview, _language: &str, _word: String) -> Result<(), String> {
        Err("Spelling is handled by the keyboard on this device".into())
    }

    pub async fn ignore(_webview: &Webview, _language: &str, _word: String) -> Result<(), String> {
        Err("Spelling is handled by the keyboard on this device".into())
    }
}

#[cfg(test)]
mod tests {
    use super::words;

    #[cfg(target_os = "linux")]
    #[test]
    fn checking_a_word_writes_it_nowhere() {
        fn holds(dir: &std::path::Path, needle: &[u8]) -> bool {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    let path = entry.path();
                    if path.is_dir() {
                        holds(&path, needle)
                    } else {
                        std::fs::read(&path).is_ok_and(|bytes| {
                            bytes.windows(needle.len()).any(|window| window == needle)
                        })
                    }
                })
        }
        let base = |name: &str, fallback: &str| {
            std::env::var_os(name)
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| std::path::Path::new(&home).join(fallback))
                })
        };
        let watched: Vec<_> = [
            base("XDG_CONFIG_HOME", ".config"),
            base("XDG_DATA_HOME", ".local/share"),
            base("XDG_CACHE_HOME", ".cache"),
        ]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("enchant"))
        .collect();
        let secret: String = format!("zqx{}vaultzq", std::process::id())
            .chars()
            .map(|c| {
                c.to_digit(10)
                    .map_or(c, |digit| (b'a' + digit as u8) as char)
            })
            .collect();
        let Ok(ranges) = super::checker::misspelled_ranges("device", &[format!("a {secret} here")])
        else {
            return;
        };
        assert_eq!(ranges, vec![vec![[2, 2 + secret.len() as u32]]]);
        for dir in &watched {
            assert!(
                !holds(dir, secret.as_bytes()),
                "{} holds the word",
                dir.display()
            );
        }
        assert_eq!(super::checker::ignored_count(), 0);
    }

    #[test]
    fn words_are_found_in_utf16_units_without_edge_apostrophes() {
        let found = words("say ‘helo’, it's 42 wrold—naïve 日本 😀teh cafe\u{301}");
        let spans: Vec<_> = found
            .iter()
            .map(|(from, to, word)| (*from, *to, *word))
            .collect();
        assert_eq!(
            spans,
            vec![
                (0, 3, "say"),
                (5, 9, "helo"),
                (12, 16, "it's"),
                (20, 25, "wrold"),
                (26, 31, "naïve"),
                (32, 34, "日本"),
                (37, 40, "teh"),
                (41, 46, "cafe\u{301}"),
            ]
        );
    }
}
