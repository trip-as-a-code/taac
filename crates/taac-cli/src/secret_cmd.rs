//! `taac secret`: fill and check the site's `KeePass` 4 (`.kdbx`) secret
//! sources without opening `KeePass` by hand.

use std::collections::HashSet;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail};
use clap::Subcommand;
use taac_core::diagnostics::has_errors;
use taac_core::kdbx::{self, Database};
use taac_core::loader::{Site, Trip};
use taac_core::model::SecretSource;
use taac_core::secrets::{SecretUsage, SecretUsageKind, collect_secret_refs};

use crate::files;

const LARGE_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;

#[derive(Subcommand)]
pub enum SecretCommand {
    /// Create a vault's `.kdbx` file, with settings phones open quickly.
    Init {
        #[command(flatten)]
        at: Target,
        /// Overwrite an existing file.
        #[arg(long)]
        force: bool,
    },
    /// Ask for each secret the vault's trips name and it doesn't have yet.
    Fill {
        #[command(flatten)]
        at: Target,
    },
    /// Set one secret's value.
    Set {
        /// The secret's name, as in `secret:` (e.g. `TAP_LISBON`).
        name: String,
        #[command(flatten)]
        at: Target,
        /// Read the value from stdin instead of asking.
        #[arg(long)]
        stdin: bool,
    },
    /// Keep a file (a boarding pass, a voucher) under a secret's name.
    Attach {
        /// The secret's name, as in `secret:` (e.g. `TAP_LISBON`).
        name: String,
        /// The file to keep.
        file: PathBuf,
        #[command(flatten)]
        at: Target,
        /// Its name in the vault; the file's own by default.
        #[arg(long)]
        filename: Option<String>,
    },
    /// Keep another vault's password in this one, so opening this one opens both.
    Link {
        #[command(flatten)]
        at: Target,
        /// The vault whose password to keep.
        #[arg(long)]
        to: String,
        /// Environment variable holding that vault's password.
        #[arg(long)]
        to_password_env: Option<String>,
    },
    /// Check every secret the vault's trips name is somewhere: in it, the
    /// server's sources or the local files; fails when one is nowhere.
    Verify {
        #[command(flatten)]
        at: Target,
    },
    /// List what the vault keeps, values masked.
    List {
        #[command(flatten)]
        at: Target,
        /// Print the values (never share the output).
        #[arg(long)]
        reveal: bool,
    },
}

/// Which vault, of which site, opened how.
#[derive(clap::Args)]
pub struct Target {
    /// `site.yaml`.
    #[arg(long, default_value = "site.yaml")]
    site: PathBuf,
    /// The secret source's `id`; needed when the site has more than one `kdbx` source.
    #[arg(long)]
    vault: Option<String>,
    /// Only this trip (by slug), of those the vault serves.
    #[arg(long)]
    trip: Option<String>,
    /// Environment variable holding the vault's password; asked for otherwise.
    #[arg(long)]
    password_env: Option<String>,
}

pub fn run(action: SecretCommand) -> Result<ExitCode> {
    match action {
        SecretCommand::Init { at, force } => init(&at, force),
        SecretCommand::Fill { at } => fill(&at),
        SecretCommand::Set { name, at, stdin } => set(&at, &name, stdin),
        SecretCommand::Attach {
            name,
            file,
            at,
            filename,
        } => attach(&at, &name, &file, filename.as_deref()),
        SecretCommand::Link {
            at,
            to,
            to_password_env,
        } => link(&at, &to, to_password_env.as_deref()),
        SecretCommand::Verify { at } => verify(&at),
        SecretCommand::List { at, reveal } => list(&at, reveal),
    }
}

/// The directory the site's relative paths resolve against.
pub fn input_root(path: &Path) -> PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// A vault of the site, with what it needs to be opened and filled.
struct Vault {
    site: Site,
    source: SecretSource,
    path: PathBuf,
    trip: Option<String>,
}

impl Vault {
    fn open(at: &Target) -> Result<Self> {
        let (collected, key) = files::collect(&at.site)?;
        let (site, diagnostics) = taac_core::load(&collected, &key);
        for d in diagnostics.iter().filter(|d| d.is_error()) {
            eprintln!("{d}");
        }
        let Some(site) = site.filter(|_| !has_errors(&diagnostics)) else {
            bail!("fix the errors above first");
        };
        let vaults: Vec<&SecretSource> = site.secrets.iter().filter(|s| s.kdbx.is_some()).collect();
        let source = match (&at.vault, vaults.as_slice()) {
            (Some(id), _) => vaults
                .iter()
                .find(|s| &s.id == id)
                .ok_or_else(|| anyhow!("the site has no `kdbx` secret source `{id}`"))?,
            (None, [only]) => only,
            (None, []) => bail!("the site has no `kdbx` secret source: add one under `secrets:`"),
            (None, _) => bail!(
                "pass `--vault`, one of: {}",
                vaults
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        let source = (*source).clone();
        let path = input_root(&at.site).join(source.kdbx.as_deref().unwrap_or_default());
        if let Some(slug) = &at.trip
            && !site
                .trips
                .iter()
                .any(|t| &t.slug == slug && source.serves(&t.listed))
        {
            bail!("vault `{}` doesn't serve a trip `{slug}`", source.id);
        }
        Ok(Self {
            site,
            source,
            path,
            trip: at.trip.clone(),
        })
    }

    fn label(&self) -> String {
        format!("vault `{}`", self.source.id)
    }

    /// The trips it serves, or the one asked for.
    fn trips(&self) -> impl Iterator<Item = &Trip> {
        self.site.trips.iter().filter(|t| {
            self.source.serves(&t.listed) && self.trip.as_ref().is_none_or(|s| s == &t.slug)
        })
    }

    /// What its trips name that belongs here: everything, or, for a vault
    /// with `owners`, what one of them is part of.
    fn usages(&self) -> Vec<(&Trip, SecretUsage)> {
        self.trips()
            .flat_map(|trip| {
                let owners: Vec<&str> = trip
                    .members
                    .iter()
                    .filter(|m| {
                        self.source
                            .owners
                            .iter()
                            .any(|o| o.eq_ignore_ascii_case(&m.name))
                    })
                    .map(|m| m.id.as_str())
                    .collect();
                collect_secret_refs(trip)
                    .into_iter()
                    .filter(move |u| {
                        self.source.owners.is_empty()
                            || u.members.iter().any(|m| owners.contains(&m.as_str()))
                    })
                    .map(move |u| (trip, u))
            })
            .collect()
    }

    fn password(&self, env: Option<&str>, confirm: bool) -> Result<String> {
        read_password(&format!("Password for {}: ", self.label()), env, confirm)
    }

    fn load(&self, password: &str) -> Result<Database> {
        kdbx::open_file(&self.path, password).map_err(|e| anyhow!(e))
    }

    fn save(&self, db: &Database, password: &str) -> Result<()> {
        kdbx::save_file(db, &self.path, password).map_err(|e| anyhow!(e))
    }
}

pub fn prompt_masked(prompt: &str) -> Result<String> {
    if !io::stdin().is_terminal() {
        eprint!("{prompt}");
        io::stderr().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    inquire::Password::new(prompt.trim_end_matches([':', ' ']))
        .with_display_mode(inquire::PasswordDisplayMode::Masked)
        .without_confirmation()
        .prompt()
        .map_err(Into::into)
}

fn read_password(prompt: &str, env_var: Option<&str>, confirm: bool) -> Result<String> {
    if let Some(var) = env_var {
        let value = std::env::var(var).with_context(|| format!("`{var}` isn't set"))?;
        if value.is_empty() {
            bail!("`{var}` is empty");
        }
        return Ok(value);
    }
    let password = prompt_masked(prompt).context("reading the password")?;
    if password.is_empty() {
        bail!("the password can't be empty");
    }
    if confirm && password != prompt_masked("Again: ").context("reading the password")? {
        bail!("the passwords don't match");
    }
    Ok(password)
}

fn init(at: &Target, force: bool) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    if vault.path.exists() && !force {
        bail!(
            "{} already exists (`--force` overwrites it)",
            vault.path.display()
        );
    }
    let password = vault.password(at.password_env.as_deref(), true)?;
    if let Some(dir) = vault.path.parent() {
        fs::create_dir_all(dir)?;
    }
    vault.save(&kdbx::new_database(), &password)?;
    eprintln!("created {} at {}", vault.label(), vault.path.display());
    Ok(ExitCode::SUCCESS)
}

fn set(at: &Target, name: &str, from_stdin: bool) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let password = vault.password(at.password_env.as_deref(), false)?;
    let mut db = vault.load(&password)?;
    let value = if from_stdin {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        buf.trim_end_matches(['\r', '\n']).to_owned()
    } else {
        prompt_masked(&format!("{name}: "))?
    };
    kdbx::set_value(&mut db, name, &value);
    vault.save(&db, &password)?;
    eprintln!("saved {name} in {}", vault.label());
    Ok(ExitCode::SUCCESS)
}

fn attach(at: &Target, name: &str, file: &Path, filename: Option<&str>) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let bytes = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    if bytes.len() > LARGE_ATTACHMENT_BYTES {
        eprintln!(
            "note: {} is {} MiB, and every phone that opens the vault downloads and keeps it",
            file.display(),
            bytes.len() / (1024 * 1024)
        );
    }
    let filename = match filename {
        Some(f) => f.to_owned(),
        None => file
            .file_name()
            .with_context(|| format!("{} has no file name", file.display()))?
            .to_string_lossy()
            .into_owned(),
    };
    let password = vault.password(at.password_env.as_deref(), false)?;
    let mut db = vault.load(&password)?;
    kdbx::attach_file(&mut db, name, &filename, bytes);
    vault.save(&db, &password)?;
    eprintln!("kept {filename} under {name} in {}", vault.label());
    Ok(ExitCode::SUCCESS)
}

fn link(at: &Target, to: &str, to_password_env: Option<&str>) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let other = Vault::open(&Target {
        site: at.site.clone(),
        vault: Some(to.to_owned()),
        trip: None,
        password_env: None,
    })?;
    let password = vault.password(at.password_env.as_deref(), false)?;
    let other_password = other.password(to_password_env, false)?;
    // Only a password that opens it is worth keeping.
    other.load(&other_password)?;
    let mut db = vault.load(&password)?;
    kdbx::set_vault_link(&mut db, to, &other_password);
    vault.save(&db, &password)?;
    eprintln!("opening {} now opens {} too", vault.label(), other.label());
    Ok(ExitCode::SUCCESS)
}

fn fill(at: &Target) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let password = vault.password(at.password_env.as_deref(), false)?;
    let mut db = vault.load(&password)?;
    let mut seen = HashSet::new();
    let mut added = 0usize;
    for (_, usage) in vault.usages() {
        if !seen.insert((usage.secret.clone(), usage.kind.clone())) {
            continue;
        }
        let at = format!("{} · {}", usage.item_title, usage.context);
        match &usage.kind {
            SecretUsageKind::Value => {
                if kdbx::get_value(&db, &usage.secret).is_some() {
                    continue;
                }
                let value = prompt_masked(&format!("{} ({at}, empty to skip): ", usage.secret))?;
                if !value.is_empty() {
                    kdbx::set_value(&mut db, &usage.secret, &value);
                    added += 1;
                }
            }
            SecretUsageKind::Files(file) => {
                if has_files(&db, &usage.secret, file.as_deref()) {
                    continue;
                }
                let wanted = file.as_deref().unwrap_or("a file");
                eprint!(
                    "{} / {wanted} ({at}): path, or empty to skip: ",
                    usage.secret
                );
                io::stderr().flush()?;
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                let path = Path::new(line.trim());
                if !line.trim().is_empty() {
                    let bytes =
                        fs::read(path).with_context(|| format!("reading {}", path.display()))?;
                    let name = match file {
                        Some(f) => f.clone(),
                        None => path
                            .file_name()
                            .map_or_default(|n| n.to_string_lossy().into_owned()),
                    };
                    kdbx::attach_file(&mut db, &usage.secret, &name, bytes);
                    added += 1;
                }
            }
        }
    }
    if added > 0 {
        vault.save(&db, &password)?;
        eprintln!("saved {added} in {}", vault.label());
    } else {
        eprintln!("{} already has everything its trips name", vault.label());
    }
    Ok(ExitCode::SUCCESS)
}

fn has_files(db: &Database, name: &str, file: Option<&str>) -> bool {
    match file {
        Some(file) => kdbx::get_attachment(db, name, file).is_some(),
        None => kdbx::find_entry_id(db, name)
            .and_then(|id| db.entry(id))
            .is_some_and(|e| e.attachments().next().is_some()),
    }
}

fn verify(at: &Target) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let password = vault.password(at.password_env.as_deref(), false)?;
    let db = vault.load(&password)?;
    let usages = vault.usages();
    let wanted: Vec<String> = usages.iter().map(|(_, u)| u.secret.clone()).collect();
    // A value the server or the local files have is there too; files only come from vaults.
    let elsewhere = crate::sources::besides_vaults(&vault.site, &at.site, &wanted);
    let mut missing = 0usize;
    let mut named = HashSet::new();
    for (trip, usage) in usages {
        named.insert(usage.secret.clone());
        let found = match &usage.kind {
            SecretUsageKind::Value => {
                kdbx::get_value(&db, &usage.secret).is_some() || elsewhere.contains(&usage.secret)
            }
            SecretUsageKind::Files(file) => has_files(&db, &usage.secret, file.as_deref()),
        };
        if !found {
            let what = match &usage.kind {
                SecretUsageKind::Value => String::new(),
                SecretUsageKind::Files(file) => {
                    format!(" / {}", file.as_deref().unwrap_or("files"))
                }
            };
            eprintln!(
                "missing: {}{what} ({}: {} · {})",
                usage.secret, trip.slug, usage.item_title, usage.context
            );
            missing += 1;
        }
    }
    for entry in kdbx::list_entries(&db) {
        if !entry.title.starts_with(kdbx::VAULT_LINK_PREFIX) && !named.contains(&entry.title) {
            eprintln!("unused: {} (no trip names it)", entry.title);
        }
    }
    if missing > 0 {
        eprintln!("{missing} missing from {}", vault.label());
        return Ok(ExitCode::FAILURE);
    }
    eprintln!("{} has everything its trips name", vault.label());
    Ok(ExitCode::SUCCESS)
}

fn list(at: &Target, reveal: bool) -> Result<ExitCode> {
    let vault = Vault::open(at)?;
    let password = vault.password(at.password_env.as_deref(), false)?;
    let db = vault.load(&password)?;
    let entries = kdbx::list_entries(&db);
    if entries.is_empty() {
        eprintln!("{} is empty", vault.label());
    }
    for entry in entries {
        let value = match (&entry.value, reveal) {
            (Some(v), true) => format!(" = {v}"),
            (Some(_), false) => " = ••••••".to_owned(),
            (None, _) => String::new(),
        };
        println!("{}{value}", entry.title);
        for (name, size) in &entry.attachments {
            println!("  file {name} ({size} bytes)");
        }
    }
    Ok(ExitCode::SUCCESS)
}
