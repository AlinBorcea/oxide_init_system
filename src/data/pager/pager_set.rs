use core::ffi::CStr;
use libc::{c_void};

use crate::{Pager, pager::Handle};
use crate::data::pager::internal::*;

pub struct PagerSet {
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
pub struct PositionInPager {
    page: u8,
    position_on_page: PositionOnPage
}

impl PagerSet {
    pub fn new(number_of_pages: u8, page_size: u16, maximum_str_size: u16, 
        position_capacity: u16, position_resize_by: u8, page_resize_by: u8) -> Option<Self> {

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

        Some(Self {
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

    fn resize_pages(&mut self) -> bool {
        let pages_size_bytes = core::mem::size_of::<Option<PageCStr>>();
        let new_buffer = unsafe { libc::realloc(self.pages as *mut c_void, 
            pages_size_bytes * (self.page_capacity + self.page_resize_by) as usize) 
        };

        if new_buffer.is_null() {
            return false;
        }

        let old_capacity = self.page_capacity;
        self.pages = new_buffer as *mut Option<PageCStr>;
        self.page_capacity += self.page_resize_by;

        for index in old_capacity..self.page_capacity {
            let page = page_new(self.page_size);
            if page.is_none() {
                return false;
            }
            unsafe { self.pages.add(index as usize).write(page); }
        }

        true
    }

    fn resize_positions(&mut self) -> bool {
        let position_size = core::mem::size_of::<PositionInPager>();
        let new_bufer = unsafe { libc::realloc(self.positions as *mut c_void, 
            position_size * (self.position_capacity as usize + self.position_resize_by as usize)) 
        };
        if new_bufer.is_null() {
            return false;
        }

        self.positions = new_bufer as *mut PositionInPager;
        self.position_capacity += self.position_resize_by as u16;
        true
    }

    fn lookup_str(&self, str: &CStr) -> Option<Handle> {
        for index in 0..self.position_length {
            let position = unsafe { self.positions.add(index as usize).read() };
            let page = unsafe { self.pages.add(position.page as usize).read().unwrap() };
            let stored_str = page_find(&page, &position.position_on_page);

            if unsafe { libc::strcmp(stored_str.as_ptr(), str.as_ptr()) } == 0  {
                return Some(Handle::new(index));
            }
        }

        None
    }

}

impl Drop for PagerSet {
    fn drop(&mut self) {
        for index in 0..self.page_capacity {
            let page = unsafe { self.pages.add(index as usize).read() };
            if let None = page {
                continue;
            }

            page_delete(&page.unwrap());
        }
        unsafe { libc::free(self.pages as *mut c_void); }
        unsafe { libc::free(self.positions as *mut c_void); }
    }
}

impl Pager for PagerSet {
    fn append(&mut self, str: &CStr) -> Option<Handle> {
        if str.count_bytes() > self.maximum_str_size as usize {
            return None;
        }

        if let Some(handle) = self.lookup_str(str) {
            return Some(handle);
        }

        if self.page_length >= self.page_capacity && self.page_capacity < 255 {
            if !self.resize_pages() {
                return None;
            }
        }

        if self.position_length >= self.position_capacity {
            if !self.resize_positions() {
                return None;
            }
        }

        for index in self.page_length..self.page_capacity {
            
            let page_ptr = unsafe { self.pages.add(index as usize) };
            let page_optional = unsafe { &mut *page_ptr };
            if let None = page_optional {
                continue;
            }

            let page = page_optional.as_mut().unwrap();
            let position_on_page = page_add(page, str);
            if let None = position_on_page {
                self.page_length = index + 1;
                continue;
            }

            let position = PositionInPager {
                page: index,
                position_on_page: position_on_page.unwrap()
            };

            unsafe { self.positions.add(self.position_length as usize).write(position) };
            self.position_length += 1;

            return Some(Handle::new(self.position_length-1));
        }

        if self.page_capacity < 255 {
            return self.append(str);
        }

        None
    }

    fn find(&self, handle: &Handle) -> &CStr {
        let position_raw = unsafe { self.positions.add(handle.value() as usize) };
        let position = unsafe { *position_raw };
        let page_ptr = unsafe { self.pages.add(position.page as usize) }; 
        let page_optional = unsafe { &*page_ptr };
        let page = page_optional.as_ref().unwrap();
        page_find(page, &position.position_on_page)
    }

}