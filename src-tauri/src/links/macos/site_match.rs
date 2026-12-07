use std::ffi::{c_char, CStr};

use crate::links::browser::sites::key_for_host;
use crate::links::browser::BrowserSiteScope;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum SiteMatch {
    Unrelated,
    Target,
    Unsupported,
}

pub(super) fn registrable_target(value: &str) -> bool {
    key_for_host(value)
        .is_ok_and(|site| site.key == value && site.scope == BrowserSiteScope::RegistrableSite)
}

fn classify(host: &str, target: &str) -> SiteMatch {
    if !registrable_target(target) {
        return SiteMatch::Unsupported;
    }
    let Ok(site) = key_for_host(host) else {
        return SiteMatch::Unsupported;
    };
    if site.key == target {
        return if site.scope == BrowserSiteScope::RegistrableSite {
            SiteMatch::Target
        } else {
            SiteMatch::Unsupported
        };
    }
    if target
        .strip_suffix(&site.key)
        .is_some_and(|prefix| prefix.ends_with('.'))
    {
        return SiteMatch::Unsupported;
    }
    SiteMatch::Unrelated
}

pub(super) unsafe extern "C" fn native_site_match(
    host: *const c_char,
    target: *const c_char,
) -> u32 {
    if host.is_null() || target.is_null() {
        return SiteMatch::Unsupported as u32;
    }
    let (Ok(host), Ok(target)) = (
        CStr::from_ptr(host).to_str(),
        CStr::from_ptr(target).to_str(),
    ) else {
        return SiteMatch::Unsupported as u32;
    };
    std::panic::catch_unwind(|| classify(host, target)).unwrap_or(SiteMatch::Unsupported) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registrable_site_includes_its_subdomains_without_matching_neighbors() {
        for host in ["example.com", ".Login.EXAMPLE.com.", "assets.example.com"] {
            assert_eq!(classify(host, "example.com"), SiteMatch::Target);
        }
        for host in ["other.com", "example.com.other.com", "notexample.com"] {
            assert_eq!(classify(host, "example.com"), SiteMatch::Unrelated);
        }
        for host in ["bücher.de", "www.bücher.de", "xn--bcher-kva.de"] {
            assert_eq!(classify(host, "xn--bcher-kva.de"), SiteMatch::Target);
        }
    }

    #[test]
    fn private_suffix_tenants_remain_separate_and_coarser_records_are_refused() {
        assert_eq!(
            classify("mdn.github.io", "mdn.github.io"),
            SiteMatch::Target
        );
        assert_eq!(
            classify("googlechrome.github.io", "mdn.github.io"),
            SiteMatch::Unrelated
        );
        for (host, target) in [("github.io", "mdn.github.io"), ("co.uk", "example.co.uk")] {
            assert_eq!(classify(host, target), SiteMatch::Unsupported);
        }
    }

    #[test]
    fn exact_hosts_noncanonical_targets_and_invalid_records_are_refused() {
        for target in [
            "127.0.0.1",
            "localhost",
            "github.io",
            "EXAMPLE.com",
            "example.com.",
        ] {
            assert!(!registrable_target(target));
            assert_eq!(classify(target, target), SiteMatch::Unsupported);
        }
        for host in ["", "..example.com", "example.com/path", "user@example.com"] {
            assert_eq!(classify(host, "example.com"), SiteMatch::Unsupported);
        }
    }

    #[test]
    fn the_native_callback_refuses_invalid_strings() {
        let target = std::ffi::CString::new("example.com").unwrap();
        let invalid = std::ffi::CString::new(vec![255]).unwrap();
        unsafe {
            assert_eq!(native_site_match(std::ptr::null(), target.as_ptr()), 2);
            assert_eq!(native_site_match(invalid.as_ptr(), target.as_ptr()), 2);
        }
    }
}
