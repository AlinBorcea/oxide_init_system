use core::{ffi::CStr, num::NonZeroU16};

pub trait Pager {
    fn append(&mut self, str: &CStr) -> Option<Handle>;
    fn find(&self, handle: &Handle) -> &CStr;
}

pub trait SlicePager {
    fn append(&mut self, handles: &[Handle]) -> Option<Handle>;
    fn find(&self, handle: &Handle) -> &[Handle];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(NonZeroU16);

impl Handle {
    pub(crate) fn new(val: NonZeroU16) -> Self {
        Handle(val)
    }

    pub(crate) fn value(&self) -> NonZeroU16 {
        self.0
    }
}