use std::ffi::CStr;

use oxide::unit::read::{self, DirEntry};
use libc::{self, c_void};

#[test]
fn read_entries() {
    let path = c"/home/alin/test-init/unit/t2";
    let entries = [
        c"01-mount-filesystems.txt",
        c"02-seed-entropy.txt",
        c"03-configure-network.txt",
        c"04-syslog-daemon.txt",
        c"06-sync-clock.txt",
        c"07-db-migrate.txt",
        c"08-cache-worker.txt",
        c"09-api-gateway.txt",
        c"10-health-monitor.txt",
        c"out",
        c"scripts",
        c".",
        c".."
    ];

    let mut dir_guard = read::open_dir(path).expect("Could not open dir");
    let mut entry = DirEntry { filename: [0;256], written: 0};
    loop {
        let code = read::read_dir_entry(&mut dir_guard, &mut entry);
        if code != 0 {
            break;
        }

        let filename = CStr::from_bytes_until_nul(&entry.filename).expect("Filename has no null");
        unsafe { libc::write(1, b"Filename ".as_ptr() as *const c_void, 9); }
        unsafe { libc::write(1, filename.as_ptr() as *const c_void, filename.count_bytes()); }

        match entries.contains(&filename) {
            true => { 
                unsafe { libc::write(1, b" 1\n".as_ptr() as *const c_void, 3); }
            }
            false => {
                unsafe { libc::write(1, b" 0\n".as_ptr() as *const c_void, 3); }
                assert_eq!(true, false);
            }
        }
    }
}