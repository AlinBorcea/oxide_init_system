use core::ffi::{CStr, c_int};

use libc::dirent;

pub struct DirEntry {
    pub filename: [u8;256],
    pub written: u8,
}

pub struct DirGuard {
    dir: *mut libc::DIR,
}

impl Drop for DirGuard {
    fn drop(&mut self) {
        unsafe { libc::closedir(self.dir); }
    }
}

pub fn open_dir(dirpath: &CStr) -> Option<DirGuard> {
    let dir_ptr = unsafe { libc::opendir(dirpath.as_ptr()) };
    if dir_ptr.is_null() {
        return None;
    }

    Some(DirGuard { dir: dir_ptr })
}

pub fn read_dir_entry(dir_guard: &mut DirGuard, entry: &mut DirEntry) -> c_int {
    unsafe { *libc::__errno_location() = 0; }
    let entry_ptr: *mut dirent = unsafe { libc::readdir(dir_guard.dir) };

    if entry_ptr.is_null() {
        return 1;
    }

    if unsafe { *libc::__errno_location() != 0 } {
        return 2;
    }

    let local_entry = unsafe { &*entry_ptr };
    let name_ptr = local_entry.d_name.as_ptr() as *const core::ffi::c_char;
    let cstr = unsafe { CStr::from_ptr(name_ptr) };

    let bytes_with_nul = cstr.to_bytes_with_nul();
    if bytes_with_nul.len() > entry.filename.len() {
        return 3;
    }
    
    entry.filename[..bytes_with_nul.len()].copy_from_slice(bytes_with_nul);
    entry.written = bytes_with_nul.len() as u8;
    0
}
