//! # liora-ffi
//!
//! Stable C ABI exposing the [`liora_core`] engine to the Flutter UI. The
//! Flutter transport (`android/lib/engine/transport.dart`) loads the compiled
//! `libliora_ffi.{so,dylib,dll}` and calls these symbols directly:
//!
//! ```c
//! LioraEngine* liora_engine_new(const char* config_json);
//! void         liora_engine_free(LioraEngine* engine);
//! char*        liora_engine_snapshot_json(LioraEngine* engine);
//! char*        liora_engine_command_json(LioraEngine* engine, const char* command_json);
//! void         liora_string_free(char* s);
//! ```
//!
//! Conventions:
//! * Every `char*` returned by the engine is allocated with `CString::into_raw`
//!   and **must** be released with [`liora_string_free`].
//! * No function ever panics across the boundary: each entry point wraps its
//!   body in `catch_unwind` and returns a null pointer / empty response on an
//!   internal error, so a Rust panic can never crash the Dart isolate.
//! * `LioraEngine` is an opaque handle; Dart treats it as `Opaque`.
//! * The symbols are declared `unsafe extern "C"` (they dereference raw
//!   pointer arguments, per the `# Safety` notes on each function). This is a
//!   Rust-only contract: the emitted C ABI and Dart FFI `lookupFunction` calls
//!   are unchanged, and Dart callers remain responsible for upholding the
//!   documented invariants.

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use liora_core::Engine;

/// Opaque engine handle passed across the FFI boundary.
pub struct LioraEngine(Engine);

/// Create an engine from a JSON config
/// (`data_dir`, `download_root`, `alias`, `discovery`, `listen_port`,
/// `allow_loopback_join`). Returns `NULL` on any failure.
///
/// # Safety
/// `config_json` must be null or a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn liora_engine_new(config_json: *const c_char) -> *mut LioraEngine {
    let engine = catch_unwind(AssertUnwindSafe(|| {
        if config_json.is_null() {
            return None;
        }
        let json = unsafe { CStr::from_ptr(config_json) }.to_str().ok()?;
        Engine::from_config_json(json).ok()
    }))
    .unwrap_or(None);
    match engine {
        Some(e) => Box::into_raw(Box::new(LioraEngine(e))),
        None => std::ptr::null_mut(),
    }
}

/// Shut down and free an engine created by [`liora_engine_new`]. Passing null
/// is a no-op.
///
/// # Safety
/// `handle` must be null or a pointer returned by [`liora_engine_new`] that has
/// not been freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn liora_engine_free(handle: *mut LioraEngine) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let boxed = unsafe { Box::from_raw(handle) };
        boxed.0.shutdown();
    }));
}

/// Serialize the current snapshot to a JSON `char*` (free with
/// [`liora_string_free`]). Returns `NULL` on error.
///
/// # Safety
/// `handle` must be null or a live engine handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn liora_engine_snapshot_json(handle: *mut LioraEngine) -> *mut c_char {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    let json = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        h.0.snapshot_json()
    }));
    into_c_string(json.ok())
}

/// Run one JSON command and return the JSON response `char*` (free with
/// [`liora_string_free`]). Returns `NULL` on error.
///
/// # Safety
/// `handle` and `command_json` must be null-or-valid; `command_json` must be
/// NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn liora_engine_command_json(
    handle: *mut LioraEngine,
    command_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() || command_json.is_null() {
        return std::ptr::null_mut();
    }
    let json = catch_unwind(AssertUnwindSafe(|| {
        let h = unsafe { &*handle };
        let cmd = unsafe { CStr::from_ptr(command_json) }
            .to_str()
            .unwrap_or("");
        h.0.command_json(cmd)
    }));
    into_c_string(json.ok())
}

/// Free a string previously returned by this library. Passing null is a no-op.
///
/// # Safety
/// `s` must be null or a pointer returned by [`liora_engine_snapshot_json`] /
/// [`liora_engine_command_json`] that has not been freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn liora_string_free(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            drop(CString::from_raw(s));
        }
    }
}

/// Convert an owned JSON string into a C string, or null on failure (interior
/// NUL — impossible for our JSON, but handled defensively).
fn into_c_string(json: Option<String>) -> *mut c_char {
    match json {
        Some(s) => match CString::new(s) {
            Ok(c) => c.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        None => std::ptr::null_mut(),
    }
}
