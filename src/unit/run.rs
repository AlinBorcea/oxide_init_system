use core::ffi::{CStr, c_int};

use libc;
use libc::{c_void, c_char};

use crate::data::unit_file::*;
use crate::data::pager::pager::{Pager, SlicePager};
use crate::unit::namespace;

pub fn run_service<P: Pager, M: SlicePager>(unit: &Unit, path: &CStr, pager: &P, multi_pager: &M) -> Result<i32, &'static str> {
    let arg0 = path.as_ptr() as *const c_char;
    let argv: [*const c_char; 2] = [arg0, core::ptr::null()];
    let envp: [*const c_char; 1] = [core::ptr::null()];

    let UnitKind::Service(s) = &unit.kind else {
        return Err("Only Services Allowed");
    };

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

pub fn run_socket(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Socket(_s) = &unit.kind else {
        return Err("Not a socket");
    };

    Ok(0)
}

pub fn run_timer(unit: &Unit) -> Result<i32, &'static str> {
    let UnitKind::Timer(_t) = &unit.kind else {
        return Err("Not a timer");
    };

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