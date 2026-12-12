use std::{ffi::c_void, ptr};

use function_string_associate_core::{
    Backend, Cancelled, CodeRef, Options, StringRef, associate, strip_plugin_comment,
};
use tracing::info;

use crate::{
    ffi::{Field, Segment, WaitBox},
    plugin::{Action, IDP_INTERFACE_VERSION, PLUGIN_HIDE, PLUGIN_MULTI, Plugin, PluginInfo},
};

pub mod ffi;
mod plugin;

const NAME: &str = "Function String Associate";

static ACTIONS: [Action; 2] = [
    Action {
        name: c"function_string_associate:apply".as_ptr(),
        label: c"Apply".as_ptr(),
        shortcut: ptr::null(),
        tooltip: c"Associate strings with the functions that reference them".as_ptr(),
        replaces: ptr::null(),
        activate: apply_action,
        in_popup: false,
    },
    Action {
        name: c"function_string_associate:clear".as_ptr(),
        label: c"Clear".as_ptr(),
        shortcut: ptr::null(),
        tooltip: c"Remove comments added by Function String Associate".as_ptr(),
        replaces: ptr::null(),
        activate: clear_action,
        in_popup: false,
    },
];

static INFO: PluginInfo = PluginInfo {
    menu_name: c"function_string_associate:menu".as_ptr(),
    menu_label: c"Function String Associate".as_ptr(),
    menu_parent: c"Edit/Plugins/".as_ptr(),
    menu_path: c"Edit/Plugins/Function String Associate/".as_ptr(),
    popup_path: c"Function String Associate/".as_ptr(),
    actions: ACTIONS.as_ptr(),
    action_count: ACTIONS.len(),
};

#[unsafe(no_mangle)]
pub static PLUGIN: Plugin = Plugin {
    version: IDP_INTERFACE_VERSION,
    flags: PLUGIN_MULTI | PLUGIN_HIDE,
    init,
    term: None,
    run: None,
    comment: c"Associate strings with the functions that reference them".as_ptr(),
    help: ptr::null(),
    wanted_name: c"Function String Associate".as_ptr(),
    wanted_hotkey: ptr::null(),
};

pub struct IdaBackend {
    segments: Vec<Segment>,
}

impl IdaBackend {
    pub fn new() -> Self {
        Self {
            segments: ffi::segments(),
        }
    }
}

impl Default for IdaBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for IdaBackend {
    type Function = u64;

    fn strings(&self) -> Vec<StringRef> {
        ffi::strings()
            .iter()
            .map(|item| StringRef {
                address: item.address,
                content: ffi::string_contents(item),
            })
            .collect()
    }

    fn is_code(&self, address: u64) -> bool {
        self.segments
            .iter()
            .any(|segment| segment.executable && segment.range.contains(&address))
    }

    fn is_function_start(&self, address: u64) -> bool {
        ffi::is_function_start(address)
    }

    fn code_refs_to(&self, address: u64) -> Vec<CodeRef<Self::Function>> {
        ffi::refs_to(address, true)
            .into_iter()
            .map(|from| CodeRef {
                address: from,
                function: ffi::function_start(from),
            })
            .collect()
    }

    fn data_refs_to(&self, address: u64) -> Vec<u64> {
        ffi::refs_to(address, false)
    }

    fn function_start(&self, function: &Self::Function) -> u64 {
        *function
    }

    fn instruction_comment(&self, _function: &Self::Function, address: u64) -> String {
        ffi::comment(address, false)
    }

    fn set_instruction_comment(&self, _function: &Self::Function, address: u64, comment: &str) {
        ffi::set_comment(address, comment, false);
    }

    fn set_function_comment(&self, function: &Self::Function, comment: &str) {
        ffi::set_function_comment(*function, comment, true);
    }

    fn data_comment(&self, address: u64) -> String {
        ffi::comment(address, false)
    }

    fn set_data_comment(&self, address: u64, comment: &str) {
        ffi::set_comment(address, comment, false);
    }
}

unsafe extern "C" fn init() -> *mut c_void {
    plugin::create(NAME, &INFO)
}

extern "C" fn apply_action(_address: u64) {
    plugin::guard(apply_command);
}

extern "C" fn clear_action(_address: u64) {
    plugin::guard(clear_command);
}

fn apply_command() {
    const COMMENT_ON_REFS: u16 = 1 << 0;
    const TRACK_INDIRECT: u16 = 1 << 1;
    const ADD_SUMMARY: u16 = 1 << 2;

    let mut checkboxes = TRACK_INDIRECT | ADD_SUMMARY;

    let accepted = ffi::ask_form(
        concat!(
            "Function String Associate Settings\n\n",
            "<~C~omment on function calls and references:C>\n",
            "<~T~rack indirect references (vtables):C>\n",
            "<~A~dd summary comments to function starts:C>>\n",
        ),
        &mut [Field::Checkboxes(&mut checkboxes)],
    );

    if !accepted {
        return;
    }

    info!("Starting Function String Associate...");

    let options = Options {
        comment_on_refs: checkboxes & COMMENT_ON_REFS != 0,
        track_indirect: checkboxes & TRACK_INDIRECT != 0,
        add_summary: checkboxes & ADD_SUMMARY != 0,
    };

    let result = {
        let wait = WaitBox::show("Associating strings...");
        associate(&IdaBackend::new(), options, &|i, n| {
            if i % 256 == 0 {
                wait.replace(&format!("Associating strings... ({i}/{n})"));
            }

            if wait.cancelled() {
                Err(Cancelled)
            } else {
                Ok(())
            }
        })
    };

    ffi::refresh();

    let summary = match result {
        Ok(summary) => summary,
        Err(Cancelled) => {
            info!("Cancelled by user.");
            return;
        }
    };

    if summary.functions == 0 {
        info!("No associations found.");
        ffi::info("No associations found.");
        return;
    }

    let message = summary.message();
    info!("{message}");
    ffi::info(&message);
    info!("Function String Associate complete.");
}

fn clear_command() {
    info!("Clearing Function String Associate comments...");

    for function in ffi::functions() {
        for repeatable in [false, true] {
            if let Some(stripped) =
                strip_plugin_comment(&ffi::function_comment(function, repeatable))
            {
                ffi::set_function_comment(function, &stripped, repeatable);
            }
        }
    }

    for address in ffi::commented_addresses() {
        for repeatable in [false, true] {
            if let Some(stripped) = strip_plugin_comment(&ffi::comment(address, repeatable)) {
                ffi::set_comment(address, &stripped, repeatable);
            }
        }
    }

    ffi::refresh();
    info!("Clearing complete.");
}
