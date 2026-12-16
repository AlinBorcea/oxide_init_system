use core::ffi::{CStr, c_int};

use libc;
use libc::{c_void, c_char};

use crate::data::unit_file::*;
use crate::data::pager::pager::{Pager, SlicePager};
use crate::unit::namespace;
use crate::data::cli_arg;

pub fn run_service<P: Pager, M: SlicePager>(unit: &Unit, path: &CStr, pager: &P, multi_pager: &M) -> Result<i32, &'static str> {
    let UnitKind::Service(s) = &unit.kind else {
        return Err("Only Services Allowed");
    };

    let mut argv = [core::ptr::null();20];
    let envp: [*const c_char; 1] = [core::ptr::null()];

    let mut bytes = [0u8;512];
    let src = path.to_bytes_with_nul();
    if src.len() > bytes.len() {
        return Err("Service path exceeds 512-byte buffer");
    }
    
    bytes[..src.len()].copy_from_slice(src);
    cli_arg::cstr_to_argv(&mut bytes, &mut argv)?;

    match s.service_type {
        ServiceType::Simple => {
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Err("Fork failed");
            }

            if pid == 0 {
                // --- CHILD PROCESS ---
                if let Err(_) = namespace::apply_flags(s) {
                    unsafe { libc::_exit(127) };
                }

                if let Err(_) = namespace::apply_fields(s, pager, multi_pager) {
                    unsafe { libc::_exit(127) };
                }

                unsafe { libc::execve(
                    path.as_ptr() as *const c_char,
                    argv.as_ptr(),
                    envp.as_ptr(),
                ); }
                // If execve returns, it failed
                unsafe { libc::_exit(127) };
            } else {
                // --- PARENT (SUPERVISOR) ---
                // Store `pid` in your active tracking table for monitoring/reaping later
                Ok(pid)
            }
        }

        ServiceType::Oneshot => {
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Err("Fork failed");
            }

            if pid == 0 {
                // --- CHILD PROCESS ---

                if let Err(_) = namespace::apply_flags(s) {
                    unsafe { libc::_exit(127) };
                }

                if let Err(_) = namespace::apply_fields(s, pager, multi_pager) {
                    unsafe { libc::_exit(127) };
                }

                unsafe { libc::execve(
                    path.as_ptr() as *const c_char,
                    argv.as_ptr(),
                    envp.as_ptr(),
                ); }
                unsafe { libc::_exit(127); }
            } else {
                // --- PARENT (SUPERVISOR) ---
                // Block until the oneshot completes
                let mut status: i32 = 0;
                let wait_res = unsafe { libc::waitpid(pid, &mut status, 0) };
                
                if wait_res < 0 {
                    return Err("Waitpid failed");
                }

                // Check if process exited normally with status 0
                if libc::WIFEXITED(status) {
                    let exit_code = libc::WEXITSTATUS(status);
                    if exit_code == 0 {
                        Ok(0) // Oneshot succeeded, continue startup
                    } else {
                        Err("Oneshot failed with non-zero exit code")
                    }
                } else {
                    Err("Oneshot crashed or was terminated")
                }
            }
        }

        ServiceType::Forking => {
            // For forking daemons, setting up a pipe ensures the supervisor
            // can safely synchronize and track the final daemon PID.
            let mut pipe_fds = [0; 2];
            if unsafe { libc::pipe(pipe_fds.as_mut_ptr()) } < 0 {
                return Err("Pipe creation failed");
            }

            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Err("Fork failed");
            }

            if pid == 0 {
                // --- FIRST CHILD ---
                // Close read end
                unsafe { libc::close(pipe_fds[0]); }

                let grandchild_pid = unsafe { libc::fork() };
                if grandchild_pid == 0 {
                    // --- GRANDCHILD (Actual Daemon) ---
                    // Exec into service

                    if let Err(_) = namespace::apply_flags(s) {
                        unsafe { libc::_exit(127) };
                    }

                    if let Err(_) = namespace::apply_fields(s, pager, multi_pager) {
                        unsafe { libc::_exit(127) };
                    }

                    unsafe { libc::execve(
                    path.as_ptr() as *const c_char,
                    argv.as_ptr(),
                    envp.as_ptr(),
                ); }
                    unsafe { libc::_exit(127); }
                } else {
                    // --- FIRST CHILD (Intermediate) ---
                    // Write the grandchild PID through the pipe to the supervisor, then exit
                    if grandchild_pid > 0 {
                        unsafe { libc::write(
                            pipe_fds[1],
                            &grandchild_pid as *const i32 as *const c_void,
                            core::mem::size_of::<i32>(),
                        ); }
                    }
                    unsafe { libc::close(pipe_fds[1]); }
                    unsafe { libc::_exit(0); }
                }
            } else {
                // --- PARENT (SUPERVISOR) ---
                unsafe { libc::close(pipe_fds[1]); }// Close write end

                let mut daemon_pid: i32 = 0;
                unsafe { libc::read(
                    pipe_fds[0],
                    &mut daemon_pid as *mut i32 as *mut c_void,
                    core::mem::size_of::<i32>(),
                ); }
                unsafe { libc::close(pipe_fds[0]); }

                // Reap the intermediate first child
                let mut status: i32 = 0;
                unsafe { libc::waitpid(pid, &mut status, 0); }

                if daemon_pid > 0 {
                    // Track `daemon_pid` in your supervisor process table
                    Ok(daemon_pid)
                } else {
                    Err("Failed to acquire forking daemon PID")
                }
            }
        }
    }
}

pub fn run_target(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Target(_t) = &unit.kind else {
        return Err("Not a target");
    };

    Ok(0)
}

pub fn run_socket<P: Pager>(unit: &Unit, pager: &P) -> Result<i32, &'static str> {
    let UnitKind::Socket(s) = &unit.kind else {
        return Err("Not a socket");
    };

    let mut primary_fd: Option<libc::c_int> = None;

    if let Some(h) = s.listen_stream_handle {
        let raw = pager.find(&h).to_bytes(); // Adapt to your Pager slice/pointer accessor
        let fd = bind_unix_socket(raw, libc::SOCK_STREAM, s.backlog)?;
        if s.socket_mode != 0 {
            let mut pbuf = [0u8; 256];
            copy_cstr_to_buf(raw, &mut pbuf)?;
            unsafe { libc::chmod(pbuf.as_ptr() as *const libc::c_char, s.socket_mode as libc::mode_t); }
        }
        primary_fd = primary_fd.or(Some(fd));
    }

    if let Some(h) = s.listen_datagram_handle {
        let raw = pager.find(&h).to_bytes();
        let fd = bind_unix_socket(raw, libc::SOCK_DGRAM, s.backlog)?;
        if s.socket_mode != 0 {
            let mut pbuf = [0u8; 256];
            copy_cstr_to_buf(raw, &mut pbuf)?;
            unsafe { libc::chmod(pbuf.as_ptr() as *const libc::c_char, s.socket_mode as libc::mode_t); }
        }
        primary_fd = primary_fd.or(Some(fd));
    }

    if let Some(h) = s.listen_fifo_handle {
        let mode = if s.socket_mode != 0 {
            s.socket_mode as libc::mode_t
        } else {
            0o660
        };
        let raw = pager.find(&h).to_bytes();
        let fd = open_fifo(raw, mode)?;
        primary_fd = primary_fd.or(Some(fd));
    }

    //let _ = c_void::default as fn();
    //let _ = ptr::null::<u8>();

    match primary_fd {
        Some(fd) => Ok(fd),
        None => Err("No listen handle configured on socket unit"),
    }
}

// Adjust imports to match your `unit` and `libc` types.
fn copy_cstr_to_buf<const N: usize>(bytes: &[u8], out: &mut [u8; N]) -> Result<(), &'static str> {
    let trimmed = match bytes.iter().position(|&b| b == 0) {
        Some(idx) => &bytes[..idx],
        None => bytes,
    };
    if trimmed.is_empty() || trimmed.len() >= N {
        return Err("Socket path empty or too long");
    }
    out[..trimmed.len()].copy_from_slice(trimmed);
    out[trimmed.len()] = 0;
    Ok(())
}

fn bind_unix_socket(path_bytes: &[u8], sock_type: libc::c_int, backlog: u16) -> Result<libc::c_int, &'static str> {
    let mut addr: libc::sockaddr_un = unsafe { core::mem::zeroed() };
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;

    let sun_path_bytes: &mut [u8] = unsafe {
        core::slice::from_raw_parts_mut(
            addr.sun_path.as_mut_ptr() as *mut u8,
            addr.sun_path.len(),
        )
    };
    let trimmed = match path_bytes.iter().position(|&b| b == 0) {
        Some(idx) => &path_bytes[..idx],
        None => path_bytes,
    };
    if trimmed.is_empty() || trimmed.len() >= sun_path_bytes.len() {
        return Err("Unix socket path invalid or too long");
    }
    sun_path_bytes[..trimmed.len()].copy_from_slice(trimmed);
    sun_path_bytes[trimmed.len()] = 0;

    // Clean up any stale socket file before binding.
    unsafe {
        libc::unlink(addr.sun_path.as_ptr());
    }

    let fd = unsafe { libc::socket(libc::AF_UNIX, sock_type, 0) };
    if fd < 0 {
        return Err("socket() failed");
    }

    let addr_len = core::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    let bind_res = unsafe {
        libc::bind(
            fd,
            &addr as *const libc::sockaddr_un as *const libc::sockaddr,
            addr_len,
        )
    };
    if bind_res < 0 {
        unsafe { libc::close(fd); }
        return Err("bind() failed");
    }

    if sock_type == libc::SOCK_STREAM {
        let listen_res = unsafe { libc::listen(fd, backlog as libc::c_int) };
        if listen_res < 0 {
            unsafe { libc::close(fd); }
            return Err("listen() failed");
        }
    }

    Ok(fd)
}

fn open_fifo(path_bytes: &[u8], mode: libc::mode_t) -> Result<libc::c_int, &'static str> {
    let mut buf = [0u8; 256];
    copy_cstr_to_buf(path_bytes, &mut buf)?;
    let c_path = buf.as_ptr() as *const libc::c_char;

    let mk = unsafe { libc::mkfifo(c_path, mode) };
    if mk < 0 {
        let err = unsafe { *libc::__errno_location() };
        if err != libc::EEXIST {
            return Err("mkfifo() failed");
        }
    }

    // O_RDWR | O_NONBLOCK keeps a write side open so poll/epoll doesn't spin on EOF.
    let fd = unsafe { libc::open(c_path, libc::O_RDWR | libc::O_NONBLOCK) };
    if fd < 0 {
        return Err("open() on FIFO failed");
    }

    Ok(fd)
}

pub fn run_timer(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Timer(t) = &unit.kind else {
        return Err("Not a timer");
    };

    if t.on_boot_sec == 0 && t.on_active_sec == 0 && t.on_unit_active_sec == 0 {
        return Err("Timer has no configured trigger interval");
    }

    // Use TFD_NONBLOCK | TFD_CLOEXEC so the fd integrates cleanly with epoll/poll
    // and is not leaked into forked child services.
    let fd = unsafe {
        libc::timerfd_create(
            libc::CLOCK_BOOTTIME,
            libc::TFD_NONBLOCK | libc::TFD_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err("timerfd_create() failed");
    }

    let mut spec: libc::itimerspec = unsafe { core::mem::zeroed() };
    let mut flags: libc::c_int = 0;

    if t.on_boot_sec > 0 {
        // Absolute time on CLOCK_BOOTTIME (0 = boot).
        // If boot already passed on_boot_sec, timerfd fires immediately on poll.
        flags = libc::TFD_TIMER_ABSTIME;
        spec.it_value.tv_sec = t.on_boot_sec as libc::time_t;
    } else if t.on_active_sec > 0 {
        // Relative to now (when this timer unit became active).
        spec.it_value.tv_sec = t.on_active_sec as libc::time_t;
    } else {
        // Initial arm for on_unit_active_sec; re-arm whenever target unit activates.
        spec.it_value.tv_sec = t.on_unit_active_sec as libc::time_t;
    }

    // Repeat interval after initial expiration if OnUnitActiveSec= is set.
    if t.on_unit_active_sec > 0 {
        spec.it_interval.tv_sec = t.on_unit_active_sec as libc::time_t;
    }

    let res = unsafe { libc::timerfd_settime(fd, flags, &spec, core::ptr::null_mut()) };
    if res < 0 {
        unsafe { libc::close(fd); }
        return Err("timerfd_settime() failed");
    }

    Ok(0)
}

pub fn run_mount<P: Pager>(unit: &Unit, pager: &P) -> Result<i32, &'static str> {
    let UnitKind::Mount(m) = &unit.kind else {
        return Err("Not a mount");
    };

    let src = pager.find(&m.what_handle).as_ptr();

    let target = pager.find(&m.where_handle).as_ptr();

    let fstype = match m.fstype_handle {
        Some(h) => pager.find(&h).as_ptr(),
        None => core::ptr::null(),
    };

    let flags = m.mount_flags;

    let data = match m.options_handle {
        Some(h) => pager.find(&h).as_ptr(),
        None => core::ptr::null(),
    };

    let code = 
    unsafe { libc::mount(src, target, fstype, flags as libc::c_ulong, data as *const c_void) };

    if code != 0 {
        return Err("Error mounting");
    }

    Ok(0)
}

pub fn run_automount(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Automount(_a) = &unit.kind else {
        return Err("Not an automount");
    };

    Ok(0)
}

pub fn run_swap<P: Pager>(unit: &Unit, pager: &P) -> Result<i32, &'static str> {
    let UnitKind::Swap(s) = &unit.kind else {
        return Err("Not a swap");
    };

    let path = pager.find(&s.what_handle).as_ptr();

    let swap_flags = s.flags;

    let code = 
    unsafe { libc::swapon(path, swap_flags as c_int) };

    if code != 0 {
        return Err("Swap failed");
    }

    Ok(0)
}

pub fn run_path(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Path(_p) = &unit.kind else {
        return Err("Not a path");
    };

    Ok(0)
}

pub fn run_device<P: Pager>(unit: &Unit, pager: &P) -> Result<i32, &'static str> {
    let UnitKind::Device(d) = &unit.kind else {
        return Err("Not a device");
    };

    let path = match d.sysfs_path_handle {
        Some(ph) => pager.find(&ph).as_ptr(),
        None => return Err("Device impossible to find"),
    };

    let exists = unsafe { libc::access(path, libc::F_OK) == 0 };

    if exists {
        Ok(0)
    } else {
        Err("Device path not present")
    }
}

pub fn run_slice<P: Pager>(unit: &Unit, pager: &P) -> Result<i32, &'static str> {
    let UnitKind::Slice(s) = &unit.kind else {
        return Err("Not a slice");
    };

    let path = match s.parent_slice_handle {
        Some(ph) => pager.find(&ph).as_ptr(),
        None => return Err("No Slice handle"),
    };

    let mode: libc::mode_t = 0o755;
    let code = unsafe { libc::mkdir(path, mode) };
    if code == 0 {
        return Ok(0)
    }

    Ok(0)
}

pub fn run_scope(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Scope(_s) = &unit.kind else {
        return Err("Not a scope");
    };

    Ok(0)
}