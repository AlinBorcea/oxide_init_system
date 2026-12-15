#![no_std]
#![no_main]

#[path ="../data/mod.rs"]
mod data;
use data::unit_file::*;
use data::pager::*;

use pager::*;
use simple_pager::SimplePager;
use multi_pager::MultiPager;
use pager_set::PagerSet;

#[path ="../unit/mod.rs"]
mod unit;
use unit::read as unit_read;
use unit::read::DirEntry;
use unit::parse;
use unit::run;

#[cfg(not(test))]
use core::panic::PanicInfo;
#[cfg(not(test))]
use core::fmt::Write;
use core::ffi::CStr;

use libc::{c_int, c_void};

use crate::data::unit_file;

#[link(name = "c")]
unsafe extern "C" {}

#[cfg(not(test))]
#[unsafe(no_mangle)]
pub extern "C" fn rust_eh_personality() {}

#[cfg(not(test))]
struct StderrWriter;

#[cfg(not(test))]
impl core::fmt::Write for StderrWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        unsafe {
            libc::write(2, s.as_ptr() as *const core::ffi::c_void, s.len());
        }
        Ok(())
    }
} 

#[cfg(not(test))]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut writer = StderrWriter;

    // Print the main panic header
    let _ = core::write!(writer, "\n[Daemonizer Panic]: ");
    
    // Print the core message string if available
    if let Some(msg) = info.message().as_str() {
        let _ = writer.write_str(msg);
    } else {
        let _ = core::write!(writer, "{}", info.message());
    }

    // Print exact source file, line, and column coordinates
    if let Some(location) = info.location() {
        let _ = core::write!(
            writer,
            "\n  at {}:{}:{}\n",
            location.file(),
            location.line(),
            location.column()
        );
    } else {
        let _ = writer.write_str("\n");
    }

    unsafe {
        libc::_exit(101);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main(_argc: c_int, _argv: *const *const u8) -> c_int {
    // /usr/lib/oxide/system  
    let lib_path = c"/home/alin/test-init/unit/t3/system/";
    let lib_path_array = b"/home/alin/test-init/unit/t3/system/";
    
    let Some(unit_frame) = read_unit_files(lib_path, lib_path_array) else {
        return 3;
    }; 

    let code = apply_units(&unit_frame); 
    if code != 0 {
        unsafe { libc::free(unit_frame.units as *mut c_void); }
        return code;
    }

    unsafe { libc::free(unit_frame.units as *mut c_void); }

    unsafe {
    let pid = libc::fork();
    if pid == 0 {
        let sh_path = c"/bin/bash".as_ptr();
        let arg0 = c"/bin/bash".as_ptr();
        let arg1 = c"-i".as_ptr();

        let args = [arg0, arg1, core::ptr::null()];
        let env = [
            c"HOME=/root".as_ptr(),
            c"PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".as_ptr(),
            c"TERM=linux".as_ptr(),
            core::ptr::null(),
        ];

        libc::execve(sh_path, args.as_ptr(), env.as_ptr());
        libc::_exit(127);
    } else if pid > 0 {
        let mut status: i32 = 0;
        libc::waitpid(pid, &mut status, 0);
    }
}
    0
}

pub struct UnitFrame {
    pub pager: SimplePager,
    pub multi_pager: MultiPager,
    pub pager_set: PagerSet,
    pub units: *mut Option<Unit>,
    pub unit_length: usize,
}

fn read_unit_files(lib_path: &CStr, lib_path_array: &[u8]) -> Option<UnitFrame> {
    let dir_guard_opt = unit_read::open_dir(lib_path);
    if let None = dir_guard_opt {
        unsafe { libc::write(1, b"Could not open dir\n".as_ptr() as *mut c_void, 19); }
        return None;
    }

    let mut entry = DirEntry { filename: [0;256], written: 0};
    let mut dir_guard = dir_guard_opt.unwrap();
    let ext_service = b".service";
    let ext_target = b".target";
    let ext_socket = b".socket";
    let ext_timer = b".timer";
    let ext_mount = b".mount";
    let ext_automount = b".automount";
    let ext_swap = b".swap";
    let ext_path = b".path";
    let ext_device = b".device";
    let ext_slice = b".slice";
    let ext_scope = b".scope";

    let pager_opt = SimplePager::new(1, 1024, 512, 20, 5, 1);
    let mut pager = pager_opt.unwrap();

    let multi_pager_opt = MultiPager::new(1, 20, 100, 10, 5, 1);
    let mut multi_pager = multi_pager_opt.unwrap();

    let pager_set_opt = PagerSet::new(1, 1024, 128, 20, 5, 1);
    let mut pager_set = pager_set_opt.unwrap();

    let unit_size = core::mem::size_of::<Option<Unit>>();
    let units = unsafe { libc::malloc(unit_size * 500) as *mut Option<Unit> };
    let unit_slice = unsafe { core::slice::from_raw_parts_mut(units, 500) };
    let mut unit_length = 0;

    loop { 
        let code = unit_read::read_dir_entry(&mut dir_guard, &mut entry);
        if code != 0 {
            break;
        }

        let unit_name = match CStr::from_bytes_until_nul(&entry.filename) {
            Ok(s) => s,
            Err(_) => continue,
        };

        let bytes = unit_name.to_bytes();

        let allowed_units = 
           bytes.ends_with(ext_service)
        || bytes.ends_with(ext_target)
        || bytes.ends_with(ext_socket)
        || bytes.ends_with(ext_timer)
        || bytes.ends_with(ext_mount)
        || bytes.ends_with(ext_automount)
        || bytes.ends_with(ext_swap)
        || bytes.ends_with(ext_path)
        || bytes.ends_with(ext_device)
        || bytes.ends_with(ext_slice)
        || bytes.ends_with(ext_scope);

        if !allowed_units {
            continue;
        }
        
        let mut abs_path = [0u8;512];

        abs_path[..lib_path_array.len()].copy_from_slice(lib_path_array);
        abs_path[lib_path_array.len()..lib_path_array.len()+entry.written as usize -1]
        .copy_from_slice(&entry.filename[..entry.written as usize-1]);
        //let valid_slice = &entry.filename[..entry.written as usize];

        let path = match core::ffi::CStr::from_bytes_until_nul(
            &abs_path[..lib_path_array.len() + entry.written as usize + 1]) {
            Ok(s) => s,
            Err(_) => continue,
        };

        let mut unit = {
            if bytes.ends_with(ext_service) { unit_file::default_service_unit() }
            else if bytes.ends_with(ext_target) { unit_file::default_target_unit() }
            else if bytes.ends_with(ext_socket) { unit_file::default_socket_unit() }
            else if bytes.ends_with(ext_timer) { unit_file::default_timer_unit() }
            else if bytes.ends_with(ext_mount) { unit_file::default_mount_unit() }
            else if bytes.ends_with(ext_automount) { unit_file::default_automount_unit() }
            else if bytes.ends_with(ext_swap) { unit_file::default_swap_unit() }
            else if bytes.ends_with(ext_path) { unit_file::default_path_unit() }
            else if bytes.ends_with(ext_device) { unit_file::default_device_unit() }
            else if bytes.ends_with(ext_slice) { unit_file::default_slice_unit() }
            else if bytes.ends_with(ext_scope) { unit_file::default_scope_unit() }
            else { continue; }
        };
        
        match run_parse_unit(&mut unit, unit_name, path, &mut pager, &mut multi_pager, &mut pager_set) {
            Some(_) => { 
                unit_slice[unit_length] = Some(unit); 
                unit_length += 1; 
            },
            None => {}
        }
    }
    
    Some(UnitFrame {
        pager: pager,
        multi_pager: multi_pager,
        pager_set: pager_set,
        units: units,
        unit_length: unit_length
    })
}

fn apply_units(unit_frame: &UnitFrame) -> c_int {
    let unit_slice = unsafe { core::slice::from_raw_parts_mut(unit_frame.units, 500) };
    let mut count_to_run = unit_frame.unit_length;

    loop {
        if count_to_run == 0 {
            break;
        }

        let mut progressed = false;

        // 1. Find a unit with in_degree == 0 that hasn't been processed yet
        for i in 0..unit_frame.unit_length {
            let zero_unit = match &mut unit_slice[i] {
                Some(u) => u,
                None => continue,
            };

            // If in_degree is not 0, or if it's already marked as processed (u16::MAX), skip
            if zero_unit.unit_section.in_degree != 0 {
                continue;
            }

            let current_identity = match zero_unit.id {
                Some(id) => id,
                None => continue
            };

            match &mut zero_unit.kind {
                UnitKind::Service(s) => {
                    let path = unit_frame.pager.find(&s.exec_start_handle);
                    _ = run::run_service(zero_unit, &path, &unit_frame.pager, &unit_frame.multi_pager);
                }
                UnitKind::Target(_t) => {
                    _ = run::run_target(zero_unit);
                }
                UnitKind::Socket(_s) => {
                    _ = run::run_socket(zero_unit, &unit_frame.pager);
                }
                UnitKind::Timer(_t) => {
                    _ = run::run_timer(zero_unit);
                }
                UnitKind::Mount(_m) => {
                    _ = run::run_mount(zero_unit, &unit_frame.pager);
                }
                UnitKind::Automount(_a) => {
                    _ = run::run_automount(zero_unit);
                }
                UnitKind::Swap(_s) => {
                    _ = run::run_swap(zero_unit, &unit_frame.pager);
                }
                UnitKind::Path(_p) => {
                    _ = run::run_path(zero_unit);
                }
                UnitKind::Device(_d) => {
                    _ = run::run_device(zero_unit, &unit_frame.pager);
                }
                UnitKind::Slice(_s) => {
                    _ = run::run_slice(zero_unit, &unit_frame.pager);
                }
                UnitKind::Scope(_s) => {
                    _ = run::run_scope(zero_unit);
                }
            }

            // MARK AS PROCESSED: Set in_degree to u16::MAX so we never pick it up again
            unit_slice[i].as_mut().unwrap().unit_section.in_degree = u16::MAX;

            // 2. Scan all other units by index and decrement their in_degree if they depend on this one
            for j in 0..unit_frame.unit_length {
                if i == j {
                    continue;
                }

                let target_unit = match &mut unit_slice[j] {
                    Some(u) => u,
                    None => continue,
                };

                let after_handle = match target_unit.unit_section.after_handle {
                    Some(h) => h,
                    None => continue,
                };

                let after_handles = unit_frame.multi_pager.find(&after_handle);

                // FIXED: Check if target depends on current_identity (the zero-degree unit)
                if depends_on(after_handles, &current_identity) {
                    if target_unit.unit_section.in_degree > 0 && target_unit.unit_section.in_degree != u16::MAX {
                        target_unit.unit_section.in_degree -= 1;
                    }
                }
            }

            count_to_run -= 1;
            progressed = true;
            break; // Break the inner search loop to restart scanning from the top with updated in_degrees
        }

        // If we looped through everything and found no 0-degree units left, but count_to_run > 0, it's a deadlock!
        if !progressed {
            break;
        }
    }
    0
}

fn run_parse_unit(unit: &mut Unit, unit_name: &CStr, path: &CStr, pager: &mut SimplePager, multi_pager: &mut MultiPager, pager_set: &mut PagerSet) -> Option<isize> {
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY) };
    if fd < 0 {
        return None;
    }

    match pager_set.append(unit_name) {
        Some(handle) => unit.id = Some(handle),
        None => { 
            unsafe { libc::close(fd); }
            return None 
        },
    };

    let mut buffer = [0u8;512];
    let mut value_buffer = [0u8;256];
    let mut read_unit_frame = parse::ParseUnitFrame {
        read_buffer: &mut buffer,
        value_buffer: &mut value_buffer,
        unit: unit,
        bytes_read: 0,
        read_offset: 0,
    };

    loop {
        unsafe { 
            read_unit_frame.bytes_read = libc::read(fd, 
            read_unit_frame.read_buffer.as_mut_ptr().add(read_unit_frame.read_offset) as *mut c_void, 
            (read_unit_frame.read_buffer.len() - read_unit_frame.read_offset) as libc::size_t);
        }

        if read_unit_frame.bytes_read <= 0 {
            break;
        }

        parse::parse_unit(&mut read_unit_frame, pager, multi_pager, pager_set);
    }

    unsafe { libc::close(fd); }
    Some(0)
}

fn depends_on(after_handles: &[Handle], identity: &Handle) -> bool {
    for handle in after_handles {
        if *handle == *identity {
            return true;
        }
    }
    false
}