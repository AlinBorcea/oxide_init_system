use core::{ffi::CStr, num::NonZeroU16};
use libc::{size_t, c_void};

use crate::data::pager::pager::Handle;

pub(super) struct PagerData {
    pages: *mut Option<PageCStr>,
    positions: *mut PositionInPager,
    page_size: u16,
    page_length: u8,
    page_capacity: u8,
    page_resize_by: u8,
    position_length: u16,
    position_capacity: u16,
    position_resize_by: u8,
    maximum_str_size: u16,
}

#[derive(Clone, Copy)]
struct PositionInPager {
    page: u8,
    position_on_page: PositionOnPage
}

pub(super) fn pager_data_new(number_of_pages: u8, page_size: u16, maximum_str_size: u16, 
    position_capacity: u16, position_resize_by: u8, page_resize_by: u8) -> Option<PagerData> {

    let pages_size_bytes = core::mem::size_of::<Option<PageCStr>>();
    let raw_pages = unsafe { 
        libc::malloc(pages_size_bytes * (number_of_pages as usize)) as *mut Option<PageCStr> 
    };
    if raw_pages.is_null() {
        return None;
    }

    let positions_size = core::mem::size_of::<PositionInPager>();
    let raw_positions = unsafe { libc::malloc(positions_size * position_capacity as usize) as *mut PositionInPager };
    if raw_positions.is_null() {
        unsafe { libc::free(raw_pages as *mut c_void); }
        return None;
    }

    for index in 0..number_of_pages {
        let new_page = page_new(page_size);
        unsafe { raw_pages.add(index as usize).write(new_page); }
    }

    Some(PagerData {
        pages: raw_pages,
        positions: raw_positions,
        page_size: page_size,
        page_length: 0,
        page_capacity: number_of_pages,
        page_resize_by: page_resize_by,
        position_length: 0,
        position_capacity: position_capacity,
        position_resize_by: position_resize_by,
        maximum_str_size: maximum_str_size,
    })
}

pub(super) fn resize_pages(pd: &mut PagerData) -> bool {
    let pages_size_bytes = core::mem::size_of::<Option<PageCStr>>();
    let new_buffer = unsafe { libc::realloc(pd.pages as *mut c_void, 
        pages_size_bytes * (pd.page_capacity + pd.page_resize_by) as usize) 
    };

    if new_buffer.is_null() {
        return false;
    }

    let old_capacity = pd.page_capacity;
    pd.pages = new_buffer as *mut Option<PageCStr>;
    pd.page_capacity += pd.page_resize_by;

    for index in old_capacity..pd.page_capacity {
        let page = page_new(pd.page_size);
        if page.is_none() {
            return false;
        }
        unsafe { pd.pages.add(index as usize).write(page); }
    }

    true
}

pub(super) fn resize_positions(pd: &mut PagerData) -> bool {
    let position_size = core::mem::size_of::<PositionInPager>();
    let new_bufer = unsafe { libc::realloc(pd.positions as *mut c_void, 
        position_size * (pd.position_capacity as usize + pd.position_resize_by as usize)) 
    };
    if new_bufer.is_null() {
        return false;
    }

    pd.positions = new_bufer as *mut PositionInPager;
    pd.position_capacity += pd.position_resize_by as u16;
    true
}

pub(super) fn lookup_str(pd: &PagerData, str: &CStr) -> Option<Handle> {
    for index in 0..pd.position_length {
        let position = unsafe { pd.positions.add(index as usize).read() };
        let page = unsafe { pd.pages.add(position.page as usize).read().unwrap() };
        let stored_str = page_find(&page, &position.position_on_page);

        if unsafe { libc::strcmp(stored_str.as_ptr(), str.as_ptr()) } == 0  {
            return Some(Handle::new(NonZeroU16::new(index+1).unwrap()));
        }
    }
    None
}

pub(super) fn pager_data_delete(pd: &mut PagerData) {
    for index in 0..pd.page_capacity {
        let page = unsafe { pd.pages.add(index as usize).read() };
        if let None = page {
            continue;
        }

        page_delete(&page.unwrap());
    }
    unsafe { libc::free(pd.pages as *mut c_void); }
    unsafe { libc::free(pd.positions as *mut c_void); }
}

pub(super) fn append(pd: &mut PagerData, str: &CStr) -> Option<Handle> {
    if str.count_bytes() > pd.maximum_str_size as usize {
        return None;
    }

    if pd.page_length >= pd.page_capacity && pd.page_capacity < 255 {
        if !resize_pages(pd) {
            return None;
        }
    }

    if pd.position_length >= pd.position_capacity {
        if !resize_positions(pd){
            return None;
        }
    }

    for index in pd.page_length..pd.page_capacity {
            
        let page_ptr = unsafe { pd.pages.add(index as usize) };
        let page_optional = unsafe { &mut *page_ptr };
        if let None = page_optional {
            continue;
        }

        let page = page_optional.as_mut().unwrap();
        let position_on_page = page_add(page, str);
        if let None = position_on_page {
            pd.page_length = index + 1;
            continue;
        }

        let position = PositionInPager {
            page: index,
            position_on_page: position_on_page.unwrap()
        };

        unsafe { pd.positions.add(pd.position_length as usize).write(position) };
        pd.position_length += 1;

        return Some(Handle::new(NonZeroU16::new(pd.position_length).unwrap()));
    }

    if pd.page_capacity < 255 {
        return append(pd, str);
    }

    None
}

pub(super) fn find<'a>(pd: &'a PagerData, handle: &Handle) -> &'a CStr {
    let position_raw = unsafe { pd.positions.add((handle.value().get()-1) as usize) };
    let position = unsafe { *position_raw };
    let page_ptr = unsafe { pd.pages.add(position.page as usize) }; 
    let page_optional = unsafe { &*page_ptr };
    let page = page_optional.as_ref().unwrap();
    page_find(page, &position.position_on_page)
}

// <--- PageCStr --->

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