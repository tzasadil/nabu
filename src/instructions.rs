//! `nabu instructions`: the prompt text skills feed to the model.
//! Only layout lives here. Templates, instructions, context, and rules come from the layers,
//! and states come from `report`, so no skill keeps its own copy.

use crate::config::Config;
use crate::error::{Error, Result};
use crate::layers::Layers;
use crate::prompt::{block, bullets, join_context, render};
use crate::report::{self, FileReport, Layout, LoadedTablet, TabletReport};
use crate::tablets::{
    TabletKind, find_slice, list_slices, listing, require_stack_template, split_target,
};
use std::path::Path;

/// `what` is `build`, `stack`, or the artifact id. These two words shadow an artifact of that name.
pub fn run(
    root: &Path,
    layers: &Layers,
    config: &Config,
    what: &str,
    target: &str,
) -> Result<String> {
    match what {
        "build" => build(root, layers, config, target),
        "stack" => stack(root, layers, config, target),
        id => artifact(root, layers, config, id, target),
    }
}

/// The artifact file a prompt is about: a plain tablet or one slice.
struct ArtifactFile {
    /// Root-relative path.
    shown: String,
    /// `<tablet>` or `<tablet>/<N>-<slice>`.
    label: String,
    /// `<N>-<slice>` for a slice.
    slice_stem: Option<String>,
    /// Root-relative path of the stack file, for slices.
    stack_path: Option<String>,
}

/// `invocation` is what follows `nabu instructions` in the fix of a stacked-root refusal.
fn locate(
    loaded: &LoadedTablet,
    slice_key: Option<&str>,
    invocation: &str,
) -> Result<ArtifactFile> {
    let LoadedTablet {
        tablet, resolved, ..
    } = loaded;
    let shown = tablet.shown();
    let Some(key) = slice_key else {
        if let TabletKind::Stacked { .. } = tablet.kind {
            let slices = list_slices(tablet)?;
            let fix = match slices.first() {
                Some(first) => format!(
                    "nabu instructions {invocation} {}/{}",
                    tablet.name, first.number
                ),
                None => format!("nabu new {}/<slice>", tablet.name),
            };
            return Err(Error::new(
                format!(
                    "tablet \"{}\" is stacked: its artifacts live in slices; slices: {}",
                    tablet.name,
                    listing(slices.iter().map(|s| s.stem.as_str()))
                ),
                fix,
            ));
        }
        return Ok(ArtifactFile {
            shown,
            label: tablet.name.clone(),
            slice_stem: None,
            stack_path: None,
        });
    };
    let stack = require_stack_template(tablet, resolved)?;
    let slices = list_slices(tablet)?;
    let slice = find_slice(tablet, &slices, key)?;
    Ok(ArtifactFile {
        label: format!("{}/{}", tablet.name, slice.stem),
        slice_stem: Some(slice.stem.clone()),
        stack_path: Some(format!("{shown}/{}", stack.file)),
        shown: format!("{shown}/{}", slice.file_name()),
    })
}

/// The report of the file `locate` chose, plus whether the stack file is written.
fn file_report(report: TabletReport, file: &ArtifactFile) -> (FileReport, bool) {
    match report.layout {
        Layout::Plain(plain) => (plain, false),
        Layout::Stacked {
            slices, stack_done, ..
        } => {
            let slice = slices
                .into_iter()
                .find(|slice| Some(&slice.stem) == file.slice_stem.as_ref())
                .map(|slice| slice.report)
                .expect("`locate` found the slice in the same listing");
            (slice, stack_done)
        }
    }
}

/// Files the agent reads first: the artifact file when `include_file` and done, then the stack
/// file of a slice when written. An unwritten file stays out => every listed path exists.
fn read_paths(
    file: &ArtifactFile,
    report: &FileReport,
    stack_done: bool,
    include_file: bool,
) -> String {
    let mut paths = Vec::new();
    if include_file && report.done {
        paths.push(file.shown.clone());
    }
    if stack_done {
        paths.extend(file.stack_path.clone());
    }
    listing(paths.iter().map(String::as_str))
}

fn artifact(
    root: &Path,
    layers: &Layers,
    config: &Config,
    id: &str,
    target: &str,
) -> Result<String> {
    let (tablet_name, slice_key) = split_target(target, &format!("instructions {id}"))?;
    let loaded = report::load(root, layers, config, tablet_name)?;
    config.check_rules_keys(&loaded.schema_name, &loaded.resolved)?;
    let artifact = &loaded.resolved.schema.artifact;
    if artifact.id != id {
        return Err(Error::new(
            format!(
                "unknown artifact \"{id}\"; the artifact is {}, or use the words build, stack",
                artifact.id
            ),
            format!("nabu instructions {} {target}", artifact.id),
        ));
    }
    let file = locate(&loaded, slice_key, id)?;
    let (report, stack_done) = file_report(report::read(&loaded)?, &file);
    let state = if report.done { "done" } else { "ready" };
    let header = [
        ("artifact", id.to_string()),
        ("target", file.label.clone()),
        ("write", file.shown.clone()),
        ("state", state.to_string()),
        ("read", read_paths(&file, &report, stack_done, false)),
    ];
    let rules = config.rules.get(id).map(|rules| bullets(rules));
    Ok(render(
        &header,
        &[
            block(
                "description",
                artifact.description.as_deref().unwrap_or_default(),
            ),
            block(
                "instruction",
                artifact.instruction.as_deref().unwrap_or_default(),
            ),
            block("context", &join_context(&config.context)),
            block("rules", &rules.unwrap_or_default()),
            block("template", &loaded.resolved.template),
        ],
    ))
}

fn build(root: &Path, layers: &Layers, config: &Config, target: &str) -> Result<String> {
    let (tablet_name, slice_key) = split_target(target, "instructions build")?;
    let loaded = report::load(root, layers, config, tablet_name)?;
    config.check_rules_keys(&loaded.schema_name, &loaded.resolved)?;
    let schema = &loaded.resolved.schema;
    let file = locate(&loaded, slice_key, "build")?;
    let (report, stack_done) = file_report(report::read(&loaded)?, &file);
    let progress = report.progress;
    let state = if !report.done {
        "blocked"
    } else if progress.is_complete() {
        "all done"
    } else {
        "ready"
    };
    let header = [
        ("build", file.label.clone()),
        ("state", state.to_string()),
        (
            "progress",
            format!("{}/{} tasks", progress.checked, progress.total),
        ),
        ("tracks", file.shown.clone()),
        ("read", read_paths(&file, &report, stack_done, true)),
    ];
    Ok(render(
        &header,
        &[
            block(
                "instruction",
                schema.build.instruction.as_deref().unwrap_or_default(),
            ),
            block("context", &join_context(&config.context)),
            block("pending", &report.pending.join("\n")),
        ],
    ))
}

fn stack(root: &Path, layers: &Layers, config: &Config, target: &str) -> Result<String> {
    let (tablet_name, slice_key) = split_target(target, "instructions stack")?;
    if slice_key.is_some() {
        return Err(Error::new(
            format!("\"{target}\" is a slice: the stack file belongs to the tablet"),
            format!("nabu instructions stack {tablet_name}"),
        ));
    }
    let loaded = report::load(root, layers, config, tablet_name)?;
    config.check_rules_keys(&loaded.schema_name, &loaded.resolved)?;
    let LoadedTablet {
        tablet, resolved, ..
    } = &loaded;
    let template = require_stack_template(tablet, resolved)?;
    let shown = format!("{}/{}", tablet.shown(), template.file);
    let done = report::stack_done(tablet, resolved)?;
    let header = [
        ("stack", tablet.name.clone()),
        ("write", shown),
        ("state", if done { "done" } else { "ready" }.to_string()),
    ];
    Ok(render(
        &header,
        &[
            block("context", &join_context(&config.context)),
            block("template", &template.text),
        ],
    ))
}
