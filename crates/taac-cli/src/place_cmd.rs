//! `taac place`: find places by name and check that trips pin theirs where they are.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Subcommand;
use taac_core::diagnostics::Diagnostic;
use taac_core::loader::distance_m;
use taac_core::model::Place;
use taac_plugin_api::{
    Capability, FoundPlace, FoundPlaceKind, GeoPoint, PlaceSearchRequest, name_words,
};

use crate::files;
use crate::route_cmd::{PluginArgs, indent_block, load_plugin, print_attribution};

#[derive(Subcommand)]
pub enum PlaceCommand {
    /// Find places by name and print them as `places:` YAML.
    Find {
        /// What to look for, e.g. `Izu-Nagaoka Station`.
        text: String,
        /// Prefer places around `lat,lon`.
        #[arg(long)]
        near: Option<String>,
        /// Language for names (BCP 47).
        #[arg(long, default_value = "en")]
        language: String,
        /// How many to print.
        #[arg(long, default_value_t = 5)]
        limit: u32,
        #[command(flatten)]
        plugin_args: PluginArgs,
    },
    /// Check that places are pinned where map data has the name in their
    /// `listedAs`, and warn where they aren't.
    Check {
        /// `site.yaml`, a trip directory or a trip file.
        #[arg(default_value = "site.yaml")]
        path: PathBuf,
        /// Only check the trip with this slug.
        #[arg(long)]
        trip: Option<String>,
        /// Warn when the listed place is further than this many metres from the pin.
        #[arg(long, default_value_t = 500)]
        max_distance: u32,
        /// Language for names (BCP 47).
        #[arg(long, default_value = "en")]
        language: String,
        /// Also look up places without `listedAs` by their key, and print what
        /// map data has near each pin, to choose a `listedAs` from.
        #[arg(long)]
        suggest: bool,
        /// Fail on warnings too.
        #[arg(long)]
        strict: bool,
        #[command(flatten)]
        plugin_args: PluginArgs,
    },
}

pub fn run(action: PlaceCommand) -> Result<ExitCode> {
    match action {
        PlaceCommand::Find {
            text,
            near,
            language,
            limit,
            plugin_args,
        } => {
            let near = near.as_deref().map(parse_point).transpose()?;
            let mut plugin =
                load_plugin(None, Path::new("."), &plugin_args, Capability::PlaceSearch)?;
            let resp = plugin.search_places(&PlaceSearchRequest {
                text,
                near,
                language: Some(language),
                limit,
            })?;
            if resp.places.is_empty() {
                eprintln!("no places found");
            }
            for place in &resp.places {
                print!("{}", place_yaml(place));
            }
            if let Some(attr) = resp
                .attribution
                .or_else(|| plugin.info().attribution.clone())
            {
                print_attribution(&attr);
            }
            Ok(ExitCode::SUCCESS)
        }
        PlaceCommand::Check {
            path,
            trip,
            max_distance,
            language,
            suggest,
            strict,
            plugin_args,
        } => {
            let (files, key) = files::collect(&path)?;
            let (site, offline_diags) = taac_core::load(&files, &key);
            let Some(site) = site else {
                for d in &offline_diags {
                    eprintln!("{d}");
                }
                bail!("could not load site/trip at {}", path.display());
            };
            let base_dir = if path.is_dir() {
                path.clone()
            } else {
                path.parent().unwrap_or(Path::new(".")).to_path_buf()
            };
            let mut plugin = load_plugin(
                Some(&site),
                &base_dir,
                &plugin_args,
                Capability::PlaceSearch,
            )?;

            let mut diagnostics = Vec::new();
            let (mut checked, mut unlisted) = (0, 0);
            'trips: for t in site
                .trips
                .iter()
                .filter(|t| trip.as_deref().is_none_or(|s| s == t.slug))
            {
                // Areas (a city, a valley) have no single spot to check.
                for (key, place) in t.places.iter().filter(|(_, p)| p.radius.is_none()) {
                    let listed = place.listed_as.as_deref();
                    if listed.is_none() && !suggest {
                        unlisted += 1;
                        continue;
                    }
                    let resp = match plugin.search_places(&PlaceSearchRequest {
                        text: listed.unwrap_or(key).to_owned(),
                        near: Some(GeoPoint {
                            lat: place.geo[0],
                            lon: place.geo[1],
                            name: None,
                        }),
                        language: Some(language.clone()),
                        limit: 10,
                    }) {
                        Ok(resp) => resp,
                        Err(err) => {
                            diagnostics.push(Diagnostic::warning(
                                "place.unavailable",
                                format!(
                                    "couldn't look up places, so the rest weren't checked: {err:#}"
                                ),
                            ));
                            break 'trips;
                        }
                    };
                    let Some(listed) = listed else {
                        unlisted += 1;
                        print_suggestions(key, place, &resp.places);
                        continue;
                    };
                    checked += 1;
                    match listed_match(listed, place, &resp.places) {
                        None => diagnostics.push(
                            Diagnostic::warning(
                                "place.unlisted",
                                format!(
                                    "`{key}`: map data has no `{listed}` within {} of its pin",
                                    format_distance(SAME_PLACE_M)
                                ),
                            )
                            .in_trip(&t.slug),
                        ),
                        Some((found, metres)) if metres > allowed_distance(place, max_distance) => {
                            let mut d = Diagnostic::warning(
                                "place.far",
                                format!(
                                    "`{key}` is pinned {} from {} `{}` at {:.5}, {:.5}",
                                    format_distance(metres),
                                    kind_label(found.kind),
                                    found.name,
                                    found.lat,
                                    found.lon
                                ),
                            )
                            .in_trip(&t.slug);
                            d.fix = Some(format!("geo: [{:.5}, {:.5}]", found.lat, found.lon));
                            diagnostics.push(d);
                        }
                        Some(_) => {}
                    }
                }
            }

            for d in &diagnostics {
                eprintln!("{d}");
                if let Some(fix) = &d.fix {
                    eprintln!("  where map data has it:\n{}", indent_block(fix, "    "));
                }
            }
            let far = diagnostics.iter().filter(|d| d.code == "place.far").count();
            eprintln!(
                "place check ({}): {checked} checked by `listedAs`, {far} far from it, {unlisted} without `listedAs`{} ({} live request(s), {} cached)",
                plugin.info().name,
                if suggest || unlisted == 0 {
                    ""
                } else {
                    " (`--suggest` looks them up)"
                },
                plugin.live_requests(),
                plugin.cache_hits()
            );
            if let Some(attr) = &plugin.info().attribution {
                print_attribution(attr);
            }
            Ok(if strict && !diagnostics.is_empty() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
    }
}

fn parse_point(input: &str) -> Result<GeoPoint> {
    let parsed = input
        .split_once(',')
        .and_then(|(lat, lon)| Some((lat.trim().parse().ok()?, lon.trim().parse().ok()?)));
    let Some((lat, lon)) = parsed else {
        bail!("expected `lat,lon`, got `{input}`");
    };
    Ok(GeoPoint {
        lat,
        lon,
        name: None,
    })
}

fn place_yaml(place: &FoundPlace) -> String {
    let category = match place.kind {
        FoundPlaceKind::Stop => Some("station"),
        _ => place.category.as_deref(),
    };
    let mut out = format!(
        "{}:\n  geo: [{:.5}, {:.5}]\n",
        yaml_key(&place.name),
        place.lat,
        place.lon
    );
    if let Some(category) = category {
        let _ = writeln!(out, "  category: {category}");
    }
    out
}

fn yaml_key(name: &str) -> String {
    if name.chars().any(|c| ":#{}[],&*!|>'\"%@`".contains(c)) {
        format!("'{}'", name.replace('\'', "''"))
    } else {
        name.to_owned()
    }
}

/// Beyond this a place of the same name is another place, not a misplaced pin.
const SAME_PLACE_M: f64 = 20_000.0;

/// The same name, written however: `IZU-NAGAOKA` is `Izu-Nagaoka`, `７０９` is `709`.
fn same_name(a: &str, b: &str) -> bool {
    let a = name_words(a).concat();
    !a.is_empty() && a == name_words(b).concat()
}

/// The nearest found place named exactly `listed`, and how far it is from the pin.
fn listed_match<'a>(
    listed: &str,
    place: &Place,
    found: &'a [FoundPlace],
) -> Option<(&'a FoundPlace, f64)> {
    found
        .iter()
        .filter(|f| same_name(listed, &f.name))
        .map(|f| (f, distance_m(place.geo, [f.lat, f.lon])))
        .filter(|(_, metres)| *metres <= SAME_PLACE_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// What map data has for a place's key near its pin, to pick a `listedAs` from.
fn print_suggestions(key: &str, place: &Place, found: &[FoundPlace]) {
    let mut near: Vec<(&FoundPlace, f64)> = found
        .iter()
        .map(|f| (f, distance_m(place.geo, [f.lat, f.lon])))
        .filter(|(_, metres)| *metres <= SAME_PLACE_M)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    if near.is_empty() {
        eprintln!("`{key}`: nothing found near its pin");
        return;
    }
    eprintln!("`{key}`: if it's one of these, add its name as `listedAs`:");
    for (f, metres) in near.iter().take(3) {
        eprintln!(
            "    {} `{}`, {} away",
            kind_label(f.kind),
            f.name,
            format_distance(*metres)
        );
    }
}

/// Airports and parks are big: their match can sit far from any pin on them.
fn allowed_distance(place: &Place, max_distance: u32) -> f64 {
    let scale = match place.category.as_deref() {
        Some("airport") => 6,
        Some("nature" | "garden" | "park") => 3,
        _ => 1,
    };
    f64::from(max_distance * scale)
}

fn kind_label(kind: FoundPlaceKind) -> &'static str {
    match kind {
        FoundPlaceKind::Stop => "the stop",
        FoundPlaceKind::Place => "the place",
        FoundPlaceKind::Address => "the address",
    }
}

fn format_distance(metres: f64) -> String {
    if metres >= 1000.0 {
        format!("{:.1} km", metres / 1000.0)
    } else {
        format!("{} m", (metres / 10.0).round() * 10.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, lat: f64, lon: f64, kind: FoundPlaceKind) -> FoundPlace {
        FoundPlace {
            name: name.to_owned(),
            lat,
            lon,
            kind,
            category: None,
        }
    }

    fn place(geo: [f64; 2]) -> Place {
        taac_core::yaml::from_str(&format!("{{ geo: [{}, {}] }}", geo[0], geo[1])).unwrap()
    }

    #[test]
    fn a_listed_name_matches_only_itself_however_it_is_written() {
        assert!(same_name("Izu-Nagaoka", "IZU-NAGAOKA"));
        assert!(same_name("伊豆長岡", "伊豆長岡"));
        assert!(!same_name("Shin-Yokohama", "Kita-shin-yokohama"));
        assert!(!same_name("Mitakesan", "Mitake Sanso"));
    }

    #[test]
    fn a_far_pin_is_found_by_its_listed_name() {
        let ours = place([35.0337, 138.9306]);
        let results = [
            found(
                "Izu Nagaoka Post Office",
                35.02959,
                138.93372,
                FoundPlaceKind::Place,
            ),
            found("IZU-NAGAOKA", 35.03992, 138.94756, FoundPlaceKind::Stop),
        ];
        let (m, metres) = listed_match("Izu-Nagaoka", &ours, &results).unwrap();
        assert_eq!(m.name, "IZU-NAGAOKA");
        assert!((1500.0..2000.0).contains(&metres), "{metres}");
    }

    #[test]
    fn a_namesake_far_away_is_another_place() {
        let ours = place([35.6896, 139.7006]);
        let results = [found(
            "Shinjuku Station",
            40.27784,
            -76.81468,
            FoundPlaceKind::Place,
        )];
        assert!(listed_match("Shinjuku Station", &ours, &results).is_none());
    }
}
