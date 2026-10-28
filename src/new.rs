use crate::config::Config;
use crate::error::{Error, Result};
use crate::layers::Layers;
use crate::schema;
use crate::tablets::{
    EXTENSION, NameKind, find_tablet, list_slices, split_target, tablets_dir, validate_name,
};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// Returns the printed result: the created path relative to the root.
/// Every refusal happens before the first write => a refused call leaves the tree unchanged.
/// Every file it writes is empty: empty is never done, so a later template edit cannot make an
/// untouched file look done. Skills fill the files from `nabu instructions`.
pub fn run(
    root: &Path,
    layers: &Layers,
    config: &Config,
    target: &str,
    stack: bool,
) -> Result<String> {
    match split_target(target, "new")? {
        (tablet, None) => {
            validate_name(NameKind::Tablet, tablet)?;
            new_tablet(root, layers, config, tablet, stack)
        }
        (tablet, Some(slice)) => {
            validate_name(NameKind::Tablet, tablet)?;
            validate_name(NameKind::Slice, slice)?;
            if stack {
                return Err(Error::new(
                    "--stack applies to a tablet, not to a slice",
                    format!("nabu new {tablet}/{slice}"),
                ));
            }
            new_slice(root, tablet, slice)
        }
    }
}

fn new_tablet(
    root: &Path,
    layers: &Layers,
    config: &Config,
    name: &str,
    stack: bool,
) -> Result<String> {
    let base = tablets_dir(root);
    let file = base.join(format!("{name}{EXTENSION}"));
    let dir = base.join(name);
    for (path, shown) in [
        (&file, format!("nabu/tablets/{name}{EXTENSION}")),
        (&dir, format!("nabu/tablets/{name}")),
    ] {
        if fs::symlink_metadata(path).is_ok() {
            return Err(Error::new(
                format!("tablet \"{name}\" already exists at {shown}"),
                "pick another name, or work in the existing tablet",
            ));
        }
    }
    // Resolved even for a plain tablet: a broken config schema fails here, not at the first `status`.
    let resolved = schema::resolve(layers, &config.schema, "nabu/config.toml")?;
    if !stack {
        let shown = format!("nabu/tablets/{name}{EXTENSION}");
        create_dir(&base, "nabu/tablets")?;
        write_new(&file, &shown)?;
        return Ok(shown);
    }
    let Some(template) = &resolved.stack else {
        return Err(Error::new(
            format!(
                "{}: schema has no `stack` key, so it cannot make a stacked tablet",
                resolved.path
            ),
            format!("add stack = \"stack.md\" to {}", resolved.path),
        ));
    };
    let shown = format!("nabu/tablets/{name}");
    create_dir(&dir, &shown)?;
    write_new(
        &dir.join(&template.file),
        &format!("{shown}/{}", template.file),
    )?;
    Ok(shown)
}

/// Needs no schema: the stack folder alone makes a tablet stacked.
fn new_slice(root: &Path, tablet_name: &str, slice: &str) -> Result<String> {
    let tablet = find_tablet(root, tablet_name)?;
    let dir = tablet.require_stacked()?;
    let slices = list_slices(&tablet)?;
    if let Some(used) = slices.iter().find(|existing| existing.name == slice) {
        return Err(Error::new(
            format!(
                "slice \"{slice}\" already exists in tablet \"{tablet_name}\" as {}",
                used.file_name()
            ),
            "pick another slice name",
        ));
    }
    let number = slices
        .iter()
        .map(|s| s.number)
        .max()
        .map_or(1, |max| max + 1);
    let file = format!("{number}-{slice}{EXTENSION}");
    let shown = format!("{}/{file}", tablet.shown());
    write_new(&dir.join(&file), &shown)?;
    Ok(shown)
}

fn create_dir(dir: &Path, shown: &str) -> Result<()> {
    fs::create_dir_all(dir).map_err(|err| {
        Error::new(
            format!("cannot create {shown}: {err}"),
            "check the folder permissions and rerun",
        )
    })
}

/// Creates an empty file and never replaces one: a race with another writer is a refusal, not data loss.
fn write_new(path: &Path, shown: &str) -> Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(drop)
        .map_err(|err| {
            if err.kind() == ErrorKind::AlreadyExists {
                Error::new(
                    format!("{shown} already exists"),
                    "pick another name, or work in the existing file",
                )
            } else {
                Error::new(
                    format!("cannot write {shown}: {err}"),
                    "check the folder permissions and rerun",
                )
            }
        })
}
