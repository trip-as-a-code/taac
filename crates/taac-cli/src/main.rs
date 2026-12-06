//! `taac`: validate trips, compile artifacts, export for the web, emit schemas.

mod files;
#[cfg(feature = "plugins")]
mod place_cmd;
#[cfg(feature = "plugins")]
mod route_cmd;
mod secret_cmd;
mod sources;
#[cfg(feature = "plugins")]
mod staged;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use taac_core::diagnostics::{Diagnostic, has_errors};
use taac_core::generators;

#[derive(Parser)]
#[command(
    name = "taac",
    version,
    about = "Trip as a Code: trips declared in YAML, compiled into calendars, maps, ledgers and a website"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a site file or trip (file or directory) for errors.
    Validate {
        /// `site.yaml`, a trip directory or a trip file.
        #[arg(default_value = "site.yaml")]
        path: PathBuf,
        /// Fail on warnings too.
        #[arg(long)]
        strict: bool,
        /// Also run online checks (e.g. route verification via configured Extism plugins).
        #[cfg(feature = "plugins")]
        #[arg(long)]
        online: bool,
        #[cfg(feature = "plugins")]
        #[command(flatten)]
        plugin_args: route_cmd::PluginArgs,
    },
    /// Plan and verify routes using Extism route-provider plugins.
    #[cfg(feature = "plugins")]
    Route {
        #[command(subcommand)]
        action: route_cmd::RouteCommand,
    },
    /// Find places by name, and check that trips pin theirs where they are.
    #[cfg(feature = "plugins")]
    Place {
        #[command(subcommand)]
        action: place_cmd::PlaceCommand,
    },
    /// Compile every trip into ICS, `GeoJSON`, Beancount and Markdown.
    Build {
        #[arg(default_value = "site.yaml")]
        path: PathBuf,
        #[arg(short, long, default_value = "dist")]
        out: PathBuf,
        /// Include confidential values from the site's `secrets` sources,
        /// `.env`, `secrets.yaml` and the environment. Never publish the result.
        #[arg(long)]
        reveal: bool,
        /// Environment variable holding the `KeePass` vaults' password (with
        /// `--reveal`); otherwise each vault asks for its own.
        #[arg(long)]
        vault_password_env: Option<String>,
    },
    /// Manage `KeePass` 4 (`.kdbx`) vaults for confidential trip values and attachments.
    Secret {
        #[command(subcommand)]
        action: secret_cmd::SecretCommand,
    },
    /// Print the web export (JSON) the frontend renders.
    Export {
        #[arg(default_value = "site.yaml")]
        path: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Write the JSON Schemas for trip and site files.
    Schema {
        #[arg(short, long, default_value = "schema")]
        out: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Validate {
            path,
            strict,
            #[cfg(feature = "plugins")]
            online,
            #[cfg(feature = "plugins")]
            plugin_args,
        } => {
            let (files, key) = files::collect(&path)?;
            #[cfg_attr(not(feature = "plugins"), allow(unused_mut))]
            let (site, mut diagnostics) = taac_core::load(&files, &key);
            report(&diagnostics);
            #[cfg(feature = "plugins")]
            if online && let Some(ref loaded_site) = site {
                let base_dir = if path.is_dir() {
                    path.clone()
                } else {
                    path.parent()
                        .unwrap_or(std::path::Path::new("."))
                        .to_path_buf()
                };
                let online_diags =
                    route_cmd::run_online_check(loaded_site, &base_dir, None, None, &plugin_args)?;
                diagnostics.extend(online_diags);
            }
            let trips = site.map_or(0, |s| s.trips.len());
            let errors = diagnostics.iter().filter(|d| d.is_error()).count();
            let warnings = diagnostics.len() - errors;
            eprintln!("{trips} trip(s), {errors} error(s), {warnings} warning(s)");
            Ok(if errors > 0 || (strict && warnings > 0) {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        #[cfg(feature = "plugins")]
        Command::Route { action } => route_cmd::run(action),
        #[cfg(feature = "plugins")]
        Command::Place { action } => place_cmd::run(action),
        Command::Build {
            path,
            out,
            reveal,
            vault_password_env,
        } => {
            let (files, key) = files::collect(&path)?;
            let (site, diagnostics) = taac_core::load(&files, &key);
            report(&diagnostics);
            let Some(site) = site.filter(|_| !has_errors(&diagnostics)) else {
                bail!("fix the errors above first");
            };
            let secrets =
                reveal.then(|| sources::reveal(&site, &path, vault_password_env.as_deref()));
            for trip in &site.trips {
                let dir = out.join(&trip.slug);
                fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
                let artifacts = [
                    (
                        "trip.ics",
                        generators::ics::generate(trip, secrets.as_ref(), None),
                    ),
                    ("map.geojson", generators::geojson::generate(trip)),
                    ("budget.beancount", generators::beancount::generate(trip)),
                    (
                        "itinerary.md",
                        generators::markdown::generate(trip, secrets.as_ref()),
                    ),
                ];
                for (name, content) in artifacts {
                    fs::write(dir.join(name), content)?;
                }
                eprintln!("{} → {}", trip.slug, dir.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret { action } => secret_cmd::run(action),
        Command::Export { path, out } => {
            let (files, key) = files::collect(&path)?;
            let export = taac_core::export(&files, &key).map_err(|diagnostics| {
                report(&diagnostics);
                anyhow::anyhow!("fix the errors above first")
            })?;
            report(&export.diagnostics);
            let json = serde_json::to_string_pretty(&export)?;
            match out {
                Some(out) => {
                    fs::write(&out, json).with_context(|| format!("writing {}", out.display()))?;
                }
                None => println!("{json}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Schema { out } => {
            fs::create_dir_all(&out)?;
            for (name, schema) in [
                ("trip.v1alpha4.json", taac_core::schema::trip()),
                ("site.v1alpha4.json", taac_core::schema::site()),
            ] {
                let mut json = serde_json::to_string_pretty(&schema)?;
                json.push('\n');
                fs::write(out.join(name), json)?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn report(diagnostics: &[Diagnostic]) {
    for d in diagnostics {
        eprintln!("{d}");
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
