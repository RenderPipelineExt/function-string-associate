use std::{
    ffi::{CString, c_char, c_int, c_void},
    ops::Range,
    path::PathBuf,
    ptr,
};

pub const BAD_ADDRESS: u64 = u64::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StringItem {
    pub address: u64,
    pub length: i32,
    pub kind: i32,
}

pub struct Segment {
    pub range: Range<u64>,
    pub executable: bool,
}

pub struct WaitBox(());

pub enum Field<'a> {
    Text(&'a mut String),
    MultilineText(&'a mut String),
    Choice {
        items: &'a [String],
        selected: &'a mut usize,
    },
    Checkboxes(&'a mut u16),
    Number(&'a mut i64),
}

enum NativeField {
    Text(*mut c_void),
    MultilineText(*mut c_void),
    Choice(*mut c_void, Box<c_int>),
    Checkboxes(Box<u16>),
    Number(Box<i64>),
}

type StringSink = unsafe extern "C" fn(*mut c_void, *const c_char, usize);
type AddressSink = unsafe extern "C" fn(*mut c_void, u64);

unsafe extern "C" {
    fn ffi_segment_count() -> usize;
    fn ffi_segment(
        index: usize,
        start: *mut u64,
        end: *mut u64,
        permissions: *mut u8,
        kind: *mut u8,
    ) -> bool;
    fn ffi_read(address: u64, buffer: *mut u8, length: usize) -> usize;
    fn ffi_has_fixup(address: u64) -> bool;
    fn ffi_refs_to(address: u64, from_code: bool, sink: AddressSink, context: *mut c_void);
    fn ffi_function_start(address: u64) -> u64;
    fn ffi_function_name(address: u64, sink: StringSink, context: *mut c_void);
    fn ffi_short_name(address: u64, sink: StringSink, context: *mut c_void);
    fn ffi_root_filename(sink: StringSink, context: *mut c_void);
    fn ffi_address_size() -> usize;
    fn ffi_function_count() -> usize;
    fn ffi_function_by_index(index: usize) -> u64;
    fn ffi_is_function_start(address: u64) -> bool;
    fn ffi_comment(address: u64, repeatable: bool, sink: StringSink, context: *mut c_void);
    fn ffi_set_comment(address: u64, comment: *const c_char, repeatable: bool) -> bool;
    fn ffi_function_comment(address: u64, repeatable: bool, sink: StringSink, context: *mut c_void);
    fn ffi_set_function_comment(address: u64, comment: *const c_char, repeatable: bool) -> bool;
    fn ffi_commented_addresses(sink: AddressSink, context: *mut c_void);
    fn ffi_build_string_list() -> usize;
    fn ffi_string_item(index: usize, item: *mut StringItem) -> bool;
    fn ffi_string_contents(item: *const StringItem, sink: StringSink, context: *mut c_void);
    fn ffi_user_directory(sink: StringSink, context: *mut c_void);
    fn ffi_message(text: *const c_char);
    fn ffi_info(text: *const c_char);
    fn ffi_warning(text: *const c_char);
    fn ffi_show_wait_box(text: *const c_char);
    fn ffi_replace_wait_box(text: *const c_char);
    fn ffi_hide_wait_box();
    fn ffi_user_cancelled() -> bool;
    fn ffi_request_refresh();
    fn ffi_qstring_new(data: *const c_char, length: usize) -> *mut c_void;
    fn ffi_qstring_read(text: *const c_void, sink: StringSink, context: *mut c_void);
    fn ffi_qstring_free(text: *mut c_void);
    fn ffi_qstrvec_new() -> *mut c_void;
    fn ffi_qstrvec_push(items: *mut c_void, data: *const c_char, length: usize);
    fn ffi_qstrvec_free(items: *mut c_void);
    fn ffi_textctrl_new(data: *const c_char, length: usize) -> *mut c_void;
    fn ffi_textctrl_read(text: *const c_void, sink: StringSink, context: *mut c_void);
    fn ffi_textctrl_free(text: *mut c_void);
    fn ffi_ask_form(form: *const c_char, args: *const *mut c_void, count: usize) -> c_int;
}

impl WaitBox {
    pub fn show(text: &str) -> Self {
        unsafe { ffi_show_wait_box(c_string(text).as_ptr()) };
        Self(())
    }

    pub fn replace(&self, text: &str) {
        unsafe { ffi_replace_wait_box(c_string(text).as_ptr()) };
    }

    pub fn cancelled(&self) -> bool {
        unsafe { ffi_user_cancelled() }
    }
}

impl Drop for WaitBox {
    fn drop(&mut self) {
        unsafe { ffi_hide_wait_box() };
    }
}

impl NativeField {
    fn new(field: &Field) -> Self {
        match field {
            Field::Text(text) => {
                Self::Text(unsafe { ffi_qstring_new(text.as_ptr().cast(), text.len()) })
            }
            Field::MultilineText(text) => {
                Self::MultilineText(unsafe { ffi_textctrl_new(text.as_ptr().cast(), text.len()) })
            }
            Field::Choice { items, selected } => {
                let list = unsafe { ffi_qstrvec_new() };

                for item in items.iter() {
                    unsafe { ffi_qstrvec_push(list, item.as_ptr().cast(), item.len()) };
                }

                Self::Choice(list, Box::new(c_int::try_from(**selected).unwrap_or(0)))
            }
            Field::Checkboxes(bits) => Self::Checkboxes(Box::new(**bits)),
            Field::Number(value) => Self::Number(Box::new(**value)),
        }
    }

    fn push_args(&mut self, args: &mut Vec<*mut c_void>) {
        match self {
            Self::Text(text) | Self::MultilineText(text) => args.push(*text),
            Self::Choice(list, selected) => {
                args.push(*list);
                args.push(ptr::from_mut(selected.as_mut()).cast());
            }
            Self::Checkboxes(bits) => args.push(ptr::from_mut(bits.as_mut()).cast()),
            Self::Number(value) => args.push(ptr::from_mut(value.as_mut()).cast()),
        }
    }

    fn write_back(&self, field: &mut Field) {
        match (self, field) {
            (Self::Text(native), Field::Text(text)) => {
                **text = collect_string(|sink, context| unsafe {
                    ffi_qstring_read(*native, sink, context)
                });
            }
            (Self::MultilineText(native), Field::MultilineText(text)) => {
                **text = collect_string(|sink, context| unsafe {
                    ffi_textctrl_read(*native, sink, context)
                });
            }
            (Self::Choice(_, native), Field::Choice { selected, .. }) => {
                **selected = usize::try_from(**native).unwrap_or(0);
            }
            (Self::Checkboxes(native), Field::Checkboxes(bits)) => **bits = **native,
            (Self::Number(native), Field::Number(value)) => **value = **native,
            _ => unreachable!("native field built from a different field kind"),
        }
    }
}

impl Drop for NativeField {
    fn drop(&mut self) {
        match self {
            Self::Text(text) => unsafe { ffi_qstring_free(*text) },
            Self::MultilineText(text) => unsafe { ffi_textctrl_free(*text) },
            Self::Choice(list, _) => unsafe { ffi_qstrvec_free(*list) },
            Self::Checkboxes(_) | Self::Number(_) => {}
        }
    }
}

pub fn segments() -> Vec<Segment> {
    const SEGPERM_EXEC: u8 = 1;
    const SEG_CODE: u8 = 2;

    (0..unsafe { ffi_segment_count() })
        .filter_map(|index| {
            let (mut start, mut end, mut permissions, mut kind) = (0, 0, 0, 0);

            let found =
                unsafe { ffi_segment(index, &mut start, &mut end, &mut permissions, &mut kind) };

            found.then_some(Segment {
                range: start..end,
                executable: if permissions == 0 {
                    kind == SEG_CODE
                } else {
                    permissions & SEGPERM_EXEC != 0
                },
            })
        })
        .collect()
}

pub fn read(address: u64, buffer: &mut [u8]) -> usize {
    unsafe { ffi_read(address, buffer.as_mut_ptr(), buffer.len()) }
}

pub fn has_fixup(address: u64) -> bool {
    unsafe { ffi_has_fixup(address) }
}

pub fn refs_to(address: u64, from_code: bool) -> Vec<u64> {
    collect_addresses(|sink, context| unsafe { ffi_refs_to(address, from_code, sink, context) })
}

pub fn function_start(address: u64) -> Option<u64> {
    let start = unsafe { ffi_function_start(address) };
    (start != BAD_ADDRESS).then_some(start)
}

pub fn function_name(address: u64) -> String {
    collect_string(|sink, context| unsafe { ffi_function_name(address, sink, context) })
}

pub fn short_name(address: u64) -> String {
    collect_string(|sink, context| unsafe { ffi_short_name(address, sink, context) })
}

pub fn root_filename() -> String {
    collect_string(|sink, context| unsafe { ffi_root_filename(sink, context) })
}

pub fn address_size() -> usize {
    unsafe { ffi_address_size() }
}

pub fn functions() -> Vec<u64> {
    (0..unsafe { ffi_function_count() })
        .map(|index| unsafe { ffi_function_by_index(index) })
        .filter(|&address| address != BAD_ADDRESS)
        .collect()
}

pub fn is_function_start(address: u64) -> bool {
    unsafe { ffi_is_function_start(address) }
}

pub fn comment(address: u64, repeatable: bool) -> String {
    collect_string(|sink, context| unsafe { ffi_comment(address, repeatable, sink, context) })
}

pub fn set_comment(address: u64, comment: &str, repeatable: bool) -> bool {
    unsafe { ffi_set_comment(address, c_string(comment).as_ptr(), repeatable) }
}

pub fn function_comment(address: u64, repeatable: bool) -> String {
    collect_string(|sink, context| unsafe {
        ffi_function_comment(address, repeatable, sink, context)
    })
}

pub fn set_function_comment(address: u64, comment: &str, repeatable: bool) -> bool {
    unsafe { ffi_set_function_comment(address, c_string(comment).as_ptr(), repeatable) }
}

pub fn commented_addresses() -> Vec<u64> {
    collect_addresses(|sink, context| unsafe { ffi_commented_addresses(sink, context) })
}

pub fn strings() -> Vec<StringItem> {
    (0..unsafe { ffi_build_string_list() })
        .filter_map(|index| {
            let mut item = StringItem {
                address: BAD_ADDRESS,
                length: 0,
                kind: 0,
            };

            unsafe { ffi_string_item(index, &mut item) }.then_some(item)
        })
        .collect()
}

pub fn string_contents(item: &StringItem) -> String {
    collect_string(|sink, context| unsafe { ffi_string_contents(item, sink, context) })
}

pub fn user_directory() -> PathBuf {
    PathBuf::from(collect_string(|sink, context| unsafe {
        ffi_user_directory(sink, context)
    }))
}

pub fn message(text: &str) {
    unsafe { ffi_message(c_string(text).as_ptr()) };
}

pub fn info(text: &str) {
    unsafe { ffi_info(c_string(text).as_ptr()) };
}

pub fn warning(text: &str) {
    unsafe { ffi_warning(c_string(text).as_ptr()) };
}

pub fn refresh() {
    unsafe { ffi_request_refresh() };
}

pub fn ask_form(form: &str, fields: &mut [Field]) -> bool {
    let mut natives = fields.iter().map(NativeField::new).collect::<Vec<_>>();
    let mut args = Vec::new();

    for native in &mut natives {
        native.push_args(&mut args);
    }

    assert!(args.len() <= 16, "ask_form supports at most 16 arguments");

    let accepted = unsafe { ffi_ask_form(c_string(form).as_ptr(), args.as_ptr(), args.len()) } == 1;

    if accepted {
        for (native, field) in natives.iter().zip(fields.iter_mut()) {
            native.write_back(field);
        }
    }

    accepted
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn collect_string(fill: impl FnOnce(StringSink, *mut c_void)) -> String {
    unsafe extern "C" fn push(context: *mut c_void, data: *const c_char, length: usize) {
        if length == 0 {
            return;
        }

        let out = unsafe { &mut *context.cast::<String>() };
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) };
        out.push_str(&String::from_utf8_lossy(bytes));
    }

    let mut out = String::new();
    fill(push, ptr::from_mut(&mut out).cast());
    out
}

fn collect_addresses(fill: impl FnOnce(AddressSink, *mut c_void)) -> Vec<u64> {
    unsafe extern "C" fn push(context: *mut c_void, address: u64) {
        unsafe { &mut *context.cast::<Vec<u64>>() }.push(address);
    }

    let mut out = Vec::new();
    fill(push, ptr::from_mut(&mut out).cast());
    out
}
