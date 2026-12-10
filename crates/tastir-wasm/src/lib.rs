//! The Tastir core as a wasm32 module, with a raw memory ABI and no wasm-bindgen, as in D1.
//!
//! The host (`tools/conformance-wasm.mjs` for the conformance suite) writes bytes into the
//! module's memory and reads the answer back:
//!
//! ```text
//! alloc(len) -> ptr                    reserve len bytes the host then fills
//! dealloc(ptr, len)                    give them back
//! add_font(path_ptr, path_len, data_ptr, data_len)
//!                                      register the bytes of a font under a name (the path a
//!                                      case or an intent uses); `measure` finds it by its SHA-256
//! handle(line_ptr, line_len) -> len    answer one protocol line; read len bytes at out_ptr()
//! call(request_ptr, request_len) -> len
//!                                      run one tool ([`api`]); read len bytes at out_ptr()
//! failed() -> 0 or 1                   whether the last `call` answered with an error message
//! out_ptr() -> ptr                     the last answer (valid until the next handle or call)
//! ```
//!
//! The protocol itself is `tastir_conformance`, the same code the CLI runs natively; that is what
//! makes a byte-for-byte comparison of native and wasm32 answers meaningful. The tools of [`api`]
//! are `tastir_surface`, shared with the command line, the MCP server and the Python binding. The
//! npm package `@tastir/core` (`packages/core`) is the JavaScript face of this module.

use std::collections::HashMap;

use tastir_conformance::FontSource;

pub mod api;

/// Fonts the host has handed over, by the name it gave each (the path the cases use), and by the
/// SHA-256 of their bytes, the name a probe fragment gives a face (`measure`).
#[derive(Default)]
pub struct HostFonts {
    by_name: HashMap<String, Vec<u8>>,
    /// SHA-256 to the name of a font with those bytes.
    by_sha256: HashMap<String, String>,
}

impl HostFonts {
    /// Keep the bytes of a font under `name`, replacing what was there.
    pub fn insert(&mut self, name: String, data: Vec<u8>) {
        if let Some(old) = self.by_name.remove(&name) {
            let sha = tastir_core::typeset::sha256_hex(&old);
            if self.by_sha256.get(&sha) == Some(&name) {
                self.by_sha256.remove(&sha);
                // Another name may hold the same bytes.
                if let Some((other, _)) = self.by_name.iter().find(|(_, d)| **d == old) {
                    self.by_sha256.insert(sha, other.clone());
                }
            }
        }
        self.by_sha256
            .entry(tastir_core::typeset::sha256_hex(&data))
            .or_insert_with(|| name.clone());
        self.by_name.insert(name, data);
    }
}

impl FontSource for HostFonts {
    fn font_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
        self.by_name
            .get(path)
            .cloned()
            .ok_or_else(|| format!("font `{path}` was not provided by the host (add_font)"))
    }
}

impl tastir_surface::measure::FontsBySha for HostFonts {
    fn by_sha256(&self, sha256: &str) -> Option<&[u8]> {
        let name = self.by_sha256.get(sha256)?;
        self.by_name.get(name).map(Vec::as_slice)
    }
}

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
// Why `unsafe` is allowed here, and only here: without wasm-bindgen, a wasm32 module exchanges data
// with its host through its linear memory. The exports must keep their names (`no_mangle`, an
// unsafe attribute in edition 2024), and the module must turn the host's (pointer, length) pairs
// back into slices (`slice::from_raw_parts`). Each pointer comes from `alloc` below, and the host
// writes exactly `len` bytes there before the call, so the slices are valid for their length.
mod abi {
    use std::cell::{Cell, RefCell};

    use tastir_conformance::Implementation;

    use super::HostFonts;

    thread_local! {
        static IMP: RefCell<Implementation<HostFonts>> =
            RefCell::new(Implementation::new(HostFonts::default()));
        static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static FAILED: Cell<bool> = const { Cell::new(false) };
    }

    /// Reserve `len` bytes for the host to fill.
    #[unsafe(no_mangle)]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        // A boxed slice has exactly `len` bytes, so `dealloc` can rebuild the same layout.
        Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>()
    }

    /// Give back bytes from `alloc`.
    ///
    /// # Safety
    /// `ptr` and `len` must come from one `alloc(len)` call, not freed yet.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
    }

    unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
        if len == 0 {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }

    /// Register the bytes of a font under the path the cases use.
    ///
    /// # Safety
    /// Both (pointer, length) pairs must point to bytes the host wrote into memory from `alloc`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn add_font(
        path_ptr: *const u8,
        path_len: usize,
        data_ptr: *const u8,
        data_len: usize,
    ) {
        let path = String::from_utf8_lossy(unsafe { bytes(path_ptr, path_len) }).into_owned();
        let data = unsafe { bytes(data_ptr, data_len) }.to_vec();
        IMP.with(|imp| {
            let mut imp = imp.borrow_mut();
            imp.forget_font(&path);
            imp.source_mut().insert(path, data);
        });
    }

    /// Answer one protocol line; returns the length of the answer, read at `out_ptr()`.
    ///
    /// # Safety
    /// The pair must point to `line_len` bytes the host wrote into memory from `alloc`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn handle(line_ptr: *const u8, line_len: usize) -> usize {
        let line = String::from_utf8_lossy(unsafe { bytes(line_ptr, line_len) }).into_owned();
        let answer = IMP.with(|imp| imp.borrow_mut().handle_line(&line));
        keep(answer)
    }

    fn keep(answer: String) -> usize {
        OUT.with(|o| {
            *o.borrow_mut() = answer.into_bytes();
            o.borrow().len()
        })
    }

    /// Run one tool (see [`crate::api`]); returns the length of the answer, read at `out_ptr()`.
    /// When `failed()` is then 1, the answer is an error message and not the tool's output.
    ///
    /// # Safety
    /// The pair must point to `request_len` bytes the host wrote into memory from `alloc`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn call(request_ptr: *const u8, request_len: usize) -> usize {
        let request =
            String::from_utf8_lossy(unsafe { bytes(request_ptr, request_len) }).into_owned();
        let result = IMP.with(|imp| crate::api::call(&mut imp.borrow_mut(), &request));
        FAILED.with(|f| f.set(result.is_err()));
        keep(result.unwrap_or_else(|message| message))
    }

    /// Whether the last `call` failed.
    #[unsafe(no_mangle)]
    pub extern "C" fn failed() -> u32 {
        FAILED.with(|f| u32::from(f.get()))
    }

    /// The last answer.
    #[unsafe(no_mangle)]
    pub extern "C" fn out_ptr() -> *const u8 {
        OUT.with(|o| o.borrow().as_ptr())
    }
}
