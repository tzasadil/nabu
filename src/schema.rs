use crate::error::{Error, Result};
use crate::layers::Layers;
use crate::toml_file::parse_toml;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Unknown keys are errors, missing required keys are errors.
/// One artifact per schema: a tablet is one file, so a second artifact would have nowhere to live.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    // Documentation only: no command prints these two. The schema is named by its folder.
    #[allow(dead_code)]
    pub name: String,
    #[allow(dead_code)]
    pub description: Option<String>,
    /// Template file that `instructions stack` serves for `stack.md`.
    pub stack: Option<String>,
    pub artifact: Artifact,
    pub build: Build,
    /// DECISION: optional, because only `nabu check` needs it. It fails with a fix when absent.
    pub check: Option<Check>,
    /// DECISION: optional => a schema without it still ships, with the revision description as each PR body.
    pub ship: Option<Ship>,
}

/// The content of a tablet file or a slice file. `id` names it in `instructions <id>` and `[rules]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub id: String,
    pub template: String,
    pub description: Option<String>,
    pub instruction: Option<String>,
}

/// Progress is the checkboxes of the artifact file, so build needs no file or dependency keys.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub instruction: Option<String>,
}

/// DECISION: one table holds the section headings that `nabu check` reads, so the check names no artifact section in code.
/// Headings match exactly, ignoring case and surrounding space (`heading_key`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Section whose ticked checkboxes need a proof.
    pub proofs: String,
    /// Section that `--tick-gates` ticks.
    pub gates: String,
    /// Heading -> the comment tags its entries may carry. An empty list accepts any resolving link.
    #[serde(default)]
    pub markers: BTreeMap<String, Vec<String>>,
}

/// What `nabu ship` reads from a tablet or slice file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ship {
    /// Heading of the section that becomes the PR body. Matched like the `[check]` headings.
    pub body: String,
}

/// The form in which headings are compared.
pub fn heading_key(heading: &str) -> String {
    heading.trim().to_lowercase()
}

impl Check {
    /// A heading in two roles would get only one role's check, silently.
    fn reject_shared_headings(&self, path: &str) -> Result<()> {
        let mut seen = Vec::new();
        for heading in [&self.proofs, &self.gates]
            .into_iter()
            .chain(self.markers.keys())
        {
            let key = heading_key(heading);
            if seen.contains(&key) {
                return Err(Error::new(
                    format!(
                        "{path}: heading \"{}\" is used twice in [check]",
                        heading.trim()
                    ),
                    format!(
                        "give `proofs`, `gates`, and each key of [check.markers] a different heading in {path}"
                    ),
                ));
            }
            seen.push(key);
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct ResolvedSchema {
    pub schema: Schema,
    /// Where the winning `schema.toml` lives, as messages print it.
    pub path: String,
    /// Text of the artifact template. `resolve` rejects the schema when no layer has it.
    pub template: String,
    /// Set when the schema has a `stack` key. Its template is known to resolve.
    pub stack: Option<StackTemplate>,
}

#[derive(Debug)]
pub struct StackTemplate {
    /// File name of the stack file in a stacked tablet folder.
    pub file: String,
    pub text: String,
}

/// Takes the whole `schema.toml` from the nearest layer that has one.
/// `named_in` is the file that named the schema, so the unknown-schema fix points at the right file.
pub fn resolve(layers: &Layers, name: &str, named_in: &str) -> Result<ResolvedSchema> {
    let Some((path, text)) = layers.schema_file(name) else {
        let found: Vec<_> = layers.schema_names().into_iter().collect();
        return Err(Error::new(
            format!("unknown schema \"{name}\"; found: {}", found.join(", ")),
            format!("set schema = \"<name>\" in {named_in} to one of the found schemas"),
        ));
    };
    let schema: Schema = parse_toml(&path, text)?;
    if let Some(check) = &schema.check {
        check.reject_shared_headings(&path)?;
    }
    let stack = schema
        .stack
        .as_deref()
        .map(|file| stack_template(layers, name, &path, file))
        .transpose()?;
    let artifact = &schema.artifact;
    let template = layers
        .template(name, &artifact.template)
        .ok_or_else(|| {
            Error::new(
                format!(
                    "{path}: template \"{}\" of artifact \"{}\" is in no layer",
                    artifact.template, artifact.id
                ),
                format!(
                    "add schemas/{name}/templates/{} to a layer, or change `template` in {path}",
                    artifact.template
                ),
            )
        })?
        .to_string();
    Ok(ResolvedSchema {
        schema,
        path,
        template,
        stack,
    })
}

/// No folder part and no leading dot: the name cannot leave its folder.
fn is_plain_file_name(name: &str) -> bool {
    !(name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.'))
}

fn stack_template(layers: &Layers, name: &str, path: &str, file: &str) -> Result<StackTemplate> {
    // The file is written inside the tablet folder, so it must be a plain name.
    // Checked here, before `new` writes anything, to avoid a half-created tablet.
    if !is_plain_file_name(file) {
        return Err(Error::new(
            format!("{path}: invalid `stack` value \"{file}\""),
            format!("set stack to a plain file name such as \"stack.md\" in {path}"),
        ));
    }
    let text = layers.template(name, file).ok_or_else(|| {
        Error::new(
            format!("{path}: stack template \"{file}\" is in no layer"),
            format!(
                "add schemas/{name}/templates/{file} to a layer, or remove `stack` from {path}"
            ),
        )
    })?;
    Ok(StackTemplate {
        file: file.to_string(),
        text: text.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::Layer;

    fn builtin() -> Layers {
        Layers::load(std::path::Path::new("/nonexistent"), None).unwrap()
    }

    const MINIMAL: &str = r#"
name = "specless"
stack = "stack.md"
[artifact]
id = "a"
template = "t.md"
[build]
"#;

    #[test]
    fn built_in_schema_loads_with_zero_config() {
        let resolved = resolve(&builtin(), "specless", "nabu/config.toml").unwrap();
        assert_eq!(resolved.schema.artifact.id, "blueprint");
        assert_eq!(resolved.path, "defaults/schemas/specless/schema.toml");
        assert!(resolved.stack.unwrap().text.starts_with("# Stack:"));
    }

    #[test]
    fn repo_override_wins_whole_file_and_templates_resolve_per_file() {
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/override");
        let layers = Layers::load(&fixture, None).unwrap();
        let resolved = resolve(&layers, "specless", "nabu/config.toml").unwrap();
        assert_eq!(resolved.path, "nabu/schemas/specless/schema.toml");
        assert!(resolved.stack.is_none());
        assert!(resolved.template.contains("## Intent"));
        assert!(
            layers
                .template("specless", "stack.md")
                .unwrap()
                .starts_with("# Stack:")
        );
    }

    #[test]
    fn a_heading_in_two_check_roles_is_an_error_naming_the_file() {
        let schema = format!(
            "{MINIMAL}[check]\nproofs = \"Contracts\"\ngates = \"Gates\"\n[check.markers]\n\" contracts \" = []\n"
        );
        let layers = Layers::from_layers(vec![Layer::new(
            "nabu/",
            [
                ("schemas/specless/schema.toml", schema.as_str()),
                ("schemas/specless/templates/t.md", "t"),
                ("schemas/specless/templates/stack.md", "s"),
            ],
        )]);
        let err = resolve(&layers, "specless", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("nabu/schemas/specless/schema.toml"), "{err}");
        assert!(err.contains("\"contracts\" is used twice"), "{err}");
    }

    #[test]
    fn unknown_schema_lists_found_ones() {
        let err = resolve(&builtin(), "nope", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("unknown schema \"nope\"; found: specless"),
            "{err}"
        );
        assert!(
            err.ends_with("in nabu/config.toml to one of the found schemas"),
            "{err}"
        );
    }

    #[test]
    fn missing_required_key_names_the_file() {
        let layers = Layers::from_layers(vec![Layer::new(
            "nabu/",
            [("schemas/s/schema.toml", "name = \"s\"\n[build]\n")],
        )]);
        let err = resolve(&layers, "s", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("nabu/schemas/s/schema.toml"), "{err}");
        assert!(err.contains("artifact"), "{err}");
    }

    /// The old multi-artifact keys must fail loudly, not be ignored.
    #[test]
    fn multi_artifact_schema_is_an_error_naming_the_file() {
        let old = "name = \"s\"\n[[artifacts]]\nid = \"a\"\ngenerates = \"a.md\"\ntemplate = \"t.md\"\n[build]\nrequires = []\ntracks = \"a.md\"\n";
        let layers = Layers::from_layers(vec![Layer::new(
            "nabu/",
            [
                ("schemas/s/schema.toml", old),
                ("schemas/s/templates/t.md", "t"),
            ],
        )]);
        let err = resolve(&layers, "s", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("nabu/schemas/s/schema.toml"), "{err}");
        assert!(err.contains("artifacts"), "{err}");
    }

    #[test]
    fn template_in_no_layer_names_artifact_and_template() {
        let layers = Layers::from_layers(vec![Layer::new(
            "nabu/",
            [(
                "schemas/s/schema.toml",
                MINIMAL.replace("stack = \"stack.md\"\n", "").as_str(),
            )],
        )]);
        let err = resolve(&layers, "s", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("template \"t.md\" of artifact \"a\" is in no layer"),
            "{err}"
        );
        assert!(err.contains("schemas/s/templates/t.md"), "{err}");
    }

    #[test]
    fn unresolvable_stack_template_names_file_and_template() {
        let layers = Layers::from_layers(vec![Layer::new(
            "nabu/",
            [
                ("schemas/specless/schema.toml", MINIMAL),
                ("schemas/specless/templates/t.md", "t"),
            ],
        )]);
        let err = resolve(&layers, "specless", "nabu/config.toml")
            .unwrap_err()
            .to_string();
        assert!(err.contains("nabu/schemas/specless/schema.toml"), "{err}");
        assert!(err.contains("\"stack.md\""), "{err}");
    }

    #[test]
    fn stack_value_must_be_a_plain_file_name() {
        for bad in ["sub/x.md", "sub\\x.md", "../x.md", ".hidden.md", ""] {
            let schema = MINIMAL.replace("stack.md", &bad.replace('\\', "\\\\"));
            let layers = Layers::from_layers(vec![Layer::new(
                "nabu/",
                [
                    ("schemas/specless/schema.toml", schema.as_str()),
                    ("schemas/specless/templates/sub/x.md", "x"),
                    ("schemas/specless/templates/t.md", "t"),
                ],
            )]);
            let err = resolve(&layers, "specless", "nabu/config.toml")
                .unwrap_err()
                .to_string();
            assert!(err.contains("invalid `stack` value"), "{bad:?}: {err}");
            assert!(err.contains("nabu/schemas/specless/schema.toml"), "{err}");
        }
    }
}
