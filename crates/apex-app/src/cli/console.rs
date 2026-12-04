//! The console of the command line on Windows. Release builds are GUI
//! programs (no console window when opened from Explorer), so they start
//! without standard handles: the command line attaches to the console of
//! the shell that started it, and the terminal interface gets a console of
//! its own when there is none. Output that goes to a file or a pipe keeps
//! its handles.
//!
//! cmd.exe does not wait for GUI programs: its prompt comes back while the
//! command still prints. `start /wait apexdesk ...` (or piping the output,
//! `apexdesk cat x.xlsx | more`) waits and keeps %ERRORLEVEL%.

#[cfg(windows)]
pub fn attach(tui: bool) {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn AllocConsole() -> i32;
        fn GetConsoleWindow() -> *mut c_void;
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    // SAFETY: plain Win32 calls without pointers passed in.
    unsafe {
        if !GetConsoleWindow().is_null() {
            return;
        }
        // Output and errors each go to a file or pipe, or to the console:
        // `apexdesk cat x > out.txt` still shows its errors.
        let handles = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
            let h = GetStdHandle(which);
            (which, h, !h.is_null() && h as isize != -1)
        });
        if tui {
            // The interface draws on a console: the shell's one would read
            // the same keys, so it gets its own window.
            AllocConsole();
        } else if handles.iter().any(|&(_, _, redirected)| !redirected) {
            AttachConsole(ATTACH_PARENT_PROCESS);
            // The ones redirected stay where they went.
            for (which, h, redirected) in handles {
                if redirected {
                    SetStdHandle(which, h);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn attach(_tui: bool) {}
