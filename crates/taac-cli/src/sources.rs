//! Where `taac build --reveal` finds secret values: the site's `secrets`
//! sources in order, then `.env`, `secrets.yaml` and the environment.

use std::collections::HashMap;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use taac_core::kdbx;
use taac_core::loader::Site;
use taac_core::model::{SecretProvider, SecretSource};
use taac_core::secrets::{SecretStore, collect_secret_refs};

use crate::secret_cmd::prompt_masked;

/// One place values come from.
trait Source {
    /// Adds what it has of `names` to `store`.
    fn load(&self, names: &[String], store: &mut SecretStore) -> Result<()>;
}

struct File(PathBuf);
struct Dir(PathBuf);
struct Env(String);
struct Exec(Vec<String>);

impl Source for File {
    fn load(&self, _: &[String], store: &mut SecretStore) -> Result<()> {
        let content =
            fs::read_to_string(&self.0).with_context(|| format!("reading {}", self.0.display()))?;
        parse_map(
            &content,
            self.0.extension().is_some_and(|e| e == "env"),
            store,
        );
        Ok(())
    }
}

impl Source for Dir {
    fn load(&self, names: &[String], store: &mut SecretStore) -> Result<()> {
        for name in names {
            if let Ok(value) = fs::read_to_string(self.0.join(name)) {
                store.insert(name, value.trim_end_matches(['\r', '\n']));
            }
        }
        Ok(())
    }
}

impl Source for Env {
    fn load(&self, names: &[String], store: &mut SecretStore) -> Result<()> {
        for name in names {
            if let Ok(value) = std::env::var(format!("{}{name}", self.0)) {
                store.insert(name, value);
            }
        }
        Ok(())
    }
}

impl Source for Exec {
    fn load(&self, names: &[String], store: &mut SecretStore) -> Result<()> {
        let [program, args @ ..] = self.0.as_slice() else {
            bail!("`exec` needs a command");
        };
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("running {program}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            // A command that doesn't read its input is fine too.
            let _ = stdin.write_all(format!("{}\n", names.join("\n")).as_bytes());
        }
        let output = child.wait_with_output()?;
        if !output.status.success() {
            bail!("{program} exited with {}", output.status);
        }
        parse_map(&String::from_utf8_lossy(&output.stdout), false, store);
        Ok(())
    }
}

/// `NAME: value` as YAML or JSON, or `NAME=value` lines.
fn parse_map(content: &str, dotenv: bool, store: &mut SecretStore) {
    let mut parsed = SecretStore::default();
    if dotenv || parsed.extend_from_yaml(content).is_err() {
        parsed = SecretStore::default();
        parsed.extend_from_dotenv(content);
    }
    store.fill_from(parsed);
}

fn provider(provider: &SecretProvider, root: &Path) -> Option<Box<dyn Source>> {
    let local = |p: &str| root.join(p);
    if let Some(file) = &provider.file {
        return Some(Box::new(File(local(file))));
    }
    if let Some(dir) = &provider.dir {
        return Some(Box::new(Dir(local(dir))));
    }
    if let Some(prefix) = &provider.env {
        return Some(Box::new(Env(prefix.clone())));
    }
    (!provider.exec.is_empty()).then(|| Box::new(Exec(provider.exec.clone())) as Box<dyn Source>)
}

/// Every value `site` names, from its sources in order and then the local
/// files and environment. A source that isn't available here (a path only
/// the server has, a vault without its password) is skipped with a note.
pub fn reveal(site: &Site, input: &Path, password_env: Option<&str>) -> SecretStore {
    let mut names: Vec<String> = site
        .trips
        .iter()
        .flat_map(collect_secret_refs)
        .map(|r| r.secret)
        .collect();
    names.sort();
    names.dedup();
    reveal_names(site, input, password_env, &names)
}

/// `names` alone, such as a plugin's API key, from the site's sources in
/// order, asking for a vault's password only when the server sources and
/// local files don't have them all.
#[cfg(feature = "plugins")]
pub fn named(
    site: &Site,
    input: &Path,
    password_env: Option<&str>,
    names: &[String],
) -> SecretStore {
    let store = besides_vaults(site, input, names);
    if names.iter().all(|n| store.contains(n)) || !site.secrets.iter().any(|s| s.kdbx.is_some()) {
        return store;
    }
    reveal_names(site, input, password_env, names)
}

fn reveal_names(
    site: &Site,
    input: &Path,
    password_env: Option<&str>,
    names: &[String],
) -> SecretStore {
    let root = crate::secret_cmd::input_root(input);
    let mut store = SecretStore::default();
    // Passwords that opened vaults keep for other vaults.
    let mut linked: HashMap<String, String> = HashMap::new();
    for source in &site.secrets {
        let mut found = SecretStore::default();
        let result = match (&source.kdbx, &source.server) {
            (Some(path), _) => open_vault(
                source,
                &root.join(path),
                password_env,
                &mut linked,
                &mut found,
            ),
            (None, Some(server)) => match provider(server, &root) {
                Some(source) => source.load(names, &mut found),
                None => Ok(()),
            },
            (None, None) => Ok(()),
        };
        match result {
            Ok(()) => store.fill_from(found),
            Err(err) => eprintln!("note: skipping secret source `{}`: {err:#}", source.id),
        }
    }
    store.fill_from(local(input));
    store
}

fn open_vault(
    source: &SecretSource,
    path: &Path,
    password_env: Option<&str>,
    linked: &mut HashMap<String, String>,
    store: &mut SecretStore,
) -> Result<()> {
    if !path.is_file() {
        bail!("{} isn't here", path.display());
    }
    let password = match linked.get(&source.id) {
        Some(password) => password.clone(),
        None => match password_env {
            Some(var) => std::env::var(var).with_context(|| format!("`{var}` isn't set"))?,
            None if io::stdin().is_terminal() => prompt_masked(&format!(
                "Password for vault `{}` (empty to skip): ",
                source.id
            ))?,
            None => bail!("no password: run in a terminal or pass --vault-password-env"),
        },
    };
    if password.is_empty() {
        bail!("no password given");
    }
    let db = kdbx::open_file(path, &password).map_err(anyhow::Error::msg)?;
    for entry in kdbx::list_entries(&db) {
        if let (Some(id), Some(value)) = (
            entry.title.strip_prefix(kdbx::VAULT_LINK_PREFIX),
            entry.value,
        ) {
            linked.entry(id.to_owned()).or_insert(value);
        }
    }
    kdbx::extend_secret_store(store, &db);
    Ok(())
}

/// What the site's `server` sources and the local files and environment
/// have of `names`, without opening any vault.
pub fn besides_vaults(site: &Site, input: &Path, names: &[String]) -> SecretStore {
    let root = crate::secret_cmd::input_root(input);
    let mut store = SecretStore::default();
    for server in site.secrets.iter().filter_map(|s| s.server.as_ref()) {
        let mut found = SecretStore::default();
        if let Some(source) = provider(server, &root)
            && source.load(names, &mut found).is_ok()
        {
            store.fill_from(found);
        }
    }
    store.fill_from(local(input));
    store
}

/// `.env` and `secrets.yaml` next to the input and in the working directory,
/// then the process environment, later ones winning.
fn local(path: &Path) -> SecretStore {
    let mut store = SecretStore::default();
    let base = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(Path::new("."))
    };
    for dir in [Path::new("."), base] {
        if let Ok(content) = fs::read_to_string(dir.join(".env")) {
            store.extend_from_dotenv(&content);
        }
        if let Some(Err(err)) = fs::read_to_string(dir.join("secrets.yaml"))
            .ok()
            .map(|content| store.extend_from_yaml(&content))
        {
            eprintln!("warning: {}: {err}", dir.join("secrets.yaml").display());
        }
    }
    for (key, value) in std::env::vars() {
        store.insert(key, value);
    }
    store
}

#[cfg(test)]
mod tests {
    use taac_core::model::Secret;

    use super::*;

    fn get(store: &SecretStore, name: &str) -> Option<String> {
        store
            .get(&Secret {
                secret: name.to_owned(),
            })
            .map(str::to_owned)
    }

    #[test]
    fn reads_files_dirs_and_commands() {
        let dir = std::env::temp_dir().join(format!("taac-sources-{}", std::process::id()));
        fs::create_dir_all(dir.join("mounted")).unwrap();
        fs::write(dir.join("values.yaml"), "PNR: ABC123\n").unwrap();
        fs::write(dir.join("mounted/DOOR"), "4821\n").unwrap();
        let names = ["PNR".to_owned(), "DOOR".to_owned()];

        let mut store = SecretStore::default();
        File(dir.join("values.yaml"))
            .load(&names, &mut store)
            .unwrap();
        Dir(dir.join("mounted")).load(&names, &mut store).unwrap();
        assert_eq!(get(&store, "PNR").as_deref(), Some("ABC123"));
        assert_eq!(get(&store, "DOOR").as_deref(), Some("4821"));

        // The command gets the names on stdin and answers with `.env` lines.
        let mut store = SecretStore::default();
        Exec(vec![
            "sh".into(),
            "-c".into(),
            "while read n; do echo \"$n=v-$n\"; done".into(),
        ])
        .load(&names, &mut store)
        .unwrap();
        assert_eq!(get(&store, "PNR").as_deref(), Some("v-PNR"));
        assert_eq!(get(&store, "DOOR").as_deref(), Some("v-DOOR"));
        fs::remove_dir_all(dir).unwrap();
    }
}
