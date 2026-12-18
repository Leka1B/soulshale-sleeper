//! Counts allocations on the calling thread for the tick allocation tests.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Probe;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

fn record() {
    let _ = ALLOCS.try_with(|count| count.set(count.get().saturating_add(1)));
}

// SAFETY: every method forwards the caller's valid allocation arguments to `System`.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record();
        // SAFETY: delegates to the system allocator with the caller's layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record();
        // SAFETY: delegates to the system allocator with the caller's layout.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: delegates to the system allocator with the caller's pointer and layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record();
        // SAFETY: delegates to the system allocator with the caller's arguments.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Probe = Probe;

pub fn reset() {
    ALLOCS.with(|count| count.set(0));
}

pub fn count() -> usize {
    ALLOCS.with(Cell::get)
}
