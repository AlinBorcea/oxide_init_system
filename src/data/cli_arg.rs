use core::ffi::{c_char};

pub fn cstr_to_argv(s: &mut [u8], argv: &mut [*const c_char]) -> Result<usize, &'static str> {
    if argv.is_empty() {
        return Err("argv buffer is empty");
    }

    let nul_pos = s
        .iter()
        .position(|&b| b == 0)
        .ok_or("Input buffer is missing NUL terminator")?;

    let ptr = s.as_mut_ptr();
    let mut count = 0;
    let mut i = 0;

    while i < nul_pos {
        while i < nul_pos && unsafe { *ptr.add(i) } == b' ' {
            i += 1;
        }
        if i >= nul_pos {
            break;
        }

        if count >= argv.len() {
            return Err("Too many arguments for argv");
        }

        let start = i;
        let mut end = start;
        while end < nul_pos && unsafe { *ptr.add(end) } != b' ' {
            end += 1;
        }

        let next_i = if end < nul_pos {
            unsafe {
                *ptr.add(end) = 0;
            }
            end + 1
        } else {
            nul_pos
        };

        //let cstr = unsafe { CStr::from_ptr(ptr.add(start) as *const core::ffi::c_char) };
        argv[count] = unsafe { ptr.add(start) as *const c_char };
        count += 1;
        i = next_i;
    }

    if count == 0 {
        return Err("No arguments found");
    }

    Ok(count)
}

#[test]
fn test_cstr_to_argv() {
    let mut line = b"ls -lh /home/code /home/docs\0".to_owned();
    let mut argv = [c"".as_ptr();5];
    let args_read = cstr_to_argv(&mut line, &mut argv).expect("Error");
    assert_eq!(args_read, 4);
}