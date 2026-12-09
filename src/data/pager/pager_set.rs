use core::ffi::CStr;

use crate::data::pager::pager::{Pager, Handle};
use crate::data::pager::internal;

pub struct PagerSet {
    pager_data: internal::PagerData,
}

impl PagerSet {
    pub fn new(number_of_pages: u8, page_size: u16, maximum_str_size: u16, 
        position_capacity: u16, position_resize_by: u8, page_resize_by: u8) -> Option<Self> {
        match internal::pager_data_new(number_of_pages, page_size, maximum_str_size, 
            position_capacity, position_resize_by, page_resize_by) {
            Some(pd) => Some(PagerSet { pager_data: pd }),
            None => None
        }
    }
}

impl Drop for PagerSet {
    fn drop(&mut self) {
        internal::pager_data_delete(&mut self.pager_data);
    }
}

impl Pager for PagerSet {
    fn append(&mut self, str: &CStr) -> Option<Handle> {
        match internal::lookup_str(&self.pager_data, str) {
            Some(h) => Some(h),
            None => internal::append(&mut self.pager_data, str),
        }
    }

    fn find(&self, handle: &Handle) -> &CStr {
        internal::find(&self.pager_data, handle)
    }
}