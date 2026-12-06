//! Load staged git snapshots of a site/trip and find which transport legs changed.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use taac_core::loader::{Files, Site, Trip, join, parent};
use taac_core::model::{Item, SiteFile};
use taac_plugins::item_kind_to_route_mode;

/// Fingerprint of a route-checkable itinerary leg, including resolved endpoint coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LegKey {
    trip_slug: String,
    mode: String,
    start: String,
    end: String,
    from_lat_bits: u64,
    from_lon_bits: u64,
    to_lat_bits: u64,
    to_lon_bits: u64,
    carriers: Vec<String>,
    number: Option<String>,
}

/// Result of inspecting the git staging area for changed transport legs.
pub enum StagedCheck {
    NoChanges,
    Changed {
        site: Box<Site>,
        changed_legs: HashSet<LegKey>,
    },
}

fn coord_bits(v: f64) -> u64 {
    if v == 0.0 {
        0.0_f64.to_bits()
    } else {
        v.to_bits()
    }
}

/// Build the comparison key for a route-checkable leg, or `None` if the item is not route-checked.
pub fn leg_key(trip: &Trip, item: &Item) -> Option<LegKey> {
    let mode = item_kind_to_route_mode(item.kind)?;
    let (Some(start), Some(end)) = (item.start, item.end) else {
        return None;
    };
    let places = trip.item_places(item);
    if places.len() < 2 {
        return None;
    }
    let (_, from_place) = &places[0];
    let (_, to_place) = &places[places.len() - 1];
    Some(LegKey {
        trip_slug: trip.slug.clone(),
        mode: mode.as_str().to_owned(),
        start: start.to_string(),
        end: end.to_string(),
        from_lat_bits: coord_bits(from_place.geo[0]),
        from_lon_bits: coord_bits(from_place.geo[1]),
        to_lat_bits: coord_bits(to_place.geo[0]),
        to_lon_bits: coord_bits(to_place.geo[1]),
        // What timetables are asked about: a new display name needs no check.
        carriers: item
            .transport
            .as_ref()
            .map_or_default(taac_core::model::Transport::carrier_names),
        number: item
            .transport
            .as_ref()
            .and_then(|t| t.number_name().map(str::to_owned)),
    })
}

/// Return the keys of route-checkable legs present in `staged` that were not identically in `head`.
pub fn diff_legs(staged: &Site, head: Option<&Site>) -> HashSet<LegKey> {
    let mut head_keys = HashSet::new();
    if let Some(head_site) = head {
        for trip in &head_site.trips {
            for item in &trip.itinerary {
                if let Some(k) = leg_key(trip, item) {
                    head_keys.insert(k);
                }
            }
        }
    }

    let mut changed = HashSet::new();
    for trip in &staged.trips {
        for item in &trip.itinerary {
            if let Some(k) = leg_key(trip, item)
                && !head_keys.contains(&k)
            {
                changed.insert(k);
            }
        }
    }
    changed
}

/// Load the staged site/trip at `path` from the git index and compare it against `HEAD`.
pub fn load_staged_diff(path: &Path) -> Result<StagedCheck> {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    let root_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let key = path
        .file_name()
        .with_context(|| format!("{} has no file name", path.display()))?
        .to_string_lossy()
        .into_owned();

    let git_dir_probe = if path.is_dir() { path } else { &root_dir };
    let repo_root = git_repo_root(git_dir_probe)?;

    let canon_repo = fs::canonicalize(&repo_root).unwrap_or_else(|_| repo_root.clone());
    let canon_root = fs::canonicalize(&root_dir).unwrap_or_else(|_| root_dir.clone());
    let site_prefix = canon_root
        .strip_prefix(&canon_repo)
        .ok()
        .map_or_default(path_to_slashes);

    // Fast path: if no YAML files under the site root are staged, nothing to check.
    let staged_paths = git_stdout(
        &repo_root,
        &["diff", "--cached", "--name-only", "--diff-filter=ACMR"],
    )?;
    let has_staged_yaml = staged_paths.lines().any(|line| {
        let under_prefix = if site_prefix.is_empty() {
            true
        } else {
            line.starts_with(&format!("{site_prefix}/"))
        };
        let is_yaml = Path::new(line)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"));
        let ignored = line
            .split('/')
            .any(|seg| seg.starts_with('.') || seg == "node_modules" || seg == "target");
        under_prefix && is_yaml && !ignored
    });
    if !has_staged_yaml {
        return Ok(StagedCheck::NoChanges);
    }

    let is_dir = path.is_dir();
    let staged_files = collect_from_git(&repo_root, &site_prefix, &key, is_dir, None)?;
    let (staged_site, offline_diags) = taac_core::load(&staged_files, &key);
    let Some(staged_site) = staged_site else {
        for d in &offline_diags {
            eprintln!("{d}");
        }
        bail!("could not load staged site/trip at {}", path.display());
    };

    let head_site = collect_from_git(&repo_root, &site_prefix, &key, is_dir, Some("HEAD"))
        .ok()
        .and_then(|head_files| taac_core::load(&head_files, &key).0);

    let changed_legs = diff_legs(&staged_site, head_site.as_ref());
    if changed_legs.is_empty() {
        return Ok(StagedCheck::NoChanges);
    }

    Ok(StagedCheck::Changed {
        site: Box::new(staged_site),
        changed_legs,
    })
}

fn path_to_slashes(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn join_repo(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_owned()
    } else if rel.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix}/{rel}")
    }
}

fn strip_prefix<'a>(repo_path: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        Some(repo_path)
    } else {
        repo_path.strip_prefix(&format!("{prefix}/"))
    }
}

fn wanted_file(path: &str) -> bool {
    if path
        .split('/')
        .any(|seg| seg.starts_with('.') || seg == "node_modules" || seg == "target")
    {
        return false;
    }
    [".yaml", ".yml"].iter().any(|ext| path.ends_with(ext))
}

fn collect_from_git(
    repo_root: &Path,
    site_prefix: &str,
    key: &str,
    is_dir: bool,
    rev: Option<&str>,
) -> Result<Files> {
    let mut files = Files::new();
    let entry_repo_path = join_repo(site_prefix, key);

    if is_dir {
        load_git_dir(repo_root, site_prefix, &entry_repo_path, rev, &mut files)?;
        return Ok(files);
    }

    let content = git_show(repo_root, rev, &entry_repo_path)?;
    if let Ok(site) = taac_core::yaml::from_str::<SiteFile>(&content) {
        for trip in &site.trips {
            let trip_key = join(parent(key), &trip.path);
            let trip_repo_path = join_repo(site_prefix, &trip_key);
            load_git_dir(repo_root, site_prefix, &trip_repo_path, rev, &mut files)?;
        }
    }
    files.insert(key.to_owned(), content);
    Ok(files)
}

fn load_git_dir(
    repo_root: &Path,
    site_prefix: &str,
    dir_repo_path: &str,
    rev: Option<&str>,
    files: &mut Files,
) -> Result<()> {
    let listed = match rev {
        None => git_stdout(repo_root, &["ls-files", "--cached", "--", dir_repo_path])?,
        Some(r) => git_stdout(
            repo_root,
            &["ls-tree", "-r", "--name-only", r, "--", dir_repo_path],
        )?,
    };
    for repo_path in listed.lines().filter(|l| !l.is_empty()) {
        let Some(rel_key) = strip_prefix(repo_path, site_prefix) else {
            continue;
        };
        if !wanted_file(rel_key) {
            continue;
        }
        if let Ok(content) = git_show(repo_root, rev, repo_path) {
            files.insert(rel_key.to_owned(), content);
        }
    }
    Ok(())
}

fn git_repo_root(dir: &Path) -> Result<PathBuf> {
    let out = git_stdout(dir, &["rev-parse", "--show-toplevel"])
        .context("`--staged` must be run inside a git repository")?;
    Ok(PathBuf::from(out.trim()))
}

fn git_show(repo_root: &Path, rev: Option<&str>, repo_path: &str) -> Result<String> {
    let spec = match rev {
        None => format!(":{repo_path}"),
        Some(r) => format!("{r}:{repo_path}"),
    };
    git_stdout(repo_root, &["show", &spec])
}

fn git_stdout(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .with_context(|| format!("running `git {}`", args.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("`git {}` failed: {}", args.join(" "), stderr.trim());
    }
    String::from_utf8(output.stdout).context("decoding git output as UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_site(trip_yaml: &str) -> Site {
        let mut files = Files::new();
        files.insert(
            "site.yaml".to_owned(),
            "apiVersion: taac/v1alpha4\nkind: Site\nmetadata:\n  title: Test\ntrips:\n  - path: trip.yaml\n"
                .to_owned(),
        );
        files.insert("trip.yaml".to_owned(), trip_yaml.to_owned());
        taac_core::load(&files, "site.yaml").0.expect("valid site")
    }

    #[test]
    fn diff_legs_detects_time_and_place_geo_changes() {
        let base = r"
apiVersion: taac/v1alpha4
kind: Trip
metadata:
  title: Demo
  timezone: Asia/Tokyo
members:
  - { name: Alex }
places:
  A: { geo: [35.68, 139.76] }
  B: { geo: [35.69, 139.77] }
itinerary:
  - kind: train
    title: Leg 1
    who: [everyone]
    start: '2026-12-19T10:00:00+09:00'
    end: '2026-12-19T10:15:00+09:00'
    places: [A, B]
  - kind: walk
    title: Leg 2
    who: [everyone]
    start: '2026-12-19T10:15:00+09:00'
    end: '2026-12-19T10:25:00+09:00'
    places: [B, A]
";
        let shifted = base.replace("10:00:00", "11:00:00");
        let head_site = load_site(base);
        let staged_site = load_site(&shifted);

        let changed = diff_legs(&staged_site, Some(&head_site));
        assert_eq!(changed.len(), 1);
        assert!(changed.iter().any(|k| k.start.contains("11:00:00")));

        // Changing a place coordinate marks every leg referencing that place.
        let moved_place = base.replace("35.69, 139.77", "35.70, 139.78");
        let moved_site = load_site(&moved_place);
        let changed_geo = diff_legs(&moved_site, Some(&head_site));
        assert_eq!(changed_geo.len(), 2);

        // Identical sites produce no changed legs.
        assert!(diff_legs(&head_site, Some(&head_site)).is_empty());
    }

    #[test]
    fn load_staged_diff_handles_directory_trips_and_ignores_hidden_yaml() {
        let dir = std::env::temp_dir().join(format!("taac-staged-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("trips/demo")).unwrap();
        fs::create_dir_all(dir.join(".trunk")).unwrap();

        let git = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "commit.gpgsign", "false"]);

        fs::write(
            dir.join("site.yaml"),
            "apiVersion: taac/v1alpha4\nkind: Site\nmetadata:\n  title: Test\ntrips:\n  - path: trips/demo\n",
        )
        .unwrap();
        let trip_yaml = r"apiVersion: taac/v1alpha4
kind: Trip
metadata:
  title: Demo
  timezone: Asia/Tokyo
members:
  - { name: Alex }
places:
  A: { geo: [35.68, 139.76] }
  B: { geo: [35.69, 139.77] }
itinerary:
  - kind: train
    title: Leg 1
    who: [everyone]
    start: '2026-12-19T10:00:00+09:00'
    end: '2026-12-19T10:15:00+09:00'
    places: [A, B]
  - kind: walk
    title: Leg 2
    who: [everyone]
    start: '2026-12-19T10:15:00+09:00'
    end: '2026-12-19T10:25:00+09:00'
    places: [B, A]
";
        fs::write(dir.join("trips/demo/trip.yaml"), trip_yaml).unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);

        // Staging an unrelated hidden YAML file (.trunk/trunk.yaml) must be a no-op.
        fs::write(dir.join(".trunk/trunk.yaml"), "version: 0.1\n").unwrap();
        git(&["add", ".trunk/trunk.yaml"]);
        assert!(matches!(
            load_staged_diff(&dir.join("site.yaml")).unwrap(),
            StagedCheck::NoChanges
        ));

        // Staging a change to one leg must detect only that single leg against HEAD.
        fs::write(
            dir.join("trips/demo/trip.yaml"),
            trip_yaml.replace("10:00:00", "11:00:00"),
        )
        .unwrap();
        git(&["add", "trips/demo/trip.yaml"]);
        match load_staged_diff(&dir.join("site.yaml")).unwrap() {
            StagedCheck::Changed { changed_legs, .. } => assert_eq!(changed_legs.len(), 1),
            StagedCheck::NoChanges => panic!("expected 1 changed leg"),
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
