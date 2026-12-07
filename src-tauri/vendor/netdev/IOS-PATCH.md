# iOS IPv6 flags ABI patch

Source: crates.io `netdev` 0.46.3, MIT (see LICENSE).

Only `src/os/darwin/ipv6_addr_flags.rs` differs functionally. libc 0.2.190 exposes `in6_ifreq` only for macOS, while netdev calls it for iOS too. On iOS, declare the same XNU ioctl request ABI locally; macOS continues to use libc. The request's 288-byte size is checked at compile time; its 272-byte union is represented by the two fields this ioctl uses and an aligned storage member. No flags or interfaces are discarded. Reference: Apple's XNU `bsd/netinet6/in6_var.h`, `struct in6_ifreq` and `SIOCGIFAFLAG_IN6` (0xC1206949).

Remove the Cargo patch once an upstream netdev release exposes this ABI on iOS. Do not edit the global Cargo registry: a fresh checkout must reproduce the fix.
