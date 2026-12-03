use core::ffi::{CStr, c_int, c_void};

use crate::data::unit_file::*;
use crate::multi_pager::MultiPager;
use crate::pager_set::PagerSet;
use crate::pager::{Pager, SlicePager, Handle};

use libc::{size_t, dirent};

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

pub struct ReadUnitFrame<'a> {
    pub read_buffer: &'a mut [u8],
    pub unit: &'a mut Unit,
    pub bytes_read: isize,
    pub read_offset: usize,
}

pub fn read_unit<P: Pager>(read_unit_frame: &mut ReadUnitFrame, pager: &mut P, multi_pager: &mut MultiPager, pager_set: &mut PagerSet) {
    let total_valid = read_unit_frame.bytes_read as usize + read_unit_frame.read_offset;
    let mut ida = 0;
    
    while let Some(idb) = find_next_symbol(read_unit_frame.read_buffer,ida, total_valid, b'\n') {
        let line = &read_unit_frame.read_buffer[ida..idb];

        if !line.is_empty() && line[0] != b'#' && line[0] != b';' {
            parse_and_apply_service_line(line, read_unit_frame.unit, pager, multi_pager, pager_set);
        }

        ida = idb + 1;
    }

    read_unit_frame.read_buffer.copy_within(ida..total_valid, 0);
    read_unit_frame.read_offset = total_valid - ida;
}

fn parse_and_apply_service_line<P: Pager, S: SlicePager>(line: &[u8], unit: &mut Unit, pager: &mut P, multi_pager: &mut S, pager_set: &mut PagerSet) {
    let eq_idx_opt = find_next_symbol(line, 0, line.len(), b'=');
    if let None = eq_idx_opt {
        return;
    }

    let eq_idx = eq_idx_opt.unwrap();

    let key = &line[..eq_idx];
    let value = &line[eq_idx + 1..];

    let mut buffer = [0u8;256];
    buffer[..value.len()].copy_from_slice(value); 

    match (key, &mut unit.kind) {
        (b"Type", UnitKind::Service(s)) => {
            match value {
                b"simple" => s.service_type = ServiceType::Simple,
                b"forking" => s.service_type = ServiceType::Forking,
                b"oneshot" => s.service_type = ServiceType::Oneshot,
                _ => {}
            }
        }

        (b"Restart", UnitKind::Service(s)) => {
            match value {
                b"no" => s.restart_policy = RestartPolicy::No,
                b"always" => s.restart_policy = RestartPolicy::Always,
                b"on-failure" => s.restart_policy = RestartPolicy::OnFailure,
                _ => {}
            }
        }

        (b"RestartSec", UnitKind::Service(s)) => {
            let mut secs: u16 = 0;
            for &b in value {
                if (b'0'..=b'9').contains(&b) {
                    secs = secs.saturating_mul(10).saturating_add((b - b'0') as u16);
                } else if b == b's' || b == b' ' || b == b'\r' || b == b'\n' {
                    break;
                } else {
                    break;
                }
            }
            s.restart_sec = secs;
        }

        (b"User", UnitKind::Service(s)) => {
            if let Some(uid_val) = parse_u32_ascii(value) {
                s.uid = uid_val;

            } else if value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);

                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    unsafe {
                        let pwd = libc::getpwnam(cstr.as_ptr());
                        s.uid = if !pwd.is_null() { (*pwd).pw_uid } else { 0 };
                    }
                }
            }
        }

        (b"Group", UnitKind::Service(s)) => {
            if let Some(gid_val) = parse_u32_ascii(value) {
                s.gid = gid_val;
            
            } else if value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);

                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    unsafe {
                        let grp = libc::getgrnam(cstr.as_ptr());
                        s.gid = if !grp.is_null() { (*grp).gr_gid } else { 0 };
                    }
                }
            }
        } 

        (b"ExecStart", UnitKind::Service(s)) => {
            if let Ok(cstr) = CStr::from_bytes_with_nul(&buffer[..=value.len()]) {
                    if let Some(handle) = pager.append(cstr) {
                        s.exec_start_handle = handle;
                    }
            }    
        }
        (b"WorkingDirectory", UnitKind::Service(s)) => {
            // Ensure the value fits within our temporary stack buffer (+1 for null terminator)
            if value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                // stack_buf[value.len()] is already 0 due to zero-initialization, 
                // which provides the required null terminator for CStr.

                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    if let Some(handle) = pager.append(cstr) {
                        s.working_dir_handle = Some(handle);
                    }
                }
            }
        }

        (b"RemainAfterExit", UnitKind::Service(s)) => {
            apply_flag(&mut s.flags, FLAG_REMAIN_AFTER_EXIT, value);
        }
        (b"PrivateTmp", UnitKind::Service(s)) => {
            apply_flag(&mut s.flags, FLAG_PRIVATE_TMP, value);
        }

        (b"After" | b"Before" | b"Wants" | b"Requires" | b"WantedBy", _) => {
        let mut handles = [Handle::new(0); 32]; // Max 32 items per line buffer
        let mut count = 0;
            
        // Zero-allocation whitespace tokenization of the value line
        let mut i = 0;
        while i < value.len() && count < handles.len() {
            // Skip leading whitespace
            while i < value.len() && (value[i] == b' ' || value[i] == b'\t' || value[i] == b'\r' || value[i] == b'\n') {
                i += 1;
            }
            if i >= value.len() { break; }
                
            // Find token end
            let start = i;
            while i < value.len() && value[i] != b' ' && value[i] != b'\t' && value[i] != b'\r' && value[i] != b'\n' {
                i += 1;
            }
            let token = &value[start..i];
                
            if !token.is_empty() && token.len() < 255 {
                let mut word_buf = [0u8; 256];
                word_buf[..token.len()].copy_from_slice(token);
                // word_buf[token.len()] is already 0 (null-terminated)
                    
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&word_buf[..=token.len()]) {
                    if let Some(h) = pager_set.append(cstr) {
                        handles[count] = h;
                        count += 1;
                    }
                }
            }
        }

            // If we successfully parsed handles, store them in the multi_pager
            if count > 0 {
                if let Some(multi_handle) = multi_pager.append(&handles[..count]) {
                    match key {
                        b"After" => { 
                            unit.unit_section.after_handle = Some(multi_handle); 
                            unit.unit_section.in_degree += count as u16; 
                        },
                        b"Before" => unit.unit_section.before_handle = Some(multi_handle),
                        b"Wants" => unit.unit_section.wants_handle = Some(multi_handle),
                        b"Requires" => unit.unit_section.requires_handle = Some(multi_handle),
                        b"WantedBy" => unit.install_section.wanted_by_handle = Some(multi_handle),
                        _ => {}
                    }
                }
            }
        }

        // <--- Socket branches --->
         
        (b"ListenStream" | b"ListenDatagram" | b"ListenFIFO" | b"Socket" | b"Unit", 
        UnitKind::Socket(sk)) => {
            if value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {

                    let handle = match key {
                        b"ListenStream" | b"ListenDatagram" | b"ListenFIFO" => pager.append(cstr),
                        b"Socket" | b"Unit" => pager_set.append(cstr),
                        _ => { return; },
                    };

                    match key {
                        b"ListenStream" => sk.listen_stream_handle = handle,
                        b"ListenDatagram" => sk.listen_datagram_handle = handle,
                        b"ListenFIFO" => sk.listen_fifo_handle = handle,
                        b"Socket" | b"Unit" => sk.unit_handle = handle,
                        _ => {},
                    }
                }
            }
        }

        (b"Backlog", UnitKind::Socket(sk)) => {
            if let Some(n) = parse_u32_ascii(value) {
                sk.backlog = u16::try_from(n).unwrap_or(u16::MAX);
            }
        }

        (b"SocketMode", UnitKind::Socket(sk)) => {
            // Parse octal mode (e.g., 0660 or 660) into u16
            let mut mode: u16 = 0;
            let mut any_digit = false;
            for &b in value {
                if (b'0'..=b'7').contains(&b) {
                    mode = mode.saturating_mul(8).saturating_add((b - b'0') as u16);
                    any_digit = true;
                } else {
                    any_digit = false;
                    break;
                }
            }

            if any_digit {
                sk.socket_mode = mode;
            }
        }

        (b"Accept", UnitKind::Socket(sk)) => {
            apply_flag(&mut sk.flags, FLAG_SOCKET_ACCEPT, value);
        }

        // <--- Timer branches --->

        (b"OnBootSec" | b"OnActiveSec" | b"OnUnitActiveSec", UnitKind::Timer(tm)) => {
            if let Some(secs) = parse_u32_ascii(value) {
                match key {
                    b"OnBootSec" => tm.on_boot_sec = secs,
                    b"OnActiveSec" => tm.on_active_sec = secs,
                    b"OnUnitActiveSec" => tm.on_unit_active_sec = secs,
                _ => {}
                }
            }
        }

        (b"Unit", UnitKind::Timer(tm)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    if let Some(handle) = pager_set.append(cstr) {
                        tm.unit_handle = Some(handle);
                    }
                }
            }
        }

        (b"Persistent", UnitKind::Timer(tm)) => {
            apply_flag(&mut tm.flags, FLAG_TIMER_PERSISTENT, value);
        }

        (b"WakeSystem", UnitKind::Timer(tm)) => {
            apply_flag(&mut tm.flags, FLAG_TIMER_WAKE_SYSTEM, value);
        }

        // <--- Mount branches --->
        (b"What" | b"Where" | b"Type" | b"Options", UnitKind::Mount(m)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    let handle = pager.append(cstr);
                    match (key, handle) {
                        (b"What", Some(h)) => m.what_handle = h,
                        (b"Where", Some(h)) => m.where_handle = h,
                        (b"Type", h) => m.fstype_handle = h,
                        (b"Options", h) => m.options_handle = h,
                        _ => {}
                    }
                }
            }
        }

        (b"MountFlags", UnitKind::Mount(m)) => {
            if let Some(flags_val) = parse_u32_ascii(value) {
                m.mount_flags = flags_val;
            }
        }

        (b"LazyUnmount", UnitKind::Mount(m)) => {
            apply_flag(&mut m.flags, FLAG_MOUNT_LAZY_UNMOUNT, value);
        }

        (b"ForceUnmount", UnitKind::Mount(m)) => {
            apply_flag(&mut m.flags, FLAG_MOUNT_FORCE_UNMOUNT, value);
        }

        // <--- Automount --->

        (b"Where" | b"Unit", UnitKind::Automount(a)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    let handle = match key {
                        b"Where" => pager.append(cstr),
                        b"Unit" => pager_set.append(cstr),
                        _ => None,
                    };
                    match (key, handle) {
                        (b"Where", Some(h)) => a.where_handle = h,
                        (b"Unit", h) => a.unit_handle = h,
                        _ => {}
                    }
                }
            }
        }

        (b"TimeoutIdleSec", UnitKind::Automount(a)) => {
            if let Some(secs) = parse_u32_ascii(value) {
                a.timeout_idle_sec = secs;
            }
        }

        (b"Direct", UnitKind::Automount(a)) => {
            apply_flag(&mut a.flags, FLAG_AUTOMOUNT_DIRECT, value);
        }

            // <--- Swap branches --->

        (b"What", UnitKind::Swap(sw)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    if let Some(h) = pager.append(cstr) {
                        sw.what_handle = h;
                    }
                }
            }
        }

        (b"Priority", UnitKind::Swap(sw)) => {
            let (is_neg, digits) = if let Some(rest) = value.strip_prefix(b"-") {
                (true, rest)
            } else if let Some(rest) = value.strip_prefix(b"+") {
                (false, rest)
            } else {
                (false, value)
            };

            if let Some(mag) = parse_u32_ascii(digits) {
                sw.priority = if is_neg {
                    -(mag.min(i32::MAX as u32) as i32)
                } else {
                    mag.min(i32::MAX as u32) as i32
                };
            }
        }

        (b"Discard", UnitKind::Swap(sw)) => {
            apply_flag(&mut sw.flags, FLAG_SWAP_DISCARD, value);
        }

        // <--- Path branches --->

        (b"PathExists" | b"PathChanged" | b"PathModified" | b"Unit", UnitKind::Path(p)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    let handle = match key {
                        b"PathExists" | b"PathChanged" | b"PathModified" => pager.append(cstr),
                        b"Unit" => pager_set.append(cstr),
                        _ => None,
                    };
                    match (key, handle) {
                        (b"PathExists", h) => p.path_exists_handle = h,
                        (b"PathChanged", h) => p.path_changed_handle = h,
                        (b"PathModified", h) => p.path_modified_handle = h,
                        (b"Unit", h) => p.unit_handle = h,
                        _ => {}
                    }
                }
            }
        }

        (b"MakeDirectory", UnitKind::Path(p)) => {
            apply_flag(&mut p.flags, FLAG_PATH_MAKE_DIRECTORY, value);
        }

        // <--- Device branches --->

        (b"SysfsPath" | b"UdevTag", UnitKind::Device(d)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    let handle = pager.append(cstr);
                    match (key, handle) {
                        (b"SysfsPath", h) => d.sysfs_path_handle = h,
                        (b"UdevTag", h) => d.udev_tag_handle = h,
                        _ => {}
                    }
                }
            }
        }

        (b"Present", UnitKind::Device(d)) => {
            apply_flag(&mut d.flags, FLAG_DEVICE_PRESENT, value);
        }

        // <--- Slice branches --->

        (b"Slice" | b"ParentSlice", UnitKind::Slice(sl)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    sl.parent_slice_handle = pager_set.append(cstr);
                }
            }
        }

        (b"CPUWeight" | b"IOWeight", UnitKind::Slice(sl)) => {
            if let Some(w) = parse_u32_ascii(value) {
                let clamped = u16::try_from(w).unwrap_or(u16::MAX);
                match key {
                    b"CPUWeight" => sl.cpu_weight = clamped,
                    b"IOWeight" => sl.io_weight = clamped,
                    _ => {}
                }
            }
        }

        (b"MemoryMax", UnitKind::Slice(sl)) => {
            // Parse decimal bytes or K/M/G/T suffix into u64
            let mut mult: u64 = 1;
            let digits = if let Some(&last) = value.last() {
                match last {
                    b'K' | b'k' => {
                        mult = 1024;
                        &value[..value.len() - 1]
                    }
                    b'M' | b'm' => {
                        mult = 1024 * 1024;
                        &value[..value.len() - 1]
                    }
                    b'G' | b'g' => {
                        mult = 1024 * 1024 * 1024;
                        &value[..value.len() - 1]
                    }
                    b'T' | b't' => {
                        mult = 1024 * 1024 * 1024 * 1024;
                        &value[..value.len() - 1]
                    }
                    _ => value,
                }
            } else {
                value
            };

            let mut acc: u64 = 0;
            let mut any_digit = false;
            for &b in digits {
                if b.is_ascii_digit() {
                    acc = acc.saturating_mul(10).saturating_add((b - b'0') as u64);
                    any_digit = true;
                } else {
                    any_digit = false;
                    break;
                }
            }

            if any_digit {
                sl.memory_max_bytes = acc.saturating_mul(mult);
            }
        }

        (b"ClampWeights", UnitKind::Slice(sl)) => {
            apply_flag(&mut sl.flags, FLAG_SLICE_CLAMP_WEIGHTS, value);
        }

        // <--- Scope branches --->

        (b"Slice" | b"ParentSlice", UnitKind::Scope(sc)) => {
            if !value.is_empty() && value.len() < 256 {
                let mut stack_buf = [0u8; 256];
                stack_buf[..value.len()].copy_from_slice(value);
                if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&stack_buf[..=value.len()]) {
                    sc.slice_handle = pager_set.append(cstr);
                }
            }
        }

        (b"PIDsMax" | b"TasksMax", UnitKind::Scope(sc)) => {
            if let Some(max_val) = parse_u32_ascii(value) {
                sc.pids_max = max_val;
            }
        }

        (b"KillOnStop", UnitKind::Scope(sc)) => {
            apply_flag(&mut sc.flags, FLAG_SCOPE_KILL_ON_STOP, value);
        }

         _ => {} // End of main match
    }
}

fn parse_u32_ascii(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut val: u32 = 0;
    for &b in bytes {
        if !(b'0'..=b'9').contains(&b) {
            return None;
        }
        val = val.saturating_mul(10).saturating_add((b - b'0') as u32);
    }
    Some(val)
}

fn parse_bool_flag(value: &[u8]) -> Option<bool> {
    match value {
        b"true" | b"yes" | b"1" | b"on" => Some(true),
        b"false" | b"no" | b"0" | b"off" => Some(false),
        _ => None,
    }
}

fn apply_flag(flags: &mut u8, bit: u8, value: &[u8]) {
    match parse_bool_flag(value) {
        Some(true) => *flags |= bit,
        Some(false) => *flags &= !bit,
        None => {}
    }
}

fn find_next_symbol(buffer: &[u8], start_index: usize, end_index: usize, symbol: u8) -> Option<usize> {
    if start_index > end_index {
        return None;
    }

    for i in start_index..end_index {
        if buffer[i] == symbol {
            return Some(i);
        }
    }

    None
}
