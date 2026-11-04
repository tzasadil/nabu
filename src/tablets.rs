use crate::error::{Error, Result};
use crate::schema::{ResolvedSchema, StackTemplate};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy)]
pub enum NameKind {
    Tablet,
    Slice,
}

/// Kebab-case. A slice starts with a letter => a slice name never looks like
/// `<N>` or `<N>-<name>`, so slice lookup is never ambiguous. Tablets may start
/// with a digit because existing change names do (`42-empty-list-notice`).
pub fn validate_name(kind: NameKind, name: &str) -> Result<()> {
    if is_valid_name(kind, name) {
        return Ok(());
    }
    let (label, rule) = match kind {
        NameKind::Tablet => ("tablet", "start with a letter or digit"),
        NameKind::Slice => ("slice", "start with a letter"),
    };
    let suggestion = suggest_name(kind, name);
    Err(Error::new(
        format!(
            "invalid {label} name \"{name}\": use lowercase letters, digits and hyphens, and {rule}"
        ),
        format!("use a name like \"{suggestion}\""),
    ))
}

fn is_valid_name(kind: NameKind, name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = match (kind, chars.next()) {
        (NameKind::Tablet, Some(c)) => c.is_ascii_lowercase() || c.is_ascii_digit(),
        (NameKind::Slice, Some(c)) => c.is_ascii_lowercase(),
        (_, None) => false,
    };
    first_ok && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn suggest_name(kind: NameKind, name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let slug = words.join("-");
    if is_valid_name(kind, &slug) {
        slug
    } else {
        "my-name".to_string()
    }
}

/// Splits `<tablet>` or `<tablet>/<slice>`. Callers validate the names:
/// `new` needs valid ones, lookup rejects invalid existing ones.
/// `command` only shapes the fix, so each command suggests itself.
pub fn split_target<'a>(target: &'a str, command: &str) -> Result<(&'a str, Option<&'a str>)> {
    let parts: Vec<&str> = target.split('/').collect();
    match parts.as_slice() {
        [tablet] => Ok((tablet, None)),
        [tablet, slice] => Ok((tablet, Some(slice))),
        _ => Err(Error::new(
            format!("invalid target \"{target}\": expected <tablet> or <tablet>/<slice>"),
            format!("nabu {command} <tablet>/<slice>"),
        )),
    }
}

/// Tablet and slice files are Markdown. The extension is fixed, so a name maps to one file.
pub const EXTENSION: &str = ".md";

/// A root handoff the tablet fully covers moves next to it: `nabu/tablets/<name>.handoff.md` for a
/// plain tablet, `nabu/tablets/<name>/handoff.md` in a stack folder. The `.` keeps it apart from
/// tablet names, which never hold one.
/// TODO: one handoff per tablet. Revisit when two handoffs target one tablet: keep the topic in the
/// name and match a pattern in `list_tablets` and `archive`.
pub const HANDOFF_EXTENSION: &str = ".handoff.md";

#[derive(Debug)]
pub struct Tablet {
    pub name: String,
    pub kind: TabletKind,
}

/// The shape on disk decides the kind: a file is plain, a folder is stacked.
#[derive(Debug)]
pub enum TabletKind {
    /// `nabu/tablets/<name>.md`, the artifact itself.
    Plain { file: PathBuf },
    /// `nabu/tablets/<name>/` with the stack file and one `<N>-<slice>.md` per slice.
    Stacked { dir: PathBuf },
}

impl Tablet {
    /// The file or folder as messages print it (relative to the root).
    pub fn shown(&self) -> String {
        match self.kind {
            TabletKind::Plain { .. } => format!("nabu/tablets/{}{EXTENSION}", self.name),
            TabletKind::Stacked { .. } => format!("nabu/tablets/{}", self.name),
        }
    }

    pub fn path(&self) -> &Path {
        match &self.kind {
            TabletKind::Plain { file } => file,
            TabletKind::Stacked { dir } => dir,
        }
    }

    /// The handoff file next to a plain tablet, and its path as messages print it. `None` for a
    /// stack: its handoff lives inside the folder and moves with it.
    pub fn sibling_handoff(&self) -> Option<(PathBuf, String)> {
        match &self.kind {
            TabletKind::Plain { file } => Some((
                file.with_file_name(format!("{}{HANDOFF_EXTENSION}", self.name)),
                format!("nabu/tablets/{}{HANDOFF_EXTENSION}", self.name),
            )),
            TabletKind::Stacked { .. } => None,
        }
    }

    /// The stack folder, or a refusal for a plain tablet or a folder in the old layout.
    /// One owner for `new`, `status`, and `instructions`, so they never disagree about which tablets have slices.
    /// The old-layout check lives here, before any schema check: an unconverted folder read as a
    /// stack would hide its tasks. `archive` skips it on purpose, so an old tablet still archives.
    pub fn require_stacked(&self) -> Result<&Path> {
        match &self.kind {
            TabletKind::Stacked { dir } => {
                let marker = format!("{}/.nabu.toml", self.shown());
                if fs::symlink_metadata(dir.join(".nabu.toml")).is_ok() {
                    return Err(Error::new(
                        format!("{marker} is from the old folder layout"),
                        format!(
                            "plain tablet: move its blueprint.md to nabu/tablets/{name}{EXTENSION} and delete the folder; stack: make each slice folder one file {shown}/<N>-<slice>{EXTENSION}, then delete every .nabu.toml",
                            name = self.name,
                            shown = self.shown()
                        ),
                    ));
                }
                Ok(dir)
            }
            TabletKind::Plain { .. } => Err(Error::new(
                format!(
                    "tablet \"{}\" is not stacked: {} is one file",
                    self.name,
                    self.shown()
                ),
                format!(
                    "move {} to nabu/tablets/{}/1-<slice>{EXTENSION} to make it a stack",
                    self.shown(),
                    self.name
                ),
            )),
        }
    }
}

/// The stack template of a stacked tablet. A stack folder under a schema without a `stack` key
/// is an error, not a plain tablet: the shape on disk, not the schema, decides the kind.
pub fn require_stack_template<'a>(
    tablet: &Tablet,
    resolved: &'a ResolvedSchema,
) -> Result<&'a StackTemplate> {
    tablet.require_stacked()?;
    resolved.stack.as_ref().ok_or_else(|| {
        Error::new(
            format!(
                "tablet \"{}\" is a stack folder, but {} has no `stack` key",
                tablet.name, resolved.path
            ),
            format!("add stack = \"stack.md\" to {}", resolved.path),
        )
    })
}

pub fn tablets_dir(root: &Path) -> PathBuf {
    root.join("nabu/tablets")
}

/// Archived tablets live here, as messages print it. Never searched by lookup.
pub const ARCHIVE_DIR: &str = "nabu/archive";

/// Comma list for "existing ..." messages; `none` when empty.
pub fn listing<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

/// Active tablets only: `nabu/archive/` is never searched and never listed.
/// Every folder and every `.md` file is a tablet name, even an invalid one: lookup rejects it, so
/// `list` shows it as an error row instead of hiding a stray file. Handoffs and other files are ignored.
/// A handoff left behind by a hand-deleted tablet is hidden too: nothing reads it anymore.
pub fn list_tablets(root: &Path) -> Result<Vec<String>> {
    let mut names: Vec<String> = entries(&tablets_dir(root), "nabu/tablets")?
        .into_iter()
        .filter_map(|(name, path)| {
            if path.is_dir() {
                Some(name)
            } else if name.ends_with(HANDOFF_EXTENSION) {
                None
            } else {
                name.strip_suffix(EXTENSION).map(str::to_string)
            }
        })
        .collect();
    names.sort();
    // `<name>.md` next to `<name>/` is one name: lookup reports the clash.
    names.dedup();
    Ok(names)
}

/// The error lists existing tablets so a typo shows the right name at once.
pub fn find_tablet(root: &Path, name: &str) -> Result<Tablet> {
    let base = tablets_dir(root);
    // `list_tablets` hides dot names, and `.`/`..` would resolve to folders that are not tablets.
    if !name.is_empty() && !name.starts_with('.') {
        let shown_file = format!("nabu/tablets/{name}{EXTENSION}");
        let file = base.join(format!("{name}{EXTENSION}"));
        let dir = base.join(name);
        let has_file = match fs::metadata(&file) {
            Ok(meta) if meta.is_file() => true,
            Ok(_) => {
                return Err(Error::new(
                    format!("{shown_file} is not a regular file"),
                    format!("replace {shown_file} with the tablet file"),
                ));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => {
                return Err(Error::new(
                    format!("cannot read {shown_file}: {err}"),
                    format!("check the permissions of {shown_file}"),
                ));
            }
        };
        let kind = match (has_file, dir.is_dir()) {
            (true, true) => {
                return Err(Error::new(
                    format!("tablet \"{name}\" is both {shown_file} and nabu/tablets/{name}/"),
                    format!(
                        "keep one: move {shown_file} into nabu/tablets/{name}/ as a slice, or remove it"
                    ),
                ));
            }
            (true, false) => Some(TabletKind::Plain { file }),
            (false, true) => Some(TabletKind::Stacked { dir }),
            (false, false) => None,
        };
        if let Some(kind) = kind {
            validate_name(NameKind::Tablet, name)?;
            return Ok(Tablet {
                name: name.to_string(),
                kind,
            });
        }
    }
    let existing = list_tablets(root)?;
    Err(Error::new(
        format!(
            "unknown tablet \"{name}\"; existing tablets: {}",
            listing(existing.iter().map(String::as_str))
        ),
        format!("nabu new {name}"),
    ))
}

#[derive(Debug, PartialEq)]
pub struct Slice {
    pub number: u64,
    pub name: String,
    /// `<N>-<name>`: the file name without the extension.
    pub stem: String,
}

impl Slice {
    pub fn file_name(&self) -> String {
        format!("{}{EXTENSION}", self.stem)
    }
}

/// Files named `<N>-<slice>.md` in the stack folder, ordered by number. Entries that do not start
/// with a digit (the stack file, notes, asset folders) are ignored. Any other entry that starts with
/// a digit is an error: a slice that silently drops out would hide its tasks from `status` and could
/// fake "ready to archive". That covers old `<N>-<slice>/` slice folders too.
pub fn list_slices(tablet: &Tablet) -> Result<Vec<Slice>> {
    let dir = tablet.require_stacked()?;
    let shown = tablet.shown();
    let mut slices = Vec::new();
    for (entry, path) in entries(dir, &shown)? {
        if !entry.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let entry_shown = format!("{shown}/{entry}");
        if path.is_dir() {
            return Err(Error::new(
                format!("{entry_shown} is from the old folder layout"),
                format!(
                    "make each slice folder one file {shown}/<N>-<slice>{EXTENSION}, then delete every .nabu.toml"
                ),
            ));
        }
        let Some((stem, (number, name))) = entry
            .strip_suffix(EXTENSION)
            .and_then(|stem| Some((stem, split_slice_stem(stem)?)))
            .filter(|_| path.is_file())
        else {
            return Err(Error::new(
                format!("{entry_shown} is not a slice file"),
                format!(
                    "rename it to <N>-<slice>{EXTENSION}: whole N, then a lowercase name that starts with a letter"
                ),
            ));
        };
        // The stem as on disk, not rebuilt from the number: `01-a.md` must not be read as `1-a.md`.
        slices.push(Slice {
            number,
            name: name.to_string(),
            stem: stem.to_string(),
        });
    }
    slices.sort_by_key(|slice| slice.number);
    Ok(slices)
}

pub fn split_slice_stem(stem: &str) -> Option<(u64, &str)> {
    let (number, name) = stem.split_once('-')?;
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    is_valid_name(NameKind::Slice, name).then_some((number.parse().ok()?, name))
}

/// Accepts `<N>`, `<slice>` or `<N>-<slice>`.
pub fn find_slice<'a>(tablet: &Tablet, slices: &'a [Slice], key: &str) -> Result<&'a Slice> {
    let matches: Vec<&Slice> = if !key.is_empty() && key.chars().all(|c| c.is_ascii_digit()) {
        slices
            .iter()
            .filter(|slice| key.parse() == Ok(slice.number))
            .collect()
    } else if split_slice_stem(key).is_some() {
        slices.iter().filter(|slice| slice.stem == key).collect()
    } else {
        slices.iter().filter(|slice| slice.name == key).collect()
    };
    match matches.as_slice() {
        [slice] => Ok(slice),
        [] => Err(Error::new(
            format!(
                "unknown slice \"{key}\" in tablet \"{}\"; existing slices: {}",
                tablet.name,
                listing(slices.iter().map(|s| s.stem.as_str()))
            ),
            format!(
                "use {}/<N>, {}/<slice> or {}/<N>-<slice>",
                tablet.name, tablet.name, tablet.name
            ),
        )),
        many => Err(Error::new(
            format!(
                "slice \"{key}\" in tablet \"{}\" matches several files: {}",
                tablet.name,
                listing(many.iter().map(|s| s.stem.as_str()))
            ),
            "rename the duplicate files so every number and name is unique",
        )),
    }
}

/// Names and paths of the entries in `dir`, sorted, hidden ones skipped. A missing folder is empty.
/// `shown` is the folder as messages print it (relative to the root).
fn entries(dir: &Path, shown: &str) -> Result<Vec<(String, PathBuf)>> {
    let read_error = |err: std::io::Error| {
        Error::new(
            format!("cannot read {shown}: {err}"),
            format!("check the permissions of {shown}"),
        )
    };
    let listing = match fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(read_error(err)),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = entry.map_err(read_error)?;
        let name = entry.file_name().into_string().map_err(|name| {
            Error::new(
                format!("{shown} holds an entry whose name is not UTF-8: {name:?}"),
                format!("rename or remove that entry in {shown}"),
            )
        })?;
        if name.starts_with('.') {
            continue;
        }
        found.push((name, entry.path()));
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stacked tablet `t` holding the given files, each empty.
    fn stack_with(files: &[&str]) -> (tempfile::TempDir, Tablet) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("nabu/tablets/t");
        fs::create_dir_all(&dir).unwrap();
        for file in files {
            fs::write(dir.join(file), "").unwrap();
        }
        let tablet = Tablet {
            name: "t".into(),
            kind: TabletKind::Stacked { dir },
        };
        (tmp, tablet)
    }

    fn stems(tablet: &Tablet) -> Vec<String> {
        list_slices(tablet)
            .unwrap()
            .into_iter()
            .map(|s| s.stem)
            .collect()
    }

    #[test]
    fn name_rule_is_kebab_case_with_a_letter_first_for_slices() {
        for ok in ["a", "demo", "42-empty-list-notice", "a1-b2"] {
            assert!(validate_name(NameKind::Tablet, ok).is_ok(), "{ok}");
        }
        for bad in ["", "-a", "A", "a_b", "a b", "ä", "a.b"] {
            assert!(validate_name(NameKind::Tablet, bad).is_err(), "{bad:?}");
        }
        assert!(validate_name(NameKind::Slice, "first").is_ok());
        for bad in ["1", "1-first", "1first", "-x", "Up"] {
            assert!(validate_name(NameKind::Slice, bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn invalid_name_fix_is_a_valid_command() {
        let err = validate_name(NameKind::Tablet, "My Tablet_2")
            .unwrap_err()
            .to_string();
        assert!(
            err.ends_with("fix: use a name like \"my-tablet-2\""),
            "{err}"
        );
        let err = validate_name(NameKind::Slice, "???")
            .unwrap_err()
            .to_string();
        assert!(err.ends_with("fix: use a name like \"my-name\""), "{err}");
    }

    #[test]
    fn slices_are_numbered_files_ordered_by_number() {
        let (_tmp, tablet) = stack_with(&[
            "10-last.md",
            "2-second.md",
            "1-first.md",
            "stack.md",
            "notes.md",
            "x-1.md",
        ]);
        assert_eq!(stems(&tablet), ["1-first", "2-second", "10-last"]);
    }

    #[test]
    fn slice_like_name_that_breaks_the_rule_is_an_error_naming_it() {
        for bad in [
            "1-First.md",
            "3.5-x.md",
            "1-a.markdown",
            "1first.md",
            "2-.md",
        ] {
            let (_tmp, tablet) = stack_with(&["1-ok.md", bad]);
            let err = list_slices(&tablet).unwrap_err().to_string();
            assert!(
                err.contains(&format!("nabu/tablets/t/{bad} is not a slice file")),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn zero_padded_slice_keeps_its_file_name() {
        let (_tmp, tablet) = stack_with(&["01-first.md", "2-second.md"]);
        let slices = list_slices(&tablet).unwrap();
        assert_eq!(slices[0].file_name(), "01-first.md");
        assert_eq!(find_slice(&tablet, &slices, "1").unwrap().stem, "01-first");
    }

    #[test]
    fn old_layout_is_an_error_not_an_empty_stack() {
        // An old plain tablet: a marker and a blueprint, no slices.
        let (_tmp, tablet) = stack_with(&[".nabu.toml", "blueprint.md"]);
        let err = list_slices(&tablet).unwrap_err().to_string();
        assert!(
            err.contains("nabu/tablets/t/.nabu.toml is from the old folder layout"),
            "{err}"
        );
        assert!(
            err.contains("move its blueprint.md to nabu/tablets/t.md"),
            "{err}"
        );
        let (_tmp, tablet) = stack_with(&["stack.md"]);
        fs::create_dir(tablet.path().join("1-first")).unwrap();
        let err = list_slices(&tablet).unwrap_err().to_string();
        assert!(
            err.contains("nabu/tablets/t/1-first is from the old folder layout"),
            "{err}"
        );
    }

    #[test]
    fn slice_file_that_is_a_folder_is_an_error_naming_it() {
        let (_tmp, tablet) = stack_with(&[]);
        fs::create_dir(tablet.path().join("1-first.md")).unwrap();
        let err = list_slices(&tablet).unwrap_err().to_string();
        assert!(err.contains("nabu/tablets/t/1-first.md"), "{err}");
    }

    #[test]
    fn slice_lookup_forms() {
        let (_tmp, tablet) = stack_with(&["1-first.md", "2-second.md"]);
        let slices = list_slices(&tablet).unwrap();
        for key in ["2", "02", "second", "2-second"] {
            assert_eq!(
                find_slice(&tablet, &slices, key).unwrap().stem,
                "2-second",
                "{key}"
            );
        }
    }

    #[test]
    fn unknown_slice_lists_slices() {
        let (_tmp, tablet) = stack_with(&["1-first.md", "2-second.md"]);
        let slices = list_slices(&tablet).unwrap();
        for key in ["3", "third", "1-second"] {
            let err = find_slice(&tablet, &slices, key).unwrap_err().to_string();
            assert!(err.contains("existing slices: 1-first, 2-second"), "{err}");
        }
    }

    fn root_with(files: &[&str], dirs: &[&str]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for dir in dirs {
            fs::create_dir_all(tmp.path().join(dir)).unwrap();
        }
        for file in files {
            let path = tmp.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        tmp
    }

    #[test]
    fn file_is_plain_and_folder_is_stacked() {
        let tmp = root_with(&["nabu/tablets/a.md"], &["nabu/tablets/b"]);
        let a = find_tablet(tmp.path(), "a").unwrap();
        assert!(matches!(a.kind, TabletKind::Plain { .. }));
        assert_eq!(a.shown(), "nabu/tablets/a.md");
        let b = find_tablet(tmp.path(), "b").unwrap();
        assert!(matches!(b.kind, TabletKind::Stacked { .. }));
        assert_eq!(b.shown(), "nabu/tablets/b");
        assert!(a.require_stacked().is_err());
    }

    #[test]
    fn list_holds_md_files_and_folders_once_each() {
        let tmp = root_with(
            &[
                "nabu/tablets/a.md",
                "nabu/tablets/c.md",
                "nabu/tablets/notes.txt",
                "nabu/tablets/.hidden.md",
                "nabu/tablets/a.handoff.md",
            ],
            &[
                "nabu/tablets/b",
                "nabu/tablets/c",
                "nabu/archive/2026-01-01-gone",
            ],
        );
        assert_eq!(list_tablets(tmp.path()).unwrap(), ["a", "b", "c"]);
    }

    #[test]
    fn file_and_folder_of_one_name_is_an_error() {
        let tmp = root_with(&["nabu/tablets/c.md"], &["nabu/tablets/c"]);
        let err = find_tablet(tmp.path(), "c").unwrap_err().to_string();
        assert!(
            err.contains("tablet \"c\" is both nabu/tablets/c.md and nabu/tablets/c/"),
            "{err}"
        );
    }

    #[test]
    fn invalid_tablet_file_name_is_an_error_not_a_tablet() {
        let tmp = root_with(&["nabu/tablets/README.md"], &[]);
        let err = find_tablet(tmp.path(), "README").unwrap_err().to_string();
        assert!(err.contains("invalid tablet name \"README\""), "{err}");
    }

    #[test]
    fn tablet_file_that_is_a_folder_is_an_error_naming_it() {
        let tmp = root_with(&[], &["nabu/tablets/a.md"]);
        let err = find_tablet(tmp.path(), "a").unwrap_err().to_string();
        assert!(
            err.contains("nabu/tablets/a.md is not a regular file"),
            "{err}"
        );
    }

    #[test]
    fn unknown_tablet_lists_tablets_without_archive() {
        let tmp = root_with(
            &["nabu/tablets/b.md"],
            &["nabu/tablets/a", "nabu/archive/2026-01-01-gone"],
        );
        let err = find_tablet(tmp.path(), "gone").unwrap_err().to_string();
        assert!(err.contains("existing tablets: a, b"), "{err}");
        assert!(!err.contains("2026"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_entry_name_is_an_error_naming_the_parent() {
        use std::os::unix::ffi::OsStrExt;
        let (_tmp, tablet) = stack_with(&["1-first.md"]);
        let odd = std::ffi::OsStr::from_bytes(b"2-\xff.md");
        fs::write(tablet.path().join(odd), "").unwrap();
        let err = list_slices(&tablet).unwrap_err().to_string();
        assert!(err.contains("nabu/tablets/t holds an entry"), "{err}");
    }

    #[test]
    fn stack_folder_under_a_schema_without_stack_key_is_an_error() {
        let layers = crate::layers::Layers::load(Path::new("/nonexistent"), None).unwrap();
        let mut resolved = crate::schema::resolve(&layers, "specless", "nabu/config.toml").unwrap();
        let (_tmp, tablet) = stack_with(&[]);
        assert!(require_stack_template(&tablet, &resolved).is_ok());
        resolved.stack = None;
        let err = require_stack_template(&tablet, &resolved)
            .unwrap_err()
            .to_string();
        assert!(err.contains("has no `stack` key"), "{err}");
    }
}
