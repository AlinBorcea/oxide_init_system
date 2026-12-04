use core::ffi::{CStr};
use libc::{size_t, c_void};

pub(super) struct PageCStr {
    raw_ptr: *mut u8,
    length: u16,
    capacity: u16
}

#[derive(Clone, Copy)]
pub(super) struct PositionOnPage {
    pub(super) index: u16,
}

pub(super) fn page_new(size: u16) -> Option<PageCStr> {
    let raw_ptr = unsafe { libc::malloc(size as size_t) as *mut u8 };
    if raw_ptr.is_null() {
        return None;
    }

    Some(PageCStr {
        raw_ptr: raw_ptr,
        length: 0,
        capacity: size
    })
}

pub(super) fn page_delete(page: &PageCStr) {
    unsafe { libc::free(page.raw_ptr as *mut c_void); }
}

pub(super) fn page_add(page: &mut PageCStr, str: &CStr) -> Option<PositionOnPage> {
    if !page_has_room(page, str) {
        return None;
    }

    let bytes = str.to_bytes_with_nul();
    let bytes_len = bytes.len() as u16;

    let start_index = page.length;
    
    unsafe {
        let ptr = page.raw_ptr.add(page.length as usize);
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
    }

    page.length += bytes_len;
    Some(PositionOnPage { 
        index: start_index,
    })
}

pub(super) fn page_find<'a>(page: &'a PageCStr, position: &PositionOnPage) -> &'a CStr {
    let raw = unsafe { page.raw_ptr.add(position.index as usize) };
    unsafe { CStr::from_ptr(raw as *const i8) }
}

pub(super) fn page_has_room(page: &PageCStr, str: &CStr) -> bool {
    // bytes needed <= bytes available
    str.count_bytes() + 1 <= (page.capacity - page.length) as usize
}