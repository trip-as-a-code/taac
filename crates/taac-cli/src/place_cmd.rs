//! `taac place`: find places by name and check that trips pin theirs where they are.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Subcommand;
use taac_core::diagnostics::Diagnostic;
use taac_core::loader::distance_m;
use taac_core::model::Place;
use taac_plugin_api::{Capability, FoundPlace, FoundPlaceKind, GeoPoint, PlaceSearchRequest};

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
    /// Look up every place of a site or trip by name and warn where its pin is far from it.
    Check {
        /// `site.yaml`, a trip directory or a trip file.
        #[arg(default_value = "site.yaml")]
        path: PathBuf,
        /// Only check the trip with this slug.
        #[arg(long)]
        trip: Option<String>,
        /// Warn when the match is further than this many metres from the pin.
        #[arg(long, default_value_t = 500)]
        max_distance: u32,
        /// Language for names (BCP 47).
        #[arg(long, default_value = "en")]
        language: String,
        /// Also list the places nothing matched.
        #[arg(long)]
        verbose: bool,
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
            verbose,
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
            let (mut checked, mut unmatched) = (0, Vec::new());
            for t in site
                .trips
                .iter()
                .filter(|t| trip.as_deref().is_none_or(|s| s == t.slug))
            {
                // Areas (a city, a valley) have no single spot to check.
                for (name, place) in t.places.iter().filter(|(_, p)| p.radius.is_none()) {
                    let resp = match plugin.search_places(&PlaceSearchRequest {
                        text: search_text(name),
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
                            break;
                        }
                    };
                    checked += 1;
                    let Some((found, metres)) = closest_match(name, place, &resp.places) else {
                        unmatched.push(name.clone());
                        continue;
                    };
                    if metres > allowed_distance(place, max_distance) {
                        let mut d = Diagnostic::warning(
                            "place.far",
                            format!(
                                "`{name}` is pinned {} from {} `{}` at {:.5}, {:.5}",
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
                }
            }

            for d in &diagnostics {
                eprintln!("{d}");
                if let Some(fix) = &d.fix {
                    eprintln!("  if that's the place:\n{}", indent_block(fix, "    "));
                }
            }
            if verbose && !unmatched.is_empty() {
                eprintln!("nothing matched by name: {}", unmatched.join(", "));
            }
            let far = diagnostics.iter().filter(|d| d.code == "place.far").count();
            eprintln!(
                "place check ({}): {checked} checked, {far} far from their match, {} unmatched ({} live request(s), {} cached)",
                plugin.info().name,
                unmatched.len(),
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

/// A trip's place names carry what helps people (`Shijo Station (Kyoto Metro
/// Karasuma Line)`, `Senso-ji Temple & Kaminarimon`); this is the one place
/// they name, without the brackets and what follows `&`.
fn identity(name: &str) -> String {
    let name = name.split(" & ").next().unwrap_or(name);
    let mut out = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words that say what kind of place it is rather than which one: searches
/// do better without them, and found names spell them differently (`Sta.`).
const GENERIC: &[&str] = &[
    "station", "sta", "stn", "eki", "jr", "bus", "stop", "temple", "shrine", "the",
];

/// What to search for: the place's own name, without generic words.
fn search_text(name: &str) -> String {
    let identity = identity(name);
    let words: Vec<&str> = identity
        .split_whitespace()
        .filter(|w| !GENERIC.contains(&fold(w.trim_end_matches('.')).as_str()))
        .collect();
    if words.is_empty() {
        identity
    } else {
        words.join(" ")
    }
}

/// A name reduced to what identifies it: no brackets, case, accents,
/// punctuation or generic words.
fn core(name: &str) -> String {
    identity(name)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(fold)
        .filter(|w| !GENERIC.contains(&w.as_str()))
        .collect()
}

fn fold(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ā' | 'â' | 'á' | 'à' => 'a',
            'ē' | 'ê' | 'é' | 'è' => 'e',
            'ī' | 'î' | 'í' => 'i',
            'ō' | 'ô' | 'ó' | 'ò' => 'o',
            'ū' | 'û' | 'ú' | 'ù' => 'u',
            other => other,
        })
        .collect()
}

/// Whether a found name is the same place as ours: the same core name, or one
/// holding the other with little else around it.
fn same_name(ours: &str, found: &str) -> bool {
    let (a, b) = (core(ours), core(found));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    short == long
        || (short.chars().count() >= 4
            && long.contains(short.as_str())
            && short.len() * 5 > long.len() * 4)
}

/// Beyond this a match of the same name is another place: Shinjuku Station
/// in Pennsylvania, a bridge of the same name in another prefecture.
const SAME_PLACE_M: f64 = 20_000.0;

/// The nearest found place with our name, and how far it is from our pin.
fn closest_match<'a>(
    name: &str,
    place: &Place,
    found: &'a [FoundPlace],
) -> Option<(&'a FoundPlace, f64)> {
    let station = matches!(place.category.as_deref(), Some("station" | "stop" | "port"));
    found
        .iter()
        .filter(|f| same_name(name, &f.name))
        // A station is only ever another station: a lodge of the same name isn't it.
        .filter(|f| !station || f.kind == FoundPlaceKind::Stop)
        .map(|f| (f, distance_m(place.geo, [f.lat, f.lon])))
        .filter(|(_, metres)| *metres <= SAME_PLACE_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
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

    fn place(geo: [f64; 2], category: &str) -> Place {
        taac_core::yaml::from_str(&format!(
            "{{ geo: [{}, {}], category: {category} }}",
            geo[0], geo[1]
        ))
        .unwrap()
    }

    #[test]
    fn searches_for_the_one_place_a_name_names() {
        assert_eq!(
            search_text("Izu-Nagaoka Station (Izu-Hakone Sunzu Line)"),
            "Izu-Nagaoka"
        );
        assert_eq!(
            search_text("Senso-ji Temple & Kaminarimon (Asakusa)"),
            "Senso-ji"
        );
        assert_eq!(search_text("Kyoto Station"), "Kyoto");
    }

    #[test]
    fn matches_names_by_what_identifies_them() {
        assert!(same_name(
            "Izu-Nagaoka Station (Izu-Hakone Sunzu Line)",
            "IZU-NAGAOKA"
        ));
        assert!(same_name("Gotoku-ji Temple", "Gōtoku-ji Temple"));
        assert!(same_name("Shuzenji Station", "Shuzenji"));
        assert!(same_name("Kyoto Station (Shinkansen)", "Kyoto Sta."));
        // Another Nagaoka, or a hotel named after the town, isn't the station.
        assert!(!same_name("Izu-Nagaoka Station", "Nagaoka"));
        assert!(!same_name(
            "Izu-Nagaoka Station",
            "Izu-nagaoka Hotel Tenbou"
        ));
        assert!(!same_name("Shin-Yokohama Station", "Kita-shin-yokohama"));
    }

    #[test]
    fn a_far_pin_is_matched_to_the_stop_of_its_name() {
        let ours = place([35.0337, 138.9306], "station");
        let results = [
            found(
                "Izu Nagaoka Post Office",
                35.02959,
                138.93372,
                FoundPlaceKind::Place,
            ),
            found("Izu-Nagaoka", 35.03992, 138.94756, FoundPlaceKind::Stop),
        ];
        let (m, metres) = closest_match(
            "Izu-Nagaoka Station (Izu-Hakone Sunzu Line)",
            &ours,
            &results,
        )
        .unwrap();
        assert_eq!(m.name, "Izu-Nagaoka");
        assert!((1500.0..2000.0).contains(&metres), "{metres}");
    }

    #[test]
    fn a_station_is_only_matched_to_stops() {
        let ours = place([35.7808, 139.1484], "station");
        let results = [found(
            "Mitake Sanso",
            35.78508,
            139.15139,
            FoundPlaceKind::Place,
        )];
        assert!(closest_match("Mitakesan Station", &ours, &results).is_none());
    }

    #[test]
    fn a_namesake_far_away_is_another_place() {
        let ours = place([35.6896, 139.7006], "station");
        let results = [found(
            "Shinjuku Station",
            40.27784,
            -76.81468,
            FoundPlaceKind::Place,
        )];
        assert!(closest_match("Shinjuku Station", &ours, &results).is_none());
    }
}
