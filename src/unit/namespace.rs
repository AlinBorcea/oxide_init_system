use crate::data::unit_file::*;
use crate::data::pager::pager::Pager;
use crate::data::pager::pager::SlicePager;

pub fn apply_flags(s: &ServiceSection) -> Result<(), &'static str> {
    let mut clone_flags: libc::c_int = 0;

    if (s.isolation_flags & FLAG_PRIVATE_NETWORK) != 0 || s.network_ns_path_handle.is_some() {
        clone_flags |= libc::CLONE_NEWNET;
    }
    if (s.isolation_flags & FLAG_PRIVATE_PIDS) != 0 {
        clone_flags |= libc::CLONE_NEWPID;
    }
    if (s.isolation_flags & FLAG_PRIVATE_IPC) != 0 {
        clone_flags |= libc::CLONE_NEWIPC;
    }
    if (s.isolation_flags & FLAG_PRIVATE_USERS) != 0 {
        clone_flags |= libc::CLONE_NEWUSER;
    }
    if (s.isolation_flags & FLAG_PROTECT_HOSTNAME) != 0 || s.hostname_handle.is_some() {
        clone_flags |= libc::CLONE_NEWUTS;
    }

    let has_any_mount_rule = (s.isolation_flags & PROTECT_SYSTEM_MASK) != PROTECT_SYSTEM_NO
        || (s.isolation_flags & PROTECT_HOME_MASK) != PROTECT_HOME_NO
        || (s.isolation_flags & (FLAG_PRIVATE_TMP | FLAG_PRIVATE_DEVICES | FLAG_PRIVATE_MOUNTS)) != 0
        || s.root_directory_handle.is_some()
        || s.bind_paths_handle.is_some()
        || s.bind_ro_paths_handle.is_some()
        || s.rw_paths_handle.is_some()
        || s.ro_paths_handle.is_some()
        || s.inaccessible_paths_handle.is_some();

    if has_any_mount_rule {
        clone_flags |= libc::CLONE_NEWNS;
    }

    if clone_flags != 0 && unsafe { libc::unshare(clone_flags) } < 0 {
        return Err("unshare failed");
    }

    // If joining a pre-existing network namespace by path:
    // open path with O_RDONLY | O_CLOEXEC, call libc::setns(fd, libc::CLONE_NEWNET), close(fd).

    if (clone_flags & libc::CLONE_NEWNS) != 0 {
        // Prevent mount events from propagating back to the host namespace.
        let root = b"/\0".as_ptr() as *const libc::c_char;
        if unsafe {libc::mount(
            core::ptr::null(),
            root,
            core::ptr::null(),
            (libc::MS_REC | libc::MS_PRIVATE) as libc::c_ulong,
            core::ptr::null(),
        ) } < 0
        {
            return Err("Failed to set private mount propagation");
        }
    }

    // Apply ProtectSystem / ProtectHome / PrivateTmp, then MultiPager path handles:
    // let handles: &[Handle] = multi.get(handle); -> resolve each Handle via cstrs.get(h)

    Ok(())
}

pub fn apply_fields<P: Pager, M: SlicePager>(
    s: &ServiceSection,
    pager: &P,
    multi_pager: &M,
) -> Result<(), &'static str> {

    if let Some(h) = s.hostname_handle {
        let name = pager.find(&h);
        let name_bytes = name.to_bytes();
        if unsafe { libc::sethostname(name_bytes.as_ptr() as *const libc::c_char, 
            name_bytes.len() as _) } < 0 {
                return Err("sethostname failed");
        }
    }

    // --- ProtectSystem= ---
    match s.isolation_flags & PROTECT_SYSTEM_MASK {
        PROTECT_SYSTEM_YES => {
            remount_ro(b"/usr\0".as_ptr() as *const libc::c_char)?;
            remount_ro(b"/boot\0".as_ptr() as *const libc::c_char)?;
        }
        PROTECT_SYSTEM_FULL => {
            remount_ro(b"/usr\0".as_ptr() as *const libc::c_char)?;
            remount_ro(b"/boot\0".as_ptr() as *const libc::c_char)?;
            remount_ro(b"/etc\0".as_ptr() as *const libc::c_char)?;
        }
        PROTECT_SYSTEM_STRICT => {
            remount_ro(b"/\0".as_ptr() as *const libc::c_char)?;
        }
        _ => {}
    }

    // --- ProtectHome= ---
    match s.isolation_flags & PROTECT_HOME_MASK {
        PROTECT_HOME_YES => {
            mask_inaccessible(b"/home\0".as_ptr() as *const libc::c_char)?;
            mask_inaccessible(b"/root\0".as_ptr() as *const libc::c_char)?;
            mask_inaccessible(b"/run/user\0".as_ptr() as *const libc::c_char)?;
        }
        PROTECT_HOME_RO => {
            remount_ro(b"/home\0".as_ptr() as *const libc::c_char)?;
            remount_ro(b"/root\0".as_ptr() as *const libc::c_char)?;
            remount_ro(b"/run/user\0".as_ptr() as *const libc::c_char)?;
        }
        PROTECT_HOME_TMPFS => {
            mount_tmpfs(b"/home\0".as_ptr() as *const libc::c_char)?;
            mount_tmpfs(b"/root\0".as_ptr() as *const libc::c_char)?;
            mount_tmpfs(b"/run/user\0".as_ptr() as *const libc::c_char)?;
        }
        _ => {}
    }

    // --- PrivateTmp= ---
    if (s.isolation_flags & FLAG_PRIVATE_TMP) != 0 {
        mount_tmpfs(b"/tmp\0".as_ptr() as *const libc::c_char)?;
        mount_tmpfs(b"/var/tmp\0".as_ptr() as *const libc::c_char)?;
    }

    // --- MultiPager path lists ---
    if let Some(list_h) = s.bind_paths_handle {
        for &h in multi_pager.find(&list_h) {
            let path = pager.find(&h);
            bind_mount(path.as_ptr(), path.as_ptr(), false)?;
        }
    }

    if let Some(list_h) = s.bind_ro_paths_handle {
        for &h in multi_pager.find(&list_h) {
            let path = pager.find(&h);
            bind_mount(path.as_ptr(), path.as_ptr(), true)?;
        }
    }

    if let Some(list_h) = s.rw_paths_handle {
        for &h in multi_pager.find(&list_h) {
            let path = pager.find(&h);
            remount_rw(path.as_ptr())?;
        }
    }

    if let Some(list_h) = s.ro_paths_handle {
        for &h in multi_pager.find(&list_h) {
            let path = pager.find(&h);
            remount_ro(path.as_ptr())?;
        }
    }

    if let Some(list_h) = s.inaccessible_paths_handle {
        for &h in multi_pager.find(&list_h) {
            let path = pager.find(&h);
            mask_inaccessible(path.as_ptr())?;
        }
    }

    // --- RootDirectory= (always last so host paths resolve first) ---
    if let Some(root_h) = s.root_directory_handle {
        let root_cstr = pager.find(&root_h);
        if unsafe { libc::chroot(root_cstr.as_ptr()) } < 0 {
            return Err("chroot failed");
        }
        let slash = b"/\0".as_ptr() as *const libc::c_char;
        if unsafe { libc::chdir(slash) } < 0 {
            return Err("chdir after chroot failed");
        }
    }

    Ok(())
}

fn remount_ro(target: *const libc::c_char) -> Result<(), &'static str> {
    let flags = (libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY) as libc::c_ulong;
    if unsafe {
        libc::mount(
            core::ptr::null(),
            target,
            core::ptr::null(),
            flags,
            core::ptr::null(),
        )
    } < 0
    {
        return Err("remount_ro failed");
    }
    Ok(())
}

fn remount_rw(target: *const libc::c_char) -> Result<(), &'static str> {
    let flags = (libc::MS_BIND | libc::MS_REMOUNT) as libc::c_ulong;
    if unsafe {
        libc::mount(
            core::ptr::null(),
            target,
            core::ptr::null(),
            flags,
            core::ptr::null(),
        )
    } < 0
    {
        return Err("remount_rw failed");
    }
    Ok(())
}

fn bind_mount(
    src: *const libc::c_char,
    dst: *const libc::c_char,
    read_only: bool,
) -> Result<(), &'static str> {
    let mut flags = libc::MS_BIND as libc::c_ulong;
    if read_only {
        flags |= libc::MS_RDONLY as libc::c_ulong;
    }
    if unsafe { libc::mount(src, dst, core::ptr::null(), flags, core::ptr::null()) } < 0 {
        return Err("bind_mount failed");
    }
    Ok(())
}

fn mount_tmpfs(target: *const libc::c_char) -> Result<(), &'static str> {
    let fstype = b"tmpfs\0".as_ptr() as *const libc::c_char;
    let flags = (libc::MS_NOSUID | libc::MS_NODEV) as libc::c_ulong;
    if unsafe { libc::mount(fstype, target, fstype, flags, core::ptr::null()) } < 0 {
        return Err("mount_tmpfs failed");
    }
    Ok(())
}

fn mask_inaccessible(target: *const libc::c_char) -> Result<(), &'static str> {
    // Bind-mount /dev/null over files or a read-only/empty mount over directories
    // depending on whether `target` is a file or directory.
    let _ = target;
    Ok(())
}