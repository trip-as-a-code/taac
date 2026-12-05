//! Confidential values. Trips only ever name a secret; the value comes from
//! one of the site's `secrets` sources, or from `.env`, `secrets.yaml` and the
//! environment, and only reaches a build run with `--reveal`.

use std::collections::HashMap;

use crate::loader::Trip;
use crate::model::{Booking, Secret, SecretAttachment};

#[derive(Debug, Clone, Default)]
pub struct SecretStore(HashMap<String, String>);

impl SecretStore {
    pub fn get(&self, secret: &Secret) -> Option<&str> {
        self.0.get(&secret.secret).map(String::as_str)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.0.insert(name.into(), value.into());
    }

    /// Adds what `other` has and this store doesn't: sources are read in
    /// order, and the first to have a value wins.
    pub fn fill_from(&mut self, other: Self) {
        for (name, value) in other.0 {
            self.0.entry(name).or_insert(value);
        }
    }

    /// `KEY=value` lines; `#` comments, `export ` prefixes and quotes allowed.
    pub fn extend_from_dotenv(&mut self, content: &str) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim();
                let value = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                    .unwrap_or(value);
                self.insert(key.trim(), value);
            }
        }
    }

    /// A flat `KEY: value` YAML (or JSON) map.
    pub fn extend_from_yaml(&mut self, content: &str) -> Result<(), String> {
        let map: HashMap<String, String> =
            serde_saphyr::from_str(content).map_err(|e| e.to_string())?;
        self.0.extend(map);
        Ok(())
    }
}

/// Renders a secret for an artifact: its value when revealing, else a mask.
pub fn render(secret: &Secret, reveal: Option<&SecretStore>) -> String {
    match reveal.and_then(|store| store.get(secret)) {
        Some(value) => value.to_owned(),
        None => "••••••".to_owned(),
    }
}

/// A value, or files kept under the name (all of them, or the one named).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SecretUsageKind {
    Value,
    Files(Option<String>),
}

/// One place a trip names a secret, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretUsage {
    pub secret: String,
    pub kind: SecretUsageKind,
    pub item_title: String,
    pub context: String,
    /// Member ids of the plan, reservation or idea it belongs to.
    pub members: Vec<String>,
}

/// Every secret a trip names, in plans, their reservations, contacts and ideas.
pub fn collect_secret_refs(trip: &Trip) -> Vec<SecretUsage> {
    let mut out = Vec::new();
    let owned = |ids: Vec<&str>| ids.into_iter().map(str::to_owned).collect::<Vec<_>>();
    for item in &trip.itinerary {
        let members = owned(trip.participants(item));
        if item.bookings.is_empty() {
            if let Some(booking) = &item.booking {
                booking_refs(&mut out, booking, &item.title, "booking", &members);
            }
        } else {
            for (i, reservation) in item.bookings.iter().enumerate() {
                let members = owned(trip.who(reservation.who.as_deref()));
                let at = format!("bookings[{i}]");
                booking_refs(&mut out, &reservation.booking(), &item.title, &at, &members);
            }
        }
        for contact in &item.contacts {
            for (secret, what) in [(&contact.phone, "phone"), (&contact.email, "email")] {
                if let Some(secret) = secret {
                    out.push(value(
                        secret,
                        &item.title,
                        &format!("contact {} ({what})", contact.name),
                        &members,
                    ));
                }
            }
        }
    }
    for idea in &trip.ideas {
        if let Some(booking) = &idea.booking {
            let members = owned(trip.who(idea.who.as_deref()));
            booking_refs(&mut out, booking, &idea.title, "booking", &members);
        }
    }
    out
}

fn value(secret: &Secret, title: &str, context: &str, members: &[String]) -> SecretUsage {
    SecretUsage {
        secret: secret.secret.clone(),
        kind: SecretUsageKind::Value,
        item_title: title.to_owned(),
        context: context.to_owned(),
        members: members.to_vec(),
    }
}

fn files(
    attachment: &SecretAttachment,
    title: &str,
    context: &str,
    members: &[String],
) -> SecretUsage {
    SecretUsage {
        secret: attachment.secret.clone(),
        kind: SecretUsageKind::Files(attachment.file.clone()),
        item_title: title.to_owned(),
        context: context.to_owned(),
        members: members.to_vec(),
    }
}

fn booking_refs(
    out: &mut Vec<SecretUsage>,
    b: &Booking,
    title: &str,
    at: &str,
    members: &[String],
) {
    if let Some(reference) = &b.reference {
        out.push(value(reference, title, &format!("{at}.reference"), members));
    }
    for (label, secret) in &b.codes {
        out.push(value(
            secret,
            title,
            &format!("{at}.codes.{label}"),
            members,
        ));
    }
    for attachment in &b.attachments {
        out.push(files(
            attachment,
            title,
            &format!("{at}.attachments"),
            members,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::{Files, load_standalone_trip};

    fn named(name: &str) -> Secret {
        Secret {
            secret: name.to_owned(),
        }
    }

    #[test]
    fn parses_dotenv() {
        let mut store = SecretStore::default();
        store.extend_from_dotenv("# c\nexport A=\"x y\"\nB='z'\nC=plain\n");
        let get = |n: &str| store.get(&named(n)).map(str::to_owned);
        assert_eq!(get("A").as_deref(), Some("x y"));
        assert_eq!(get("B").as_deref(), Some("z"));
        assert_eq!(get("C").as_deref(), Some("plain"));
    }

    #[test]
    fn first_source_wins() {
        let mut store = SecretStore::default();
        store.insert("PNR", "from the vault");
        let mut later = SecretStore::default();
        later.insert("PNR", "from .env");
        later.insert("DOOR", "4821");
        store.fill_from(later);
        assert_eq!(store.get(&named("PNR")), Some("from the vault"));
        assert_eq!(store.get(&named("DOOR")), Some("4821"));
    }

    #[test]
    fn masks_without_store() {
        assert_eq!(render(&named("PNR"), None), "••••••");
    }

    #[test]
    fn collects_each_secret_with_its_people() {
        let trip = "apiVersion: taac/v1alpha4
kind: Trip
metadata: { title: T, timezone: Asia/Tokyo }
members: [{ name: A }, { name: B }]
spending: [{ who: [everyone], amount: 0, currency: EUR }]
itinerary:
  - title: flight
    kind: flight
    start: 2027-01-01T10:00:00+09:00
    end: 2027-01-01T11:00:00+09:00
    who: [a]
    booking: { status: booked, reference: { secret: PNR }, codes: { PIN: { secret: PIN } },
      attachments: [{ secret: PNR, file: pass.pdf }] }
    contacts: [{ name: Desk, phone: { secret: DESK } }]
ideas:
  - { title: museum, who: [b], booking: { status: required, reference: { secret: MUSEUM } } }
";
        let files: Files = [("trip.yaml".to_owned(), trip.to_owned())].into();
        let (site, diagnostics) = load_standalone_trip(&files, "trip.yaml");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let refs = collect_secret_refs(&site.unwrap().trips[0]);
        let seen: Vec<(&str, &SecretUsageKind, &[String])> = refs
            .iter()
            .map(|r| (r.secret.as_str(), &r.kind, r.members.as_slice()))
            .collect();
        let a = ["a".to_owned()];
        let b = ["b".to_owned()];
        assert_eq!(
            seen,
            [
                ("PNR", &SecretUsageKind::Value, &a[..]),
                ("PIN", &SecretUsageKind::Value, &a[..]),
                (
                    "PNR",
                    &SecretUsageKind::Files(Some("pass.pdf".to_owned())),
                    &a[..]
                ),
                ("DESK", &SecretUsageKind::Value, &a[..]),
                ("MUSEUM", &SecretUsageKind::Value, &b[..]),
            ]
        );
    }

    #[test]
    fn collects_multi_booking_secrets_per_reservation_without_leaking_summary() {
        let trip = "
apiVersion: taac/v1alpha4
kind: Trip
metadata: { title: t, timezone: Asia/Tokyo }
members:
  - { name: a }
  - { name: b }
itinerary:
  - title: shared flight
    kind: flight
    start: 2027-01-01T10:00:00+09:00
    end: 2027-01-01T11:00:00+09:00
    who: [everyone]
    bookings:
      - { who: [a], status: booked, reference: { secret: A_PNR } }
      - { who: [b], status: booked, reference: { secret: B_PNR } }
";
        let files: Files = [("trip.yaml".to_owned(), trip.to_owned())].into();
        let (site, diagnostics) = load_standalone_trip(&files, "trip.yaml");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let refs = collect_secret_refs(&site.unwrap().trips[0]);
        let seen: Vec<(&str, &str, &[String])> = refs
            .iter()
            .map(|r| (r.secret.as_str(), r.context.as_str(), r.members.as_slice()))
            .collect();
        let a = ["a".to_owned()];
        let b = ["b".to_owned()];
        assert_eq!(
            seen,
            [
                ("A_PNR", "bookings[0].reference", &a[..]),
                ("B_PNR", "bookings[1].reference", &b[..]),
            ]
        );
    }
}
