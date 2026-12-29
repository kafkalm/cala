//! A full Metal readback or large bitmap can dwarf the rest of the UI.
//! Keep these transient buffers out of the macOS malloc large-object cache.
use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr;

#[global_allocator]
static ALLOCATOR: Desktop = Desktop;

struct Desktop;

fn mapped(layout: Layout) -> bool {
    // Anonymous mappings are page aligned on both Intel and Apple Silicon.
    layout.size() >= 1024 * 1024 && layout.align() <= 4096
}

// SAFETY: all allocation/deallocation decisions depend on the caller's
// original layout alone. mmap returns zero-filled, page-aligned, private
// storage. No bookkeeping uses this allocator or shares mutable state.
unsafe impl GlobalAlloc for Desktop {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !mapped(layout) {
            return unsafe { System.alloc(layout) };
        }
        let p = unsafe {
            libc::mmap(
                ptr::null_mut(),
                layout.size(),
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if p == libc::MAP_FAILED {
            ptr::null_mut()
        } else {
            p.cast()
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if mapped(layout) {
            unsafe { self.alloc(layout) }
        } else {
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        if mapped(layout) {
            unsafe { libc::munmap(p.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(p, layout) }
        }
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, len: usize) -> *mut u8 {
        // SAFETY: GlobalAlloc::realloc requires a valid new layout.
        let next = unsafe { Layout::from_size_align_unchecked(len, layout.align()) };
        if !mapped(layout) && !mapped(next) {
            return unsafe { System.realloc(p, layout, len) };
        }
        let new = unsafe { self.alloc(next) };
        if !new.is_null() {
            unsafe {
                ptr::copy_nonoverlapping(p, new, layout.size().min(len));
                self.dealloc(p, layout);
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_across_the_mapping_boundary() {
        let mut data = Vec::from([0x31_u8; 113]);
        for len in [145, 1_048_576, 1_650_037, 1_048_575, 113] {
            data.resize(len, 0x31);
            data.shrink_to_fit();
            assert!(data.iter().all(|byte| *byte == 0x31));
        }
    }

    #[test]
    fn zeroed_pages_and_overaligned_storage() {
        for align in [1, 4096, 32768] {
            let layout = Layout::from_size_align(1_048_583, align).unwrap();
            assert_eq!(mapped(layout), align <= 4096);
            // SAFETY: only read the initialized payload, then release it
            // with the same layout before moving on to the next alignment.
            unsafe {
                let p = ALLOCATOR.alloc_zeroed(layout);
                assert!(!p.is_null() && p.addr().is_multiple_of(align));
                for i in [0, layout.size() / 2, layout.size() - 1] {
                    assert_eq!(p.add(i).read(), 0);
                    p.add(i).write(1);
                }
                ALLOCATOR.dealloc(p, layout);
            }
        }
    }
}
