//! A robot's CAD made light enough to draw: a STEP file read through the system's OpenCASCADE (when this build
//! has it, [`READS_STEP`]) into a full GLB, then simplified to [`BUDGET`] triangles with its parts listed, so a
//! person can pick the camera parts and say which way is up. Runs as its own process (`atlas-step`), so the app
//! never waits on it and cancelling is ending it.

pub mod glb;
pub mod simplify;

use std::path::Path;

pub use simplify::{CAMERA_WORDS, Light, Part, has_word, simplify};

/// Whether this build reads STEP (it was built where OpenCASCADE's headers were).
pub const READS_STEP: bool = cfg!(occt);

/// Triangles in a light robot, every placed copy counted: enough to read a robot's shape, its team number and its
/// camera cases at the size a 3D view draws it, and small enough (a few MB) that every view loads it at once.
pub const BUDGET: usize = 300_000;

/// How far a tessellated surface may stray from the CAD (millimetres): flat faces are exact whatever this is, and
/// at robot scale half a millimetre on a curve cannot be seen.
pub const DEFLECTION_MM: f64 = 0.5;

#[cfg(occt)]
mod occt {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;

    type Progress = unsafe extern "C" fn(*mut c_void, *const c_char, c_int);

    unsafe extern "C" {
        fn atlas_step_to_glb(
            input: *const c_char,
            output: *const c_char,
            deflection_mm: f64,
            progress: Progress,
            ctx: *mut c_void,
            err: *mut c_char,
            err_len: usize,
        ) -> c_int;
    }

    unsafe extern "C" fn relay(ctx: *mut c_void, step: *const c_char, percent: c_int) {
        // SAFETY: `ctx` is the `&mut &mut dyn FnMut` `convert` passed for this call, alive until it returns, and
        // `step` is one of occt.cpp's static C strings.
        unsafe {
            let report = &mut *ctx.cast::<&mut dyn FnMut(&str, i32)>();
            report(CStr::from_ptr(step).to_str().unwrap_or("step"), percent);
        }
    }

    pub fn convert(
        input: &Path,
        output: &Path,
        deflection_mm: f64,
        mut report: &mut dyn FnMut(&str, i32),
    ) -> Result<(), String> {
        let path = |p: &Path| {
            CString::new(p.as_os_str().as_encoded_bytes())
                .map_err(|_| "a path with a NUL in it".to_string())
        };
        let (input, output) = (path(input)?, path(output)?);
        let mut err = vec![0u8; 512];
        let ctx: *mut &mut dyn FnMut(&str, i32) = &raw mut report;
        // SAFETY: both paths are NUL-terminated and live through the call; `err` is writable for its length;
        // `relay` reads `ctx` only during the call, while `report` is borrowed here.
        let status = unsafe {
            atlas_step_to_glb(
                input.as_ptr(),
                output.as_ptr(),
                deflection_mm,
                relay,
                ctx.cast(),
                err.as_mut_ptr().cast(),
                err.len(),
            )
        };
        if status == 0 {
            return Ok(());
        }
        let end = err.iter().position(|&b| b == 0).unwrap_or(err.len());
        Err(String::from_utf8_lossy(&err[..end]).into_owned())
    }
}

/// Reads a STEP file into a full GLB at `output` (the STEP's own axes, metres), reporting (step, percent).
///
/// # Errors
/// When the file cannot be read, or this build has no STEP reader.
pub fn step_to_glb(
    input: &Path,
    output: &Path,
    report: &mut dyn FnMut(&str, i32),
) -> Result<(), String> {
    #[cfg(occt)]
    {
        occt::convert(input, output, DEFLECTION_MM, report)
    }
    #[cfg(not(occt))]
    {
        let _ = (input, output, report);
        Err("this build of Atlas does not read STEP files (it was built without OpenCASCADE); export a GLB from the CAD instead".into())
    }
}
