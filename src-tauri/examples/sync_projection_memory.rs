use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use app_lib::aggregate::{MemoryAggregateV1, Package, RemovedTagRecord, MAX_ENCODED_BYTES};

struct CountingAllocator;
static TRACKING: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn allocated(bytes: usize) {
    if TRACKING.load(Ordering::Relaxed) {
        let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
        PEAK.fetch_max(live, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = System.alloc(layout);
        if !pointer.is_null() {
            allocated(layout.size());
        }
        pointer
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        if TRACKING.load(Ordering::Relaxed) {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        }
        System.dealloc(pointer, layout);
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let new_pointer = System.realloc(pointer, layout, size);
        if !new_pointer.is_null() && TRACKING.load(Ordering::Relaxed) {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            allocated(size);
        }
        new_pointer
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn template() -> MemoryAggregateV1 {
    serde_json::from_value(serde_json::json!({
        "memory": {"id":"measurement", "kind":"note", "title":null, "body":null, "description":null,
            "source_url":null,"source_kind":null,"payload_json":null,"is_pinned":false,
            "created_at":1,"updated_at":1,"deleted_at":null,"date_at":1,"date_source":"saved"},
        "tags":[],"removed_tags":[],"files":[],"attachments":[],"voice":null,"signals":[],
        "todo":null,"task_items":[],"counter":null,"counter_entries":[],"schedules":[],
        "reset_events":[],"outgoing_links":[],"space_memberships":[],"space_layouts":[]
    }))
    .unwrap()
}

fn measure(name: &str, mut aggregate: MemoryAggregateV1) {
    let initial = aggregate.encode().unwrap().len();
    aggregate.memory.body = Some("x".repeat(MAX_ENCODED_BYTES - initial - 1024));
    let bytes = aggregate.encode().unwrap();
    drop(aggregate);
    LIVE.store(0, Ordering::Relaxed);
    PEAK.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);
    let decoded = MemoryAggregateV1::decode(&bytes).unwrap();
    serde_json::to_writer(std::io::sink(), &decoded).unwrap();
    drop(decoded);
    TRACKING.store(false, Ordering::SeqCst);
    let peak = PEAK.load(Ordering::Relaxed);
    let reservation = bytes.len() * 8 + 64 * 1024;
    println!(
        "{}",
        serde_json::json!({"case":name,"encoded":bytes.len(),"peak_heap":peak,"reservation":reservation,"within_reservation":peak<=reservation,"live_after":LIVE.load(Ordering::Relaxed)})
    );
    assert_eq!(LIVE.load(Ordering::Relaxed), 0);
    assert!(peak <= reservation);
}

fn main() {
    measure("near-limit-text", template());
    let mut rows = template();
    rows.removed_tags = (0..100_000)
        .map(|index| RemovedTagRecord {
            tag_key: format!("tag-{index:06}"),
            removed_at: 1,
        })
        .collect();
    measure("near-limit-many-small-rows", rows);
}
