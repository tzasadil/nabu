//! Done state and task progress of a tablet. `status` and `list` only render these values.

use crate::config::Config;
use crate::error::Result;
use crate::layers::Layers;
use crate::layers::read_file;
use crate::schema::{self, ResolvedSchema};
use crate::tablets::{Slice, Tablet, TabletKind, find_tablet, list_slices, require_stack_template};
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Progress {
    pub checked: usize,
    pub total: usize,
}

impl Progress {
    /// Zero tasks is never complete => an unwritten plan is not ready to archive.
    pub fn is_complete(self) -> bool {
        self.total > 0 && self.checked == self.total
    }

    fn add(self, other: Progress) -> Progress {
        Progress {
            checked: self.checked + other.checked,
            total: self.total + other.total,
        }
    }
}

/// One file that holds the artifact: a plain tablet or one slice.
#[derive(Debug)]
pub struct FileReport {
    pub done: bool,
    pub progress: Progress,
    /// Unchecked task lines, verbatim. Empty unless the file is done, matching progress `0/0`.
    pub pending: Vec<String>,
}

#[derive(Debug)]
pub struct SliceReport {
    /// `<N>-<slice>`.
    pub stem: String,
    pub report: FileReport,
}

#[derive(Debug)]
pub enum Layout {
    Plain(FileReport),
    Stacked {
        stack_file: String,
        stack_done: bool,
        slices: Vec<SliceReport>,
    },
}

#[derive(Debug)]
pub struct TabletReport {
    pub name: String,
    pub schema: String,
    /// Artifact id, as `status` labels each file.
    pub artifact: String,
    pub layout: Layout,
}

impl TabletReport {
    pub fn progress(&self) -> Progress {
        match &self.layout {
            Layout::Plain(file) => file.progress,
            Layout::Stacked { slices, .. } => {
                slices.iter().fold(Progress::default(), |sum, slice| {
                    sum.add(slice.report.progress)
                })
            }
        }
    }

    pub fn ready_to_archive(&self) -> bool {
        match &self.layout {
            Layout::Plain(file) => file.progress.is_complete(),
            Layout::Stacked { slices, .. } => {
                !slices.is_empty() && slices.iter().all(|s| s.report.progress.is_complete())
            }
        }
    }
}

/// A tablet with its schema resolved, before any artifact is read.
/// `status` looks up the requested slice between this step and `read`, so a typo fails fast.
pub struct LoadedTablet {
    pub tablet: Tablet,
    pub schema_name: String,
    pub resolved: ResolvedSchema,
}

/// Every tablet uses the config `schema`: tablets carry no schema of their own.
/// Fails on a bad schema. Reads no artifact file.
pub fn load(root: &Path, layers: &Layers, config: &Config, name: &str) -> Result<LoadedTablet> {
    let tablet = find_tablet(root, name)?;
    let resolved = schema::resolve(layers, &config.schema, "nabu/config.toml")?;
    Ok(LoadedTablet {
        tablet,
        schema_name: config.schema.clone(),
        resolved,
    })
}

/// Reads every artifact file and the stack file. Any read failure other than "not found" is an error.
pub fn read(loaded: &LoadedTablet) -> Result<TabletReport> {
    let LoadedTablet {
        tablet,
        schema_name,
        resolved,
    } = loaded;
    let layout = match &tablet.kind {
        TabletKind::Plain { file } => {
            Layout::Plain(read_artifact(file, &tablet.shown(), resolved)?)
        }
        TabletKind::Stacked { dir } => {
            let stack = require_stack_template(tablet, resolved)?;
            let slices = list_slices(tablet)?
                .into_iter()
                .map(|slice| {
                    let file = slice.file_name();
                    let report = read_artifact(
                        &dir.join(&file),
                        &format!("{}/{file}", tablet.shown()),
                        resolved,
                    )?;
                    let Slice { stem, .. } = slice;
                    Ok(SliceReport { stem, report })
                })
                .collect::<Result<_>>()?;
            Layout::Stacked {
                stack_file: stack.file.clone(),
                stack_done: stack_done(tablet, resolved)?,
                slices,
            }
        }
    };
    Ok(TabletReport {
        name: tablet.name.clone(),
        schema: schema_name.clone(),
        artifact: resolved.schema.artifact.id.clone(),
        layout,
    })
}

/// The stack file is done by the same rule as an artifact. A missing stack file is not done.
/// One owner for `status` and `instructions stack`, so they never disagree.
pub fn stack_done(tablet: &Tablet, resolved: &ResolvedSchema) -> Result<bool> {
    let stack = require_stack_template(tablet, resolved)?;
    let text = read_file(
        &tablet.path().join(&stack.file),
        &format!("{}/{}", tablet.shown(), stack.file),
    )?;
    Ok(is_done(text.as_deref(), &stack.text))
}

/// `shown` is the file as messages print it. Template placeholder tasks never count =>
/// only a done file contributes progress.
fn read_artifact(path: &Path, shown: &str, resolved: &ResolvedSchema) -> Result<FileReport> {
    let text = read_file(path, shown)?;
    let done = is_done(text.as_deref(), &resolved.template);
    let (progress, pending) = text
        .as_deref()
        .filter(|_| done)
        .map_or((Progress::default(), Vec::new()), scan_tasks);
    Ok(FileReport {
        done,
        progress,
        pending,
    })
}

/// An agent that only touches whitespace has not done the artifact.
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string()
}

fn is_done(text: Option<&str>, template: &str) -> bool {
    text.map(normalize)
        .is_some_and(|text| !text.is_empty() && text != normalize(template))
}

/// A task is a list item (`-`, `*`, `+`) with a `[ ]`, `[x]` or `[X]` box, at any indent.
/// One pass yields the counts and the unchecked lines, so `build` cannot disagree with `status`.
pub(crate) fn scan_tasks(text: &str) -> (Progress, Vec<String>) {
    let mut progress = Progress::default();
    let mut pending = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix(['-', '*', '+']) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix(' ') else {
            continue;
        };
        match rest.get(..3) {
            Some("[ ]") => {
                progress.total += 1;
                pending.push(line.to_string());
            }
            Some("[x]" | "[X]") => {
                progress.total += 1;
                progress.checked += 1;
            }
            _ => {}
        }
    }
    (progress, pending)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const SCHEMA: &str = r#"name = "s"
[artifact]
id = "one"
template = "one.md"
[build]
"#;

    /// One artifact file over schema `s`, whose template holds one placeholder task.
    fn file(bytes: Option<&[u8]>) -> Result<FileReport> {
        let layers = Layers::from_layers(vec![crate::layers::Layer::new(
            "nabu/",
            [
                ("schemas/s/schema.toml", SCHEMA),
                ("schemas/s/templates/one.md", "# Tasks\n- [ ] placeholder\n"),
            ],
        )]);
        let resolved = schema::resolve(&layers, "s", "nabu/config.toml").unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("t.md");
        if let Some(bytes) = bytes {
            fs::write(&path, bytes).unwrap();
        }
        read_artifact(&path, "nabu/tablets/t.md", &resolved)
    }

    fn done(bytes: &[u8]) -> bool {
        file(Some(bytes)).unwrap().done
    }

    fn progress(tasks: &[u8]) -> (usize, usize) {
        let report = file(Some(tasks)).unwrap();
        (report.progress.checked, report.progress.total)
    }

    #[test]
    fn done_needs_content_that_differs_from_the_template() {
        assert!(done(b"edited"));
        assert!(!done(b""));
        assert!(!done(b" \n\t\n"));
        assert!(!done(b"# Tasks\n- [ ] placeholder"));
        assert!(!done(b"\n  # Tasks\r\n- [ ] placeholder\r\n\r\n  "));
        // Only the surrounding whitespace is ignored.
        assert!(done(b"# Tasks\n- [ ]  placeholder"));
    }

    #[test]
    fn missing_file_is_not_done() {
        assert!(!file(None).unwrap().done);
    }

    #[test]
    fn checkbox_forms_all_count() {
        let text = "- [ ] a\n* [x] b\n+ [X] c\n  - [ ] nested\n\t- [x] tabbed\n";
        assert_eq!(progress(text.as_bytes()), (3, 5));
    }

    #[test]
    fn lines_that_are_not_tasks_do_not_count() {
        let text =
            "[x] bare\n-[x] glued\n- [] empty\n- [y] other\n1. [x] numbered\n- [x]\n- text [x]\n";
        // Only the bare `- [x]` line without text is a task.
        assert_eq!(progress(text.as_bytes()), (1, 1));
    }

    #[test]
    fn pending_lines_are_the_unchecked_tasks_verbatim_in_file_order() {
        let text = "# T\n- [ ] a\n- [x] b\n  * [ ] nested\r\n- not a task\n";
        let report = file(Some(text.as_bytes())).unwrap();
        assert_eq!(report.pending, ["- [ ] a", "  * [ ] nested"]);
    }

    #[test]
    fn template_equal_file_is_zero_of_zero_with_no_pending_lines() {
        let report = file(Some(b"# Tasks\r\n- [ ] placeholder\r\n\r\n")).unwrap();
        assert_eq!(report.progress, Progress::default());
        assert!(report.pending.is_empty());
        let missing = file(None).unwrap();
        assert_eq!(missing.progress, Progress::default());
        assert!(missing.pending.is_empty());
    }

    #[test]
    fn crlf_tasks_count() {
        assert_eq!(progress(b"- [x] a\r\n- [ ] b\r\n"), (1, 2));
    }

    #[test]
    fn non_utf8_file_is_an_error_naming_it() {
        let err = file(Some(&[0xff, 0xfe, 0x00])).unwrap_err().to_string();
        assert!(err.contains("nabu/tablets/t.md"), "{err}");
    }

    fn slice_with(checked: usize, total: usize) -> SliceReport {
        SliceReport {
            stem: "1-a".into(),
            report: FileReport {
                done: true,
                progress: Progress { checked, total },
                pending: Vec::new(),
            },
        }
    }

    fn stacked(slices: Vec<SliceReport>) -> TabletReport {
        TabletReport {
            name: "t".into(),
            schema: "s".into(),
            artifact: "one".into(),
            layout: Layout::Stacked {
                stack_file: "stack.md".into(),
                stack_done: true,
                slices,
            },
        }
    }

    #[test]
    fn zero_tasks_is_never_ready_to_archive() {
        assert!(!Progress::default().is_complete());
        assert!(
            !Progress {
                checked: 0,
                total: 2
            }
            .is_complete()
        );
        assert!(
            Progress {
                checked: 2,
                total: 2
            }
            .is_complete()
        );
    }

    #[test]
    fn stacked_tablet_is_ready_only_when_every_slice_is_complete() {
        assert!(!stacked(vec![]).ready_to_archive());
        assert!(stacked(vec![slice_with(2, 2), slice_with(1, 1)]).ready_to_archive());
        assert!(!stacked(vec![slice_with(2, 2), slice_with(1, 2)]).ready_to_archive());
        assert!(!stacked(vec![slice_with(2, 2), slice_with(0, 0)]).ready_to_archive());
        let sum = stacked(vec![slice_with(2, 2), slice_with(1, 3)]).progress();
        assert_eq!((sum.checked, sum.total), (3, 5));
    }
}
