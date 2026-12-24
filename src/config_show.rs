//! `goodflows config show`: the merged config and where its values came from.

use crate::config::{Config, LoadOptions, ProjectSource, Reporting};
use crate::config_layers::{LayerRole, Merged};
use crate::output::Output;
use anyhow::Result;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub async fn show(
    explicit: Option<&Path>,
    sources: bool,
    json: bool,
    output: &Output,
) -> Result<u8> {
    let (config, _, merged) = Config::load_layered(explicit, LoadOptions::default())?;
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let reporting = config.reporting.as_ref();
    if json {
        let mut event = json!({
            "type": "config",
            "layers": merged.layers.iter().map(|layer| json!({
                "role": layer.role.as_str(),
                "path": layer.path.to_string_lossy(),
                "state": layer.state.as_str(),
            })).collect::<Vec<_>>(),
            "config": serde_json::to_value(&merged.table)?,
            "reporting": reporting.map(|r| reporting_json(r, &set)),
        });
        if sources {
            event["sources"] = merged
                .sources
                .iter()
                .map(|(key, role)| (key.clone(), json!(role.as_str())))
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
        output.emit(event).await?;
    } else {
        print!("{}", text(&merged, reporting, sources, &set)?);
    }
    Ok(0)
}

fn reporting_json(reporting: &Reporting, set: &dyn Fn(&str) -> bool) -> Value {
    let (source, env) = match reporting.project_source() {
        ProjectSource::Literal => ("literal", None),
        ProjectSource::Env { name, .. } => ("env", Some(name)),
    };
    let variable = |name: &str| json!({"name": name, "set": set(name)});
    json!({
        "project": reporting.project(),
        "project_source": source,
        "project_env": env,
        "url_env": variable(&reporting.url_env),
        "token_env": variable(&reporting.token_env),
    })
}

fn text(
    merged: &Merged,
    reporting: Option<&Reporting>,
    sources: bool,
    set: &dyn Fn(&str) -> bool,
) -> Result<String> {
    let mut out = toml::to_string(&merged.table)?;
    if !sources {
        return Ok(out);
    }
    let cwd = std::env::current_dir().and_then(|dir| dir.canonicalize());
    let shown = |path: &Path| -> PathBuf {
        cwd.as_ref()
            .ok()
            .and_then(|dir| path.strip_prefix(dir).ok())
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf)
    };
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str("Layers:\n");
    for layer in &merged.layers {
        writeln!(
            out,
            "  {:<5}  {}  {}",
            layer.role.as_str(),
            shown(&layer.path).display(),
            layer.state.as_str()
        )?;
    }
    out.push_str("\nSources:\n");
    let file = |role: LayerRole| {
        merged
            .layers
            .iter()
            .find(|layer| layer.role == role)
            .and_then(|layer| layer.path.file_name())
            .map_or_else(
                || role.as_str().to_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
    };
    if merged.sources.is_empty() {
        out.push_str("  (none)\n");
    }
    for (key, role) in &merged.sources {
        writeln!(out, "  {key} → {}", file(*role))?;
    }
    if let Some(reporting) = reporting {
        let state = |name: &str| if set(name) { "set" } else { "unset" };
        let project = reporting.project().unwrap_or("(none)");
        out.push_str("\nReporting:\n");
        match reporting.project_source() {
            ProjectSource::Literal => writeln!(out, "  project: {project} (literal)")?,
            ProjectSource::Env { name, set } => writeln!(
                out,
                "  project: {project} from ${name} ({})",
                if set { "set" } else { "unset" }
            )?,
        }
        for (key, name) in [
            ("url_env", &reporting.url_env),
            ("token_env", &reporting.token_env),
        ] {
            writeln!(out, "  {key}: {name} ({})", state(name))?;
        }
    }
    Ok(out)
}
