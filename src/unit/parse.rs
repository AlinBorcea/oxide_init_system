use core::num::NonZeroU16;

use crate::data::unit_file::*;
use crate::data::pager::{multi_pager::MultiPager, pager_set::PagerSet};
use crate::data::pager::pager::{Pager, SlicePager, Handle};

pub struct ParseUnitFrame<'a> {
    pub read_buffer: &'a mut [u8],
    pub value_buffer: &'a mut [u8],
    pub unit: &'a mut Unit,
    pub bytes_read: isize,
    pub read_offset: usize,
}

pub fn parse_unit<P: Pager>(read_unit_frame: &mut ParseUnitFrame, pager: &mut P, multi_pager: &mut MultiPager, pager_set: &mut PagerSet) {
    let total_valid = read_unit_frame.bytes_read as usize + read_unit_frame.read_offset;
    let mut ida = 0;
    
    while let Some(idb) = find_next_symbol(read_unit_frame.read_buffer,ida, total_valid, b'\n') {
        let line = &read_unit_frame.read_buffer[ida..idb];

        if !line.is_empty() && line[0] != b'#' && line[0] != b';' {
            parse_and_apply_line(line, read_unit_frame.value_buffer, read_unit_frame.unit, pager, multi_pager, pager_set);
        }

        ida = idb + 1;
    }

    read_unit_frame.read_buffer.copy_within(ida..total_valid, 0);
    read_unit_frame.read_offset = total_valid - ida;
}

fn parse_and_apply_line<P: Pager, S: SlicePager>(line: &[u8], value_buffer: &mut [u8], unit: &mut Unit, pager: &mut P, multi_pager: &mut S, pager_set: &mut PagerSet) {
    let Some(eq_idx) = find_next_symbol(line, 0, line.len(), b'=') else {
        return;
    };

    let key = &line[..eq_idx];
    let value = &line[eq_idx + 1..];

    if value.is_empty() || value.len() >= value_buffer.len() {
        return;
    }

    value_buffer.fill(0);
    value_buffer[..value.len()].copy_from_slice(value); 

    let Ok(value_cstr) = core::ffi::CStr::from_bytes_with_nul(
        &value_buffer[..=value.len()]) else {
            return;
    };

    let mut handles = [Handle::new(NonZeroU16::new(1).unwrap()); 32]; // Max 32 items per line buffer

    match (key, &mut unit.kind) {
        // <--- Any branches --->

        (b"After" | b"Before" | b"Wants" | b"Requires" | b"WantedBy", _) => {
            let count = parse_multi_value_line(value, pager_set, &mut handles);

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

        // <--- Service branches --->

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

        (b"User", UnitKind::Service(s)) => 'arm: {
            if let Some(uid_val) = parse_u32_ascii(value) {
                s.uid = uid_val;
                break 'arm;
            } 
            unsafe {
                let pwd = libc::getpwnam(value_cstr.as_ptr());
                s.uid = if !pwd.is_null() { (*pwd).pw_uid } else { 0 };
            }
        }

        (b"Group", UnitKind::Service(s)) => 'arm: {
            if let Some(gid_val) = parse_u32_ascii(value) {
                s.gid = gid_val;
                break 'arm;
            } 
            unsafe {
                let grp = libc::getgrnam(value_cstr.as_ptr());
                s.gid = if !grp.is_null() { (*grp).gr_gid } else { 0 };
            }
        } 

        (b"ExecStart", UnitKind::Service(s)) => {
            if let Some(h) = pager.append(value_cstr) {
                s.exec_start_handle = h;
            }
        }

        (b"WorkingDirectory", UnitKind::Service(s)) => {
            if let Some(h) = pager.append(value_cstr) {
                s.working_dir_handle = Some(h);
            }
        }

        (b"RemainAfterExit", UnitKind::Service(s)) => {
            apply_flag(&mut s.flags, FLAG_REMAIN_AFTER_EXIT, value);
        }
        (b"PrivateTmp", UnitKind::Service(s)) => {
            apply_flag(&mut s.flags, FLAG_PRIVATE_TMP_U8, value);
        }

        (b"RootDirectory", UnitKind::Service(s)) => {
            s.root_directory_handle = pager.append(value_cstr);
        }

        (b"Hostname", UnitKind::Service(s)) => {
            s.hostname_handle = pager.append(value_cstr);
        }

        (b"NetworkNamespacePath", UnitKind::Service(s)) => {
            s.network_ns_path_handle = pager.append(value_cstr);
        }

        (b"BindPaths" | b"BindReadOnlyPaths" | b"ReadWritePaths" | b"ReadOnlyPaths" | b"InaccessiblePaths", UnitKind::Service(s)) => {
            let count = parse_multi_value_line(value, pager, &mut handles);

            if count > 0 {
                if let Some(multi_handle) = multi_pager.append(&handles) {
                    match key {
                        b"BindPaths" => s.bind_paths_handle = Some(multi_handle),
                        b"BindReadOnlyPaths" => s.bind_ro_paths_handle = Some(multi_handle),
                        b"ReadWritePaths" => s.rw_paths_handle = Some(multi_handle),
                        b"ReadOnlyPaths" => s.ro_paths_handle = Some(multi_handle),
                        b"InaccessiblePaths" => s.inaccessible_paths_handle = Some(multi_handle),
                        _ => {}
                    }
                }
            }
        }

        // <--- Socket branches --->
         
        (b"ListenStream" | b"ListenDatagram" | b"ListenFIFO" | b"Socket" | b"Unit", 
        UnitKind::Socket(sk)) => {
            let h = match key {
                b"ListenStream" | b"ListenDatagram" | b"ListenFIFO" => pager.append(value_cstr),
                b"Socket" | b"Unit" => pager_set.append(value_cstr),
                _ => unreachable!(),
            };

            match key {
                b"ListenStream" => sk.listen_stream_handle = h,
                b"ListenDatagram" => sk.listen_datagram_handle = h,
                b"ListenFIFO" => sk.listen_fifo_handle = h,
                b"Socket" | b"Unit" => sk.unit_handle = h,
                _ => {},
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
            match (key, parse_u32_ascii(value)) {
                (b"OnBootSec", Some(s)) => tm.on_boot_sec = s,
                (b"OnActiveSec", Some(s)) => tm.on_active_sec = s,
                (b"OnUnitActiveSec", Some(s)) => tm.on_unit_active_sec = s,
                _ => {}
            }
        }

        (b"Unit", UnitKind::Timer(tm)) => {
            if let Some(h) = pager_set.append(value_cstr) {
                tm.unit_handle = Some(h);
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
            match (key, pager.append(value_cstr)) {
                (b"What", Some(h)) => m.what_handle = h,
                (b"Where", Some(h)) => m.where_handle = h,
                (b"Type", h) => m.fstype_handle = h,
                (b"Options", h) => m.options_handle = h,
                _ => {}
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
            let handle = match key {
                b"Where" => pager.append(value_cstr),
                b"Unit" => pager_set.append(value_cstr),
                _ => None,
            };
            
            match (key, handle) {
                (b"Where", Some(h)) => a.where_handle = h,
                (b"Unit", h) => a.unit_handle = h,
                _ => {}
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
            if let Some(h) = pager.append(value_cstr) {
                sw.what_handle = h;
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
            let handle = match key {
                b"PathExists" | b"PathChanged" | b"PathModified" => pager.append(value_cstr),
                b"Unit" => pager_set.append(value_cstr),
                _ => unreachable!(),
            };

            match (key, handle) {
                (b"PathExists", h) => p.path_exists_handle = h,
                (b"PathChanged", h) => p.path_changed_handle = h,
                (b"PathModified", h) => p.path_modified_handle = h,
                (b"Unit", h) => p.unit_handle = h,
                _ => unreachable!()
            }
        }

        (b"MakeDirectory", UnitKind::Path(p)) => {
            apply_flag(&mut p.flags, FLAG_PATH_MAKE_DIRECTORY, value);
        }

        // <--- Device branches --->

        (b"SysfsPath" | b"UdevTag", UnitKind::Device(d)) => {
            match (key, pager.append(value_cstr)) {
                (b"SysfsPath", h) => d.sysfs_path_handle = h,
                (b"UdevTag", h) => d.udev_tag_handle = h,
                _ => unreachable!(),
            }
        }

        (b"Present", UnitKind::Device(d)) => {
            apply_flag(&mut d.flags, FLAG_DEVICE_PRESENT, value);
        }

        // <--- Slice branches --->

        (b"Slice" | b"ParentSlice", UnitKind::Slice(sl)) => {
            sl.parent_slice_handle = pager_set.append(value_cstr);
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
            sc.slice_handle = pager_set.append(value_cstr);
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

fn parse_multi_value_line<P: Pager>(value: &[u8], pager: &mut P, handles: &mut [Handle]) -> usize {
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
                if let Some(h) = pager.append(cstr) {
                    handles[count] = h;
                    count += 1;
                }
            }
        }
    }

    count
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
