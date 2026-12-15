use std::ffi::CStr;

use oxide::data::pager::{pager::{Pager}, pager_set::PagerSet, simple_pager::SimplePager, multi_pager::MultiPager};
use oxide::data::unit_file::*;
use oxide::unit::{parse, run};

use libc::{self, c_void};

#[test]
fn run_script() {
    let path_simple = c"/home/alin/test-init/run/simple.service";
    let path_oneshot = c"/home/alin/test-init/run/oneshot.service";
    let path_forking = c"/home/alin/test-init/run/forking.service";

    let pager_opt = SimplePager::new(1, 1024, 512, 20, 5, 1);
    let mut pager = pager_opt.unwrap();

    let multi_pager_opt = MultiPager::new(1, 20, 100, 10, 5, 1);
    let mut multi_pager = multi_pager_opt.unwrap();

    let pager_set_opt = PagerSet::new(1, 1024, 128, 20, 5, 1);
    let mut pager_set = pager_set_opt.unwrap();

    let mut unit_simple = default_service_unit();
    let mut unit_oneshot = default_service_unit();
    let mut unit_forking= default_service_unit();

    create_unit(&mut unit_simple, path_simple, &mut pager, &mut multi_pager, &mut pager_set);
    create_unit(&mut unit_oneshot, path_oneshot, &mut pager, &mut multi_pager, &mut pager_set);
    create_unit(&mut unit_forking, path_forking, &mut pager, &mut multi_pager, &mut pager_set);

    let UnitKind::Service(s) = &unit_simple.kind else {
        assert!(true == false, "Impossible type of kind found");
        return;
    };

    let simple_path = pager.find(&s.exec_start_handle);
    run::run_service(&unit_simple, simple_path, &pager, &multi_pager).expect("Simple Service failed");

    let UnitKind::Service(s) = &unit_oneshot.kind else {
        assert!(true == false, "Impossible type of kind found");
        return;
    };

    let oneshot_path = pager.find(&s.exec_start_handle);
    run::run_service(&unit_oneshot, oneshot_path, &pager, &multi_pager).expect("Oneshot Service failed");

    let UnitKind::Service(s) = &unit_forking.kind else {
        assert!(true == false, "Impossible type of kind found");
        return;
    };

    let forking_path = pager.find(&s.exec_start_handle);
    run::run_service(&unit_forking, forking_path, &pager, &multi_pager).expect("Forking Service failed");

    //unsafe { libc::sleep(5); }
}

fn create_unit(unit: &mut Unit, path: &CStr, pager: &mut SimplePager, multi_pager: &mut MultiPager, pager_set: &mut PagerSet) {
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY) };
    if fd < 0 {
        assert!(true == false, "Failed opening the file");
    }

    match pager_set.append(path) {
        Some(handle) => unit.id = Some(handle),
        None => { 
            unsafe { libc::close(fd); }
            assert!(true == false, "Failed appending file simple.service");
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
}

#[test]
fn test_run_socket_stream() {
    let path = c"/home/alin/test-init/run/stream.socket";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_socket_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);

    let fd = run::run_socket(&unit, &pager).expect("run_socket should bind stream socket");
    assert!(fd >= 0);

    unsafe {
        libc::close(fd);
        libc::unlink(c"/home/alin/test-init/run/stream.sock".as_ptr());
    }
}

#[test]
fn test_run_socket_dgram() {
    let path = c"/home/alin/test-init/run/dgram.socket";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_socket_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);

    let fd = run::run_socket(&unit, &pager).expect("run_socket should bind stream socket");
    assert!(fd >= 0);

    unsafe {
        libc::close(fd);
        libc::unlink(c"/home/alin/test-init/run/dgram.sock".as_ptr());
    }
}

#[test]
fn test_run_socket_fifo() {
    let path = c"/home/alin/test-init/run/fifo.socket";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_socket_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);

    let fd = run::run_socket(&unit, &pager).expect("run_socket should bind stream socket");
    assert!(fd >= 0);

    unsafe {
        libc::close(fd);
        libc::unlink(c"/home/alin/test-init/run/fifo.sock".as_ptr());
    }
}

#[test]
fn test_run_timer_zero_interval_fails() {
    let path = c"/home/alin/test-init/run/zero.timer";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_timer_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);
    let res = run::run_timer(&unit);
    assert_eq!(res, Err("Timer has no configured trigger interval"));
}

#[test]
fn test_run_timer_armed() {
    let path = c"/home/alin/test-init/run/active.timer";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_timer_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);
    let code = run::run_timer(&unit).expect("run_timer should arm timerfd");
    assert_eq!(code, 0);
}

#[test]
fn test_run_mount_invalid_target_fails() {
    let path = c"/home/alin/test-init/run/mnt1.mount";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_mount_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);
    let res = run::run_mount(&unit, &pager);
    assert!(res.is_err());
}

#[test]
fn test_run_mount_bind() {
    let path = c"/home/alin/test-init/run/mnt.mount";
    let mut pager = SimplePager::new(1, 1024, 512, 20, 5, 1).unwrap();
    let mut multi_pager = MultiPager::new(1, 20, 100, 10, 5, 1).unwrap();
    let mut pager_set = PagerSet::new(1, 1024, 128, 20, 5, 1).unwrap();

    let mut unit = default_mount_unit();
    create_unit(&mut unit, path, &mut pager, &mut multi_pager, &mut pager_set);
    let code = run::run_mount(&unit, &pager).expect("run_mount should succeed");
    assert_eq!(code, 0);

    // Clean up mount after test so /home/alin/test-init/run/mnt-dst can be removed
    unsafe {
        libc::umount2(c"/home/alin/test-init/run/mnt-dst".as_ptr(), 0);
    }
}