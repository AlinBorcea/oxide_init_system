use std::ffi::CStr;

use oxide::data::pager::{pager::{Pager, SlicePager}, pager_set::PagerSet, simple_pager::SimplePager, multi_pager::MultiPager};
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

    let unit_simple = create_unit(path_simple, &mut pager, &mut multi_pager, &mut pager_set);
    let unit_oneshot = create_unit(path_oneshot, &mut pager, &mut multi_pager, &mut pager_set);
    let unit_forking = create_unit(path_forking, &mut pager, &mut multi_pager, &mut pager_set);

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

fn create_unit(path: &CStr, pager: &mut SimplePager, multi_pager: &mut MultiPager, pager_set: &mut PagerSet) -> Unit {
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY) };
    if fd < 0 {
        assert!(true == false, "Failed opening the file");
    }

    let mut unit = default_service_unit();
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
        unit: &mut unit,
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
    unit
}