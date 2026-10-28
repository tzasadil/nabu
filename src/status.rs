use crate::config::Config;
use crate::error::Result;
use crate::layers::Layers;
use crate::report::{self, FileReport, Layout, Progress, TabletReport};
use crate::table::{self, Row};
use crate::tablets::{find_slice, list_slices, split_target};
use std::path::Path;

/// `target` is `<tablet>` or `<tablet>/<slice>`. A slice target prints only that slice's block.
/// The lookup errors list what exists, so a typo shows the right name at once.
pub fn run(root: &Path, layers: &Layers, config: &Config, target: &str) -> Result<String> {
    let (tablet_name, slice_key) = split_target(target, "status")?;
    let loaded = report::load(root, layers, config, tablet_name)?;
    let only_slice = match slice_key {
        None => None,
        Some(key) => {
            let slices = list_slices(&loaded.tablet)?;
            Some(find_slice(&loaded.tablet, &slices, key)?.stem.clone())
        }
    };
    Ok(render(&report::read(&loaded)?, only_slice.as_deref()))
}

fn progress_label(progress: Progress, ready_to_archive: bool) -> String {
    let mut label = format!("{}/{} tasks", progress.checked, progress.total);
    if ready_to_archive {
        label += "  ready to archive";
    }
    label
}

fn render(tablet: &TabletReport, only_slice: Option<&str>) -> String {
    let label = progress_label(tablet.progress(), tablet.ready_to_archive());
    match &tablet.layout {
        Layout::Plain(file) => format!(
            "{}  {}  {label}\n{}",
            tablet.name,
            tablet.schema,
            artifact_row(&tablet.artifact, file, "")
        ),
        Layout::Stacked {
            stack_file,
            stack_done,
            slices,
        } => {
            let stack_state = if *stack_done { "done" } else { TO_WRITE };
            let mut blocks = vec![format!(
                "{}  stacked  {}  {label}\n{stack_file}  {stack_state}",
                tablet.name, tablet.schema
            )];
            for slice in slices
                .iter()
                .filter(|slice| only_slice.is_none_or(|stem| stem == slice.stem))
            {
                let report = &slice.report;
                blocks.push(format!(
                    "{}  {}\n{}",
                    slice.stem,
                    progress_label(report.progress, report.progress.is_complete()),
                    artifact_row(&tablet.artifact, report, "  ")
                ));
            }
            blocks.join("\n\n")
        }
    }
}

/// A file that is not written yet. "ready" read as "written" and sent agents to build a slice
/// that had no blueprint.
const TO_WRITE: &str = "to write";

fn artifact_row(id: &str, file: &FileReport, indent: &str) -> String {
    let state = if file.done { "done" } else { TO_WRITE };
    table::render(&[Row::Cells(vec![id.to_string(), state.into()])], indent)
}
