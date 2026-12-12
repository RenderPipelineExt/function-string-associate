use std::collections::{HashMap, HashSet};

use tracing::info;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

pub struct StringRef {
    pub address: u64,
    pub content: String,
}

pub struct CodeRef<F> {
    pub address: u64,
    pub function: Option<F>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub comment_on_refs: bool,
    pub track_indirect: bool,
    pub add_summary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub functions: usize,
    pub strings: usize,
}

pub trait Backend {
    type Function: Clone;

    fn strings(&self) -> Vec<StringRef>;

    fn is_code(&self, address: u64) -> bool;

    fn is_function_start(&self, address: u64) -> bool;

    fn code_refs_to(&self, address: u64) -> Vec<CodeRef<Self::Function>>;

    fn data_refs_to(&self, address: u64) -> Vec<u64>;

    fn function_start(&self, function: &Self::Function) -> u64;

    fn instruction_comment(&self, function: &Self::Function, address: u64) -> String;

    fn set_instruction_comment(&self, function: &Self::Function, address: u64, comment: &str);

    fn set_function_comment(&self, function: &Self::Function, comment: &str);

    fn data_comment(&self, address: u64) -> String;

    fn set_data_comment(&self, address: u64, comment: &str);
}

impl Summary {
    pub fn message(&self) -> String {
        format!(
            "Found {} string associations for {} functions.",
            self.strings, self.functions
        )
    }
}

pub fn associate<B: Backend>(
    backend: &B,
    options: Options,
    progress: &dyn Fn(usize, usize) -> Result<(), Cancelled>,
) -> Result<Summary, Cancelled> {
    let strings = backend.strings();
    let mut functions = HashMap::<u64, (B::Function, HashSet<String>)>::new();

    for (i, s) in strings.iter().enumerate() {
        progress(i, strings.len())?;

        if backend.is_code(s.address) || backend.is_function_start(s.address) {
            continue;
        }

        let content = s.content.trim_matches('\0');

        if content.is_empty() {
            continue;
        }

        // direct code references
        for code_ref in backend.code_refs_to(s.address) {
            if let Some(func) = &code_ref.function {
                functions
                    .entry(backend.function_start(func))
                    .or_insert_with(|| (func.clone(), HashSet::new()))
                    .1
                    .insert(content.to_owned());

                if options.comment_on_refs {
                    let comment = format!("string: {content:?}");

                    if let Some(c) = merge_comment(
                        &backend.instruction_comment(func, code_ref.address),
                        &comment,
                    ) {
                        backend.set_instruction_comment(func, code_ref.address, &c);
                    }
                }
            }
        }

        // indirect references
        if options.track_indirect {
            for data_ref in backend.data_refs_to(s.address) {
                for code_ref in backend.code_refs_to(data_ref) {
                    if let Some(func) = &code_ref.function {
                        functions
                            .entry(backend.function_start(func))
                            .or_insert_with(|| (func.clone(), HashSet::new()))
                            .1
                            .insert(content.to_owned());
                    }
                }
            }
        }
    }

    info!("Applying comments to {} functions...", functions.len());

    let mut total_string_count = 0;

    for (func_addr, (function, strings)) in &functions {
        let mut list = strings
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<String>>();

        list.sort();

        total_string_count += list.len();

        let comment = format!("strings: {}", list.join(", "));

        if options.add_summary {
            backend.set_function_comment(function, &comment);

            // vtable / data-reference
            for data_ref in backend.data_refs_to(*func_addr) {
                if let Some(c) = merge_comment(&backend.data_comment(data_ref), &comment) {
                    backend.set_data_comment(data_ref, &c);
                }
            }
        }
    }

    Ok(Summary {
        functions: functions.len(),
        strings: total_string_count,
    })
}

pub fn merge_comment(existing: &str, new: &str) -> Option<String> {
    if existing.is_empty() {
        Some(new.to_owned())
    } else if existing.contains(new) {
        None
    } else {
        Some(format!("{existing}; {new}"))
    }
}

pub fn strip_plugin_comment(existing: &str) -> Option<String> {
    if existing.is_empty() {
        return None;
    }

    let mut parts: Vec<&str> = existing.split("; ").collect();
    let original_len = parts.len();

    parts.retain(|&p| !p.starts_with("string: ") && !p.starts_with("strings: "));

    if parts.len() == original_len {
        None
    } else {
        Some(parts.join("; "))
    }
}
