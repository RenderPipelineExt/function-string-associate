use std::{
    any::Any,
    ffi::{c_char, c_int, c_void},
    io,
    panic::{self, AssertUnwindSafe},
    sync::Once,
};

use tracing::error;

use crate::ffi;

pub const IDP_INTERFACE_VERSION: c_int = 900;
pub const PLUGIN_HIDE: c_int = 0x0010;
pub const PLUGIN_MULTI: c_int = 0x0100;

#[repr(C)]
pub struct Plugin {
    pub version: c_int,
    pub flags: c_int,
    pub init: unsafe extern "C" fn() -> *mut c_void,
    pub term: Option<unsafe extern "C" fn()>,
    pub run: Option<unsafe extern "C" fn(usize) -> bool>,
    pub comment: *const c_char,
    pub help: *const c_char,
    pub wanted_name: *const c_char,
    pub wanted_hotkey: *const c_char,
}

#[repr(C)]
pub struct Action {
    pub name: *const c_char,
    pub label: *const c_char,
    pub shortcut: *const c_char,
    pub tooltip: *const c_char,
    pub replaces: *const c_char,
    pub activate: extern "C" fn(u64),
    pub in_popup: bool,
}

#[repr(C)]
pub struct PluginInfo {
    pub menu_name: *const c_char,
    pub menu_label: *const c_char,
    pub menu_parent: *const c_char,
    pub menu_path: *const c_char,
    pub popup_path: *const c_char,
    pub actions: *const Action,
    pub action_count: usize,
}

struct MessageWriter(Vec<u8>);

unsafe impl Sync for Plugin {}

unsafe impl Sync for Action {}

unsafe impl Sync for PluginInfo {}

impl io::Write for MessageWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for MessageWriter {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            ffi::message(&String::from_utf8_lossy(&self.0));
        }
    }
}

unsafe extern "C" {
    fn ffi_plugin_create(info: *const PluginInfo) -> *mut c_void;
}

pub fn create(name: &'static str, info: &'static PluginInfo) -> *mut c_void {
    static SETUP: Once = Once::new();

    SETUP.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_writer(move || MessageWriter(format!("[{name}] ").into_bytes()))
            .without_time()
            .with_target(false)
            .with_ansi(false)
            .try_init();

        panic::set_hook(Box::new(move |info| {
            let location = info
                .location()
                .map(|l| format!(" at {}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_default();

            let full_message = format!(
                "{name} panicked: {}{location}",
                panic_message(info.payload())
            );

            error!("{full_message}");
            ffi::warning(&full_message);
        }));
    });

    unsafe { ffi_plugin_create(info) }
}

pub fn guard(action: impl FnOnce()) {
    let _ = panic::catch_unwind(AssertUnwindSafe(action));
}

fn panic_message(payload: &dyn Any) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unknown panic".to_string()
    }
}
