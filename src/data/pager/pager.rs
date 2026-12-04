use core::ffi::CStr;

pub trait Pager {
    fn append(&mut self, str: &CStr) -> Option<Handle>;
    fn find(&self, handle: &Handle) -> &CStr;
}

pub trait SlicePager {
    fn append(&mut self, handles: &[Handle]) -> Option<Handle>;
    fn find(&self, handle: &Handle) -> &[Handle];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(u16);

impl Handle {
    pub(crate) fn new(val: u16) -> Self {
        Handle(val)
    }

    pub(crate) fn value(&self) -> u16 {
        self.0
    }
}