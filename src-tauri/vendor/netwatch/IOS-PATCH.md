# iOS route constants

Source: crates.io netwatch 0.19.3 (MIT / Apache-2.0; see LICENSE files). On iOS only, three BSD modules import a local re-export of libc plus the missing XNU routing constants from `net/route.h` (Xcode 27.1 SDK). No code or values change for macOS, Android or other platforms. The upstream BSD implementation already targets iOS; libc 0.2.190 omits these constants there. Remove this patch when upstream supports the missing iOS constants.
