use crate::error::{Error, Result};
use crate::tablets::{ARCHIVE_DIR, EXTENSION, HANDOFF_EXTENSION, TabletKind, find_tablet};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// One rename into the archive folder: source path, source as printed, target file name.
struct Move {
    from: PathBuf,
    from_shown: String,
    name: String,
}

/// Returns the printed result: each new path relative to the root, one per line.
/// Moves the tablet file or the whole stack folder with one `fs::rename`, so a tablet is either
/// fully active or fully archived. A plain tablet's handoff follows in a second rename. Needs no
/// schema and reads no slice: a tablet with a broken schema or the old folder layout still archives.
pub fn run(root: &Path, target: &str) -> Result<String> {
    // Before lookup: `a/b` must not report "unknown tablet" for a slice path.
    if let Some((tablet, _)) = target.split_once('/') {
        return Err(Error::new(
            format!("cannot archive \"{target}\": archive moves whole tablets"),
            format!("nabu archive {tablet}"),
        ));
    }
    let tablet = find_tablet(root, target)?;
    let date = today();
    let suffix = match tablet.kind {
        TabletKind::Plain { .. } => EXTENSION,
        TabletKind::Stacked { .. } => "",
    };
    let mut moves = vec![Move {
        from: tablet.path().to_path_buf(),
        from_shown: tablet.shown(),
        name: format!("{date}-{}{suffix}", tablet.name),
    }];
    if let Some((from, from_shown)) = tablet.sibling_handoff()
        && exists(&from, &from_shown)?
    {
        moves.push(Move {
            from,
            from_shown,
            name: format!("{date}-{}{HANDOFF_EXTENSION}", tablet.name),
        });
    }

    // Created before the existence check on purpose: an existing target implies the archive folder
    // exists, so a refusal never changes the tree. It also makes a file named `nabu/archive` fail
    // here with a clear cause, instead of as a "not a directory" error on the target lookup.
    let archive_dir = root.join(ARCHIVE_DIR);
    fs::create_dir_all(&archive_dir).map_err(|err| {
        Error::new(
            format!("cannot create {ARCHIVE_DIR}: {err}"),
            format!("check that {ARCHIVE_DIR} is a folder you can write, then rerun"),
        )
    })?;

    // Every target is checked before the first rename => a refusal never leaves a tablet half moved.
    // Required check: `fs::rename` silently replaces an empty target folder or any target file on Linux.
    for to in &moves {
        let shown = format!("{ARCHIVE_DIR}/{}", to.name);
        if exists(&archive_dir.join(&to.name), &shown)? {
            return Err(Error::new(
                format!("{shown} already exists"),
                format!("rename or remove {shown}, then rerun"),
            ));
        }
    }

    // `nabu/` lives in one repo, so source and target share a file system and each rename is atomic.
    let mut done: Vec<String> = Vec::new();
    for to in &moves {
        let shown = format!("{ARCHIVE_DIR}/{}", to.name);
        if let Err(err) = fs::rename(&to.from, archive_dir.join(&to.name)) {
            let cause = format!("cannot move {} to {shown}: {err}", to.from_shown);
            return Err(match done.as_slice() {
                [] => Error::new(cause, "check the permissions and rerun"),
                moved => Error::new(
                    format!("{cause}; already archived: {}", moved.join(", ")),
                    format!("move {} to {shown} by hand", to.from_shown),
                ),
            });
        }
        done.push(shown);
    }
    Ok(done.join("\n"))
}

/// `symlink_metadata` so a dangling symlink counts as existing too.
fn exists(path: &Path, shown: &str) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(Error::new(
            format!("cannot check {shown}: {err}"),
            format!("check the permissions of {shown}"),
        )),
    }
}

/// ISO date in the system time zone. A UTC date would be off by one day for hours after local
/// midnight. Never blocks: an undetectable zone falls back to UTC with a warning on stderr.
fn today() -> String {
    let zone = TimeZone::try_system().unwrap_or_else(|_| {
        eprintln!("warning: system time zone unknown, using the UTC date; set TZ");
        TimeZone::UTC
    });
    Timestamp::now().to_zoned(zone).date().to_string()
}
