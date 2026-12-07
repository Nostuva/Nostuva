# iOS optional memory-area path

Source: crates.io mmap-rs 0.7.0 (MIT / Apache-2.0, licenses included). iOS already uses the macOS Mach mapping backend upstream, but proc_regionfilename is absent on iOS. On iOS only, leave MemoryArea.path as None instead of invoking this unavailable libproc function. Mapping, protections, iteration and other platforms are unchanged. Nokozu uses HNSW in memory, not this optional backing-path lookup.
