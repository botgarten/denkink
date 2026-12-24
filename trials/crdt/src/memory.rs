//! Counts what is allocated, so that memory is exact and not what the system happens to have given.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

fn more(n: usize) {
    let now = NOW.fetch_add(n, Relaxed) + n;
    MOST.fetch_max(now, Relaxed);
    // The measurements stop before that. This is for a single change that takes too much.
    if now > 14_000_000_000 {
        std::process::abort();
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        more(l.size());
        unsafe { System.alloc(l) }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        more(l.size());
        unsafe { System.alloc_zeroed(l) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        NOW.fetch_sub(l.size(), Relaxed);
        more(size);
        unsafe { System.realloc(p, l, size) }
    }
}

pub fn now() -> usize {
    NOW.load(Relaxed)
}

/// The most since the last call.
pub fn most() -> usize {
    MOST.swap(now(), Relaxed)
}
