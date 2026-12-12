use binaryninja::{
    binary_view::{BinaryView, BinaryViewBase},
    command::{Command, register_command},
    function::Function,
    interaction::{
        Form, FormInputField, MessageBoxButtonSet, MessageBoxIcon, run_progress_dialog,
        show_message_box,
    },
    rc::Ref,
};
use function_string_associate_core::{
    Backend, Cancelled, CodeRef, Options, StringRef, associate, strip_plugin_comment,
};
use parking_lot::Mutex;
use std::sync::Arc;
use tracing::{error, info};

struct BinjaBackend<'a> {
    view: &'a BinaryView,
}

impl Backend for BinjaBackend<'_> {
    type Function = Ref<Function>;

    fn strings(&self) -> Vec<StringRef> {
        self.view
            .strings()
            .iter()
            .filter_map(|s| {
                let mut buf = vec![0u8; s.length];

                (self.view.read(&mut buf, s.start) == s.length).then(|| StringRef {
                    address: s.start,
                    content: String::from_utf8_lossy(&buf).into_owned(),
                })
            })
            .collect()
    }

    fn is_code(&self, address: u64) -> bool {
        self.view
            .segment_at(address)
            .is_some_and(|segment| segment.executable() && self.view.view_type() != "Raw")
    }

    fn is_function_start(&self, address: u64) -> bool {
        !self.view.functions_at(address).is_empty()
    }

    fn code_refs_to(&self, address: u64) -> Vec<CodeRef<Self::Function>> {
        self.view
            .code_refs_to_addr(address)
            .iter()
            .map(|code_ref| CodeRef {
                address: code_ref.address,
                function: code_ref.func.clone(),
            })
            .collect()
    }

    fn data_refs_to(&self, address: u64) -> Vec<u64> {
        self.view
            .data_refs_to_addr(address)
            .iter()
            .map(|data_ref| data_ref.address)
            .collect()
    }

    fn function_start(&self, function: &Self::Function) -> u64 {
        function.start()
    }

    fn instruction_comment(&self, function: &Self::Function, address: u64) -> String {
        function.comment_at(address)
    }

    fn set_instruction_comment(&self, function: &Self::Function, address: u64, comment: &str) {
        function.set_comment_at(address, comment);
    }

    fn set_function_comment(&self, function: &Self::Function, comment: &str) {
        function.set_comment(comment);
    }

    fn data_comment(&self, address: u64) -> String {
        self.view.comment_at(address).unwrap_or_default()
    }

    fn set_data_comment(&self, address: u64, comment: &str) {
        self.view.set_comment_at(address, comment);
    }
}

struct FunctionStringAssociateCommand;

impl Command for FunctionStringAssociateCommand {
    fn action(&self, view: &BinaryView) {
        let mut form = Form::new_with_fields(
            "Function String Associate Settings",
            vec![
                FormInputField::Checkbox {
                    prompt: "Comment on function calls/references?".into(),
                    default: Some(false),
                    value: false,
                },
                FormInputField::Checkbox {
                    prompt: "Track indirect references (vtables)?".into(),
                    default: Some(true),
                    value: true,
                },
                FormInputField::Checkbox {
                    prompt: "Add summary comments to function starts?".into(),
                    default: Some(true),
                    value: true,
                },
            ],
        );

        if !form.prompt() {
            return;
        }

        let comment_on_refs = match &form.fields[0] {
            FormInputField::Checkbox { value, .. } => *value,
            _ => false,
        };

        let track_indirect = match &form.fields[1] {
            FormInputField::Checkbox { value, .. } => *value,
            _ => false,
        };

        let add_summary = match &form.fields[2] {
            FormInputField::Checkbox { value, .. } => *value,
            _ => false,
        };

        info!("Starting Function String Associate...");

        let options = Options {
            comment_on_refs,
            track_indirect,
            add_summary,
        };
        let view = view.to_owned();
        let summary = Arc::new(Mutex::new(Err(Cancelled)));
        let summary_out = summary.clone();

        let _ = run_progress_dialog("Associating strings...", true, move |progress| {
            *summary_out.lock() = associate(&BinjaBackend { view: &view }, options, &|i, n| {
                progress(i, n).map_err(|()| Cancelled)
            });
        });

        let summary = match *summary.lock() {
            Ok(summary) => summary,
            Err(Cancelled) => {
                info!("Cancelled by user.");
                return;
            }
        };

        if summary.functions == 0 {
            info!("No associations found.");

            show_message_box(
                "Function String Associate",
                "No associations found.",
                MessageBoxButtonSet::OKButtonSet,
                MessageBoxIcon::InformationIcon,
            );
            return;
        }

        let message = summary.message();

        show_message_box(
            "Function String Associate",
            &message,
            MessageBoxButtonSet::OKButtonSet,
            MessageBoxIcon::InformationIcon,
        );

        info!("{message}");
        info!("Function String Associate complete.");
    }

    fn valid(&self, _view: &BinaryView) -> bool {
        true
    }
}

struct ClearFunctionStringAssociateCommand;

impl Command for ClearFunctionStringAssociateCommand {
    fn action(&self, view: &BinaryView) {
        info!("Clearing Function String Associate comments...");

        for func in &view.functions() {
            // function summary comment
            if let Some(stripped) = strip_plugin_comment(&func.comment()) {
                func.set_comment(&stripped);
            }

            // function code comments
            for c in func.comments().iter() {
                if let Some(stripped) = strip_plugin_comment(&c.comment) {
                    func.set_comment_at(c.addr, &stripped);
                }
            }
        }

        // data comments
        for (addr, comment) in view.comments() {
            if let Some(stripped) = strip_plugin_comment(&comment) {
                view.set_comment_at(addr, &stripped);
            }
        }

        info!("Clearing complete.");
    }

    fn valid(&self, _view: &BinaryView) -> bool {
        true
    }
}

#[must_use]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "C" fn CorePluginInit() -> bool {
    binaryninja::tracing_init!("Function String Associate");

    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();

        let message = if let Some(s) = payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic".to_string()
        };

        let location = info
            .location()
            .map(|l| format!(" at {}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();

        let full_message = format!("Plugin panicked: {message}{location}");
        error!("{full_message}");

        show_message_box(
            "Function String Associate Panic",
            &full_message,
            MessageBoxButtonSet::OKButtonSet,
            MessageBoxIcon::ErrorIcon,
        );
    }));

    register_command(
        "Function String Associate\\Apply",
        "Associate strings with the functions that reference them",
        FunctionStringAssociateCommand,
    );

    register_command(
        "Function String Associate\\Clear",
        "Remove comments added by Function String Associate",
        ClearFunctionStringAssociateCommand,
    );
    true
}
