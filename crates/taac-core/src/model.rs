//! The `taac/v1alpha4` document model. Every type here is both the serde
//! representation of the YAML and the source of the published JSON Schema.

use indexmap::IndexMap;
use jiff::civil::Date;
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::datetime::OffsetDateTime;

pub const API_VERSION: &str = "taac/v1alpha4";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub enum ApiVersion {
    #[serde(rename = "taac/v1alpha4")]
    V1Alpha4,
}

/// One YAML file of a trip. Nothing in it needs an id: people, groups and
/// blockers are referred to by name or title, places by their key (which is
/// their name). A trip is a single `kind: Trip` file, or a
/// directory holding one `kind: Trip` file plus any number of `kind: TripPart`
/// files whose bases, places, itinerary, ideas, tasks, passes and packing are merged
/// into it.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(title = "taac Trip")]
pub struct TripFile {
    pub api_version: ApiVersion,
    pub kind: TripKind,
    /// Required on `kind: Trip`, forbidden on `kind: TripPart`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<TripMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<CurrencyConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
    /// Named subsets of members travelling together (tracks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Where people are, day by day, whether or not anything is planned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<Base>,
    /// Reusable places by name; plans, bases and ideas refer to them by it.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub places: IndexMap<String, Place>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub itinerary: Vec<Item>,
    /// Unscheduled things to pick from on the spot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ideas: Vec<Idea>,
    /// Alternatives for one need, of which only some get done: two places for
    /// one dinner, a hike on one of two days. Ideas name the choice they are
    /// an alternative for; a plan that names one settles it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// Time someone is unavailable (work, a call): whole days or a window.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<Blocker>,
    /// What has to get done before, during or after the trip: a visa, a
    /// pass to pick up, expenses to file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// Tickets, passes and rentals for getting around an area for a while.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Pass>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packing: Vec<PackingCategory>,
    /// Money set aside for what can't be planned item by item, bought on the
    /// spot: groceries, souvenirs, snacks. Everyone needs one, `amount: 0`
    /// when they plan to spend nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spending: Vec<Spending>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub enum TripKind {
    Trip,
    TripPart,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TripMetadata {
    /// Also names the trip in its URL: lowercase, words joined by dashes
    /// (`Lisbon Long Weekend` → `lisbon-long-weekend`), so renaming the trip
    /// moves it.
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// BCP 47 language of the trip's own text (titles, notes), e.g. `en`, `ru`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// IANA time zone of the destination, e.g. `Asia/Tokyo`.
    pub timezone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<Cover>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Where the trip starts and ends (a place, ideally an area: a city):
    /// the days before the first stay and after the last one are spent
    /// there. A member's own `home` wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cover {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// Hue (0–360) of the generated cover gradient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 360))]
    pub hue: Option<u16>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurrencyConfig {
    /// ISO 4217 code totals and settlements default to. Viewers can switch
    /// the website to another currency; conversion uses live ECB rates.
    #[schemars(regex(pattern = r"^[A-Z]{3}$"))]
    pub base: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Member {
    /// Derived from the name; used in URLs and feeds.
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    /// How everyone else refers to this person (`who`, `paidBy`, groups).
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// GitHub username: signing in with it is being this member, and their
    /// GitHub picture stands for them. Defaults to the username of a
    /// `https://github.com/<username>` link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$"))]
    pub github: Option<String>,
    /// What they may do on the site once signed in. Either way they are a
    /// person of the trip: in plans, groups, costs.
    #[serde(default)]
    pub role: Role,
    /// ISO 4217 code of the money this person pays with; defaults to the
    /// trip's base currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Z]{3}$"))]
    pub currency: Option<String>,
    /// Where this person's trip starts and ends, if not the trip's `home`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Sees the trip, ticks the packing list, comments, makes and revokes
    /// view-only links.
    #[default]
    Member,
    /// Sees the trip and comments.
    Viewer,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Group {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    /// Usable in `who` and `paidBy` like a person's name. Without one the
    /// group still ties its members together (sections, the people lens),
    /// shown by their names; refer to it by listing them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Member names.
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Place {
    /// Only for places written inline in a plan; under `places:` the key is
    /// the name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// `[latitude, longitude]`, WGS 84.
    pub geo: [f64; 2],
    /// The name exactly as map data lists it (`伊豆長岡`), when the key reads
    /// differently: `taac place check` compares it against map data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed_as: Option<String>,
    /// Free-form; well-known values get dedicated icons: airport, station,
    /// stop, port, hotel, ryokan, temple, shrine, garden, nature, museum,
    /// shopping, food, historic, attraction, viewpoint, onsen. Trains, buses,
    /// ferries and flights run between `station`, `stop`, `port` and
    /// `airport` places only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A picture of the place: any `https://` image URL. The server fetches
    /// and resizes it, so browsers never load it from its host; the larger
    /// the original, the sharper it opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://\S+$"))]
    pub photo: Option<String>,
    /// Makes the place an area (a city, a valley) of this many metres around
    /// `geo`: bases, passes and ideas' `area` need one. Without it the place
    /// is a single spot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub radius: Option<u32>,
}

/// Where an entry is written: a trip file (relative to the site file's
/// directory) and its 1-based line, for links back to the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub file: String,
    pub line: u64,
}

/// A stretch of days spent in one area, by everyone or some of the members.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Base {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    #[serde(skip)]
    #[schemars(skip)]
    pub source: Option<Source>,
    pub title: String,
    /// Name of an area in `places`.
    pub place: String,
    /// First night here.
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    /// Last night here (inclusive).
    #[schemars(with = "String", extend("format" = "date"))]
    pub to: Date,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// A proposal: anything that could become a plan (an activity, a hotel or a
/// flight option, a restaurant to reserve). It has a plan's shape, so
/// choosing it means moving it to the itinerary. A date is optional: without
/// one it is suggested on free days nearby; with one it shows on that day as
/// proposed. It is never booked or paid; that makes it a plan.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Idea {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    #[serde(skip)]
    #[schemars(skip)]
    pub source: Option<Source>,
    pub title: String,
    #[serde(default = "default_idea_kind")]
    pub kind: ItemKind,
    /// When it would happen, if that is known: like a plan's `start`/`end`,
    /// or `date` with an optional `part`. All optional, for any kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub start: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub end: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub date: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<DayPart>,
    /// The choice (in `choices`) this is one of the alternatives for: they are
    /// compared side by side, and only the cheapest ones the choice picks
    /// count as possible spend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// Name of the area (in `places`) the idea belongs to; days spent in a base
    /// on that area surface it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PlaceRef>,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<IdeaDuration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<Transport>,
    /// How to book it if chosen: `required`, with a `deadline`; leave it out
    /// when there is nothing to book. `booked` makes it a plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub booking: Option<Booking>,
    /// What it would cost, usually `estimate: true`: possible spend only,
    /// nobody has paid. Booking and paying make it a plan in the itinerary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

fn default_idea_kind() -> ItemKind {
    ItemKind::Activity
}

impl Idea {
    /// The day it is proposed for, if any.
    pub fn day(&self) -> Option<Date> {
        self.start.map(OffsetDateTime::date).or(self.date)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Must,
    #[default]
    Maybe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum IdeaDuration {
    Hour,
    HalfDay,
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DayPart {
    Morning,
    Afternoon,
    Evening,
}

impl DayPart {
    /// Representative wall-clock minute, for ordering within a day.
    pub fn minute(self) -> u32 {
        match self {
            Self::Morning => 9 * 60,
            Self::Afternoon => 14 * 60,
            Self::Evening => 19 * 60,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
            Self::Evening => "evening",
        }
    }
}

/// Unavailable time, repeating over one or more date periods.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Blocker {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    /// Plans name it in `overrides`.
    pub title: String,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// Inclusive date ranges, in the blocker's time zone.
    pub periods: Vec<Period>,
    /// Weekdays it applies on; omitted means every day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<Weekday>,
    /// A daily window; omitted blocks whole days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeWindow>,
    /// Conflicts are errors rather than warnings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Something to get done, before, during or after the trip; its date says
/// which.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Task {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    pub title: String,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// The trip can't go ahead without it, such as a visa: due by the start at
    /// the latest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// Each of its people does it for themselves (a visa, an account): ticked
    /// per person on the site. Otherwise one tick by anyone of them does it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub each: bool,
    /// Get it done by this date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub due: Option<Date>,
    /// When it got done; omitted means still open, to be ticked on the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub done: Option<Date>,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Period {
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    #[schemars(with = "String", extend("format" = "date"))]
    pub to: Date,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimeWindow {
    /// `HH:MM`.
    #[schemars(regex(pattern = r"^([01][0-9]|2[0-3]):[0-5][0-9]$"))]
    pub start: String,
    /// `HH:MM`; at or before `start` means the next day (`24:00` allowed).
    #[schemars(regex(pattern = r"^(([01][0-9]|2[0-3]):[0-5][0-9]|24:00)$"))]
    pub end: String,
    /// IANA zone the times are in; defaults to the trip's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    pub fn matches(self, day: jiff::civil::Weekday) -> bool {
        use jiff::civil::Weekday as W;
        matches!(
            (self, day),
            (Self::Mon, W::Monday)
                | (Self::Tue, W::Tuesday)
                | (Self::Wed, W::Wednesday)
                | (Self::Thu, W::Thursday)
                | (Self::Fri, W::Friday)
                | (Self::Sat, W::Saturday)
                | (Self::Sun, W::Sunday)
        )
    }
}

/// A place's name from `places`, or a place declared inline.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum PlaceRef {
    Key(String),
    Inline(Place),
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    #[serde(skip)]
    #[schemars(skip)]
    pub source: Option<Source>,
    pub kind: ItemKind,
    /// Optional for `free`: it is then called free time, in the trip's language.
    #[serde(default)]
    pub title: String,
    /// RFC 3339 with the local offset of where it happens. Set this, or
    /// `date` for plans without a fixed time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub start: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub end: Option<OffsetDateTime>,
    /// A day without a time; not for lodging or transport.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub date: Option<Date>,
    /// Rough time of day for a `date`-only item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<DayPart>,
    /// Ordered stops: origin → destination for transport, venues otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PlaceRef>,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<Transport>,
    /// One reservation for the whole plan. Once loaded, plans with
    /// `bookings` get a summary here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub booking: Option<Booking>,
    /// Several reservations for one plan (the same flight booked separately
    /// by different people), each with its own people and costs. Instead of
    /// `booking`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookings: Vec<Reservation>,
    /// What it costs. With `bookings`, costs go in each reservation instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<Contact>,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The choice (in `choices`) this plan settles: its other ideas are not chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// Titles of blockers this plan may run through, e.g. a train with good
    /// Wi-Fi during work hours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<String>,
}

/// A share of a plan with its own booking state and costs: a reservation,
/// or the plan itself when it has a single `booking` (or none).
pub struct Part<'a> {
    /// The reservation's people; `None` is the plan's.
    pub who: Option<&'a [String]>,
    pub booking: Option<Booking>,
    pub costs: &'a [Cost],
}

impl Item {
    /// Its reservations with their people and costs (loading rejects plan
    /// costs next to `bookings`).
    pub fn parts(&self) -> Vec<Part<'_>> {
        if self.bookings.is_empty() {
            return vec![Part {
                who: None,
                booking: self.booking.clone(),
                costs: &self.costs,
            }];
        }
        self.bookings
            .iter()
            .map(|r| Part {
                who: r.who.as_deref(),
                booking: Some(r.booking()),
                costs: &r.costs,
            })
            .collect()
    }

    /// Every confirmation number, with whom it covers when there are
    /// several reservations.
    pub fn references(&self) -> Vec<(Option<&[String]>, &Secret)> {
        if self.bookings.is_empty() {
            return self
                .booking
                .iter()
                .filter_map(|b| b.reference.as_ref().map(|r| (None, r)))
                .collect();
        }
        self.bookings
            .iter()
            .filter_map(|r| r.reference.as_ref().map(|s| (r.who.as_deref(), s)))
            .collect()
    }

    /// The wall-clock day it happens on (in its own offset).
    pub fn day(&self) -> Date {
        self.start
            .map(OffsetDateTime::date)
            .or(self.date)
            .unwrap_or_default()
    }

    /// Orders items within and across days: day, then wall-clock minute.
    pub fn sort_key(&self) -> (Date, u32) {
        let minute = match (self.start, self.part) {
            (Some(start), _) => {
                let t = start.time();
                u32::from(t.hour().cast_unsigned()) * 60 + u32::from(t.minute().cast_unsigned())
            }
            (None, Some(part)) => part.minute(),
            // A day's notes come before its plans.
            (None, None) if self.kind == ItemKind::Note => 0,
            (None, None) => 12 * 60,
        };
        (self.day(), minute)
    }

    /// Both ends when the item has real times.
    pub fn span(&self) -> Option<(OffsetDateTime, OffsetDateTime)> {
        self.start.map(|start| (start, self.end.unwrap_or(start)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Flight,
    Train,
    Bus,
    Ferry,
    Transfer,
    /// On foot between two places.
    Walk,
    /// By bicycle or scooter (`transport.vehicle`), own or rented.
    Ride,
    Lodging,
    Activity,
    Meal,
    /// Anything else done at a time and place: an errand, a stop at an ATM.
    Other,
    /// A note for the whole day, shown above its plans: a `date`, no time,
    /// places or costs.
    Note,
    /// Time left to decide on the spot, somewhere (`places`) or anywhere: its
    /// ideas nearby are suggested in it. Never booked or paid for.
    Free,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flight => "flight",
            Self::Train => "train",
            Self::Bus => "bus",
            Self::Ferry => "ferry",
            Self::Transfer => "transfer",
            Self::Walk => "walk",
            Self::Ride => "ride",
            Self::Lodging => "lodging",
            Self::Activity => "activity",
            Self::Meal => "meal",
            Self::Other => "other",
            Self::Note => "note",
            Self::Free => "free",
        }
    }

    /// A vehicle someone else runs, booked like a stay.
    pub fn is_transport(self) -> bool {
        matches!(
            self,
            Self::Flight | Self::Train | Self::Bus | Self::Ferry | Self::Transfer
        )
    }

    /// Anything that moves people from one place to the next.
    pub fn is_journey(self) -> bool {
        self.is_transport() || matches!(self, Self::Walk | Self::Ride)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transport {
    /// Who runs it, as timetables name them; a list when several do (a
    /// line running through onto another company's tracks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<Carriers>,
    /// Flight or train number as timetables name it, e.g. `AY61`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<Named>,
    /// What a `ride` is on; a rental service goes in `carrier`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<Vehicle>,
}

impl Transport {
    /// The carriers' names as timetables give them.
    pub fn carrier_names(&self) -> Vec<String> {
        self.carrier
            .as_ref()
            .map_or_default(|c| c.all().iter().map(|n| n.name().to_owned()).collect())
    }

    /// The carriers as people read them, joined.
    pub fn carrier_display(&self) -> Option<String> {
        self.carrier.as_ref().map(|c| {
            c.all()
                .iter()
                .map(|n| n.display())
                .collect::<Vec<_>>()
                .join(" / ")
        })
    }

    pub fn number_name(&self) -> Option<&str> {
        self.number.as_ref().map(Named::name)
    }

    pub fn number_display(&self) -> Option<&str> {
        self.number.as_ref().map(Named::display)
    }
}

/// A name exactly as an outside source gives it (a timetable, map data),
/// which checks compare against that source. Written as `{ name, display }`
/// when people should read something else, such as `{ name: ひかり709号,
/// display: Hikari 709 }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Named {
    Plain(String),
    WithDisplay(NamedWithDisplay),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedWithDisplay {
    /// Exactly as the source gives it.
    pub name: String,
    /// What people read instead.
    pub display: String,
}

impl Named {
    pub fn name(&self) -> &str {
        match self {
            Self::Plain(name) | Self::WithDisplay(NamedWithDisplay { name, .. }) => name,
        }
    }

    pub fn display(&self) -> &str {
        match self {
            Self::Plain(name) => name,
            Self::WithDisplay(n) => &n.display,
        }
    }
}

/// One carrier, or several running the same leg.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Carriers {
    One(Named),
    Many(Vec<Named>),
}

impl Carriers {
    pub fn all(&self) -> Vec<&Named> {
        match self {
            Self::One(n) => vec![n],
            Self::Many(list) => list.iter().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Vehicle {
    Bicycle,
    Scooter,
}

/// A ticket, pass or rental for getting around an area for a while: a metro
/// pass, a bike-share day. It pays for the legs there; it doesn't stand in
/// for them — every move between two places is still a leg of its own.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pass {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    pub title: String,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// How it gets people around.
    #[serde(default)]
    pub mode: PassMode,
    /// The area it covers: a place with a `radius`.
    pub area: String,
    /// The days it's used, inclusive: one stretch for a 72-hour ticket,
    /// several for a card used on each stay in the area. Each of `bookings`
    /// may have its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub periods: Vec<Period>,
    /// Who sells or runs it, e.g. `Tokyo Metro`, `Luup`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub booking: Option<Booking>,
    /// One pass, held per party like a plan's reservations: each with its
    /// own people, days and costs. Not with `booking` or `costs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookings: Vec<PassBooking>,
    /// `who` defaults to the pass's people; `estimate: true` while the price
    /// is a guess.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// One party's share of a pass.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PassBooking {
    /// Names of the members and/or groups it covers; omitted means the
    /// pass's people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// Their days; omitted means the pass's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub periods: Vec<Period>,
    /// Left out for a card topped up as you go: nothing to book.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<BookingStatus>,
    /// Book by this date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub deadline: Option<Date>,
    /// Can't be booked before this: a date, or RFC 3339 with the offset of
    /// where it is sold when sales open at a set time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<Opens>,
    /// Confirmation number. Never published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Secret>,
    /// What their share costs; `who` defaults to theirs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
}

/// Who holds a pass on which days, at what cost: each of its `bookings`, or
/// the pass itself.
pub struct PassShare<'a> {
    pub who: Option<&'a [String]>,
    pub periods: &'a [Period],
    pub costs: &'a [Cost],
    pub status: BookingStatus,
    pub deadline: Option<Date>,
    pub opens: Option<Opens>,
}

impl Pass {
    pub fn shares(&self) -> Vec<PassShare<'_>> {
        if self.bookings.is_empty() {
            return vec![PassShare {
                who: self.who.as_deref(),
                periods: &self.periods,
                costs: &self.costs,
                status: self
                    .booking
                    .as_ref()
                    .map_or(BookingStatus::NotRequired, |b| b.status),
                deadline: self.booking.as_ref().and_then(|b| b.deadline),
                opens: self.booking.as_ref().and_then(|b| b.opens),
            }];
        }
        self.bookings
            .iter()
            .map(|b| PassShare {
                who: b.who.as_deref().or(self.who.as_deref()),
                periods: if b.periods.is_empty() {
                    &self.periods
                } else {
                    &b.periods
                },
                costs: &b.costs,
                status: b.status.unwrap_or(BookingStatus::NotRequired),
                deadline: b.deadline,
                opens: b.opens,
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PassMode {
    /// Public transport: metro, buses, local trains.
    #[default]
    Transit,
    Bicycle,
    Scooter,
}

impl PassMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transit => "transit",
            Self::Bicycle => "bicycle",
            Self::Scooter => "scooter",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Booking {
    pub status: BookingStatus,
    /// Book by this date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub deadline: Option<Date>,
    /// Can't be booked before this: a date, or RFC 3339 with the offset of
    /// where it is sold when sales open at a set time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<Opens>,
    /// Won in a draw rather than bought: entries open at `opens` and close at
    /// `deadline`, and the result comes out on `lottery.results`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lottery: Option<Lottery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Confirmation number / PNR. Never published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Secret>,
    /// Other codes by what they are: a PIN, the door, the lockbox, the Wi-Fi.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub codes: IndexMap<String, Secret>,
    /// Files such as boarding passes and vouchers, kept in a `KeePass` vault.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<SecretAttachment>,
}

/// When booking opens: from the start of a day where it is sold, or from a
/// set time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Opens {
    // A time first: a date also parses from one, dropping the time.
    At(#[schemars(with = "String", extend("format" = "date-time"))] OffsetDateTime),
    Day(#[schemars(with = "String", extend("format" = "date"))] Date),
}

impl Opens {
    /// The day it opens, where it is sold.
    pub fn day(self) -> Date {
        match self {
            Self::Day(day) => day,
            Self::At(at) => at.date(),
        }
    }
}

/// A booking won in a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Lottery {
    /// When the draw's result comes out.
    #[schemars(with = "String", extend("format" = "date"))]
    pub results: Date,
    /// Everyone enters for themselves, like a task done `each`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub each: bool,
}

/// One of several reservations behind a plan.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reservation {
    /// Names of the members and/or groups it covers; omitted means the
    /// plan's people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    pub status: BookingStatus,
    /// Book by this date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub deadline: Option<Date>,
    /// Can't be booked before this: a date, or RFC 3339 with the offset of
    /// where it is sold when sales open at a set time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<Opens>,
    /// Won in a draw rather than bought: entries open at `opens` and close at
    /// `deadline`, and the result comes out on `lottery.results`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lottery: Option<Lottery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Confirmation number / PNR. Never published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Secret>,
    /// Other codes by what they are: a PIN, the door, the lockbox, the Wi-Fi.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub codes: IndexMap<String, Secret>,
    /// Files such as boarding passes and vouchers, kept in a `KeePass` vault.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<SecretAttachment>,
    /// What this reservation cost; `who` defaults to the reservation's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
}

impl Reservation {
    pub fn booking(&self) -> Booking {
        Booking {
            status: self.status,
            deadline: self.deadline,
            opens: self.opens,
            lottery: self.lottery,
            provider: self.provider.clone(),
            url: self.url.clone(),
            reference: self.reference.clone(),
            codes: self.codes.clone(),
            attachments: self.attachments.clone(),
        }
    }
}

/// The plan's overall state across reservations: needs booking while any
/// does, booked once all are.
pub fn summarize(reservations: &[Reservation]) -> Option<Booking> {
    let first = reservations.first()?;
    let status = if reservations
        .iter()
        .any(|r| r.status == BookingStatus::Required)
    {
        BookingStatus::Required
    } else if reservations
        .iter()
        .any(|r| r.status == BookingStatus::Booked)
    {
        BookingStatus::Booked
    } else {
        BookingStatus::NotRequired
    };
    Some(Booking {
        status,
        deadline: reservations
            .iter()
            .filter(|r| r.status == BookingStatus::Required)
            .filter_map(|r| r.deadline)
            .min(),
        opens: reservations
            .iter()
            .filter(|r| r.status == BookingStatus::Required)
            .filter_map(|r| r.opens)
            .min_by_key(|o| o.day()),
        lottery: reservations
            .iter()
            .filter(|r| r.status == BookingStatus::Required)
            .find_map(|r| r.lottery),
        provider: first.provider.clone(),
        url: reservations
            .iter()
            .find(|r| r.status == BookingStatus::Required)
            .and_then(|r| r.url.clone())
            .or_else(|| first.url.clone()),
        reference: reservations.iter().find_map(|r| r.reference.clone()),
        codes: reservations
            .iter()
            .flat_map(|r| r.codes.iter().map(|(k, v)| (k.clone(), v.clone())))
            .collect(),
        attachments: reservations
            .iter()
            .flat_map(|r| r.attachments.iter().cloned())
            .collect(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BookingStatus {
    /// Needs a reservation that has not been made yet.
    Required,
    Booked,
    /// Nothing to book: what a plan without `booking` (or a pass topped up as
    /// you go) gets. Not written in trip files: leave `booking` out instead.
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    NotRequired,
}

impl BookingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Booked => "booked",
            Self::NotRequired => "notRequired",
        }
    }
}

/// A confidential value, named here and kept in one of the site's `secrets`
/// sources, `.env`, `secrets.yaml` or the environment. Published builds only
/// ever carry its name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Secret {
    #[schemars(regex(pattern = r"^[A-Z][A-Z0-9_]*$"))]
    pub secret: String,
}

/// Files kept under a secret's name in a `KeePass` vault: all of them, or the one named.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SecretAttachment {
    #[schemars(regex(pattern = r"^[A-Z][A-Z0-9_]*$"))]
    pub secret: String,
    /// One file's name; without it, every file kept under the secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Contact {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<Secret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<Secret>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cost {
    /// The price, in the currency it is quoted in.
    #[schemars(with = "f64")]
    pub amount: Decimal,
    #[schemars(regex(pattern = r"^[A-Z]{3}$"))]
    pub currency: String,
    /// What actually left the payer's account once booked, in their own
    /// currency. Required for booked costs in a foreign currency; until then
    /// the website estimates with the current rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charged: Option<Money>,
    /// Booked at this price but charged later, on this date (pay at the
    /// property, a deposit's balance): until `charged` is added, what it costs
    /// in the payer's currency is an estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub due: Option<Date>,
    /// Who paid: a member, a list of members and/or groups sharing the
    /// payment equally, or `each` — everyone paid their own share. Omitted
    /// means nobody has paid yet: it counts as planned spend and nobody
    /// owes anybody for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_by: Option<PaidBy>,
    /// `cash`: paid in notes and coins, so no account was charged and
    /// `charged` isn't needed; it counts at today's rate.
    #[serde(default, skip_serializing_if = "PaidWith::is_card")]
    pub paid_with: PaidWith,
    /// Who the cost is for; defaults to the item's participants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// How it divides among `who`.
    #[serde(default)]
    pub split: Split,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A guess rather than a quote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub estimate: bool,
    /// The one member who pays the payer back for everyone's share (say,
    /// for their partner too), instead of each person their own. Shares stay
    /// as they are; only who owes whom changes. Needs `settled: false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed_by: Option<String>,
    /// Whether the others have paid the payer back. Travellers usually
    /// square up on the spot, so a paid cost is settled unless this says
    /// `false`: only then does someone owe someone for it.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub settled: bool,
}

fn yes() -> bool {
    true
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if signature"
)]
fn is_yes(value: &bool) -> bool {
    *value
}

impl Cost {
    /// Somebody paid already (or everybody, for themselves).
    /// Someone paid for it: a payer, and, for a cost charged later (`due`),
    /// the charge confirmed (`charged`).
    pub fn is_paid(&self) -> bool {
        self.paid_by.is_some() && !self.pending()
    }

    /// Charged later and not confirmed yet: planned, but nobody has paid it,
    /// so nobody owes anyone for it — whatever the date says.
    pub fn pending(&self) -> bool {
        self.due.is_some() && self.charged.is_none()
    }

    /// Everyone paid their own share.
    pub fn is_each(&self) -> bool {
        self.paid_by.as_ref().is_some_and(PaidBy::is_each)
    }

    /// Names (ids once loaded) of whoever paid; empty for `each` or unpaid.
    pub fn payers(&self) -> Vec<String> {
        self.paid_by.as_ref().map_or_default(PaidBy::ids)
    }

    /// Someone still owes someone for it.
    pub fn owed(&self) -> bool {
        self.is_paid() && !self.is_each() && !self.settled
    }

    /// Owed, or will be once its pending charge is confirmed.
    pub fn owed_once_paid(&self) -> bool {
        self.paid_by.is_some() && !self.is_each() && !self.settled
    }
}

/// Alternatives for one need: of the ideas that name it, `pick` get done.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    #[serde(skip_deserializing)]
    #[schemars(skip)]
    pub id: String,
    /// How ideas and plans refer to it, such as `Fado dinner`.
    pub name: String,
    /// How many of its ideas get done; one unless said.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    #[schemars(range(min = 1))]
    pub pick: u32,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

const fn one() -> u32 {
    1
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_one(n: &u32) -> bool {
    *n == 1
}

/// Money set aside for buying on the spot, shared equally by its people:
/// planned spend, reserved rather than owed, paid as it goes.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spending {
    /// What it is for, such as `Groceries and souvenirs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Names of members and/or groups, or `everyone`; omitted means everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    /// For all of them together.
    #[schemars(with = "f64")]
    pub amount: Decimal,
    #[schemars(regex(pattern = r"^[A-Z]{3}$"))]
    pub currency: String,
    /// How it splits, in the same currency: what's left of `amount` is
    /// unallocated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<SpendingCategory>,
}

/// A part of a spending budget set aside for one kind of thing.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpendingCategory {
    pub kind: SpendingKind,
    /// Its own name, instead of the kind's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[schemars(with = "f64")]
    pub amount: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SpendingKind {
    /// Supermarkets, convenience stores.
    Groceries,
    /// Meals out that aren't in the plan.
    Dining,
    /// Coffee, drinks, street food.
    Snacks,
    Souvenirs,
    /// Clothes, gear, things for yourself.
    Shopping,
    /// Taxis and fares beyond the passes.
    Transit,
    /// Arcades, karaoke, entrance fees on a whim.
    Fun,
    Other,
}

impl SpendingKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Groceries => "groceries",
            Self::Dining => "dining",
            Self::Snacks => "snacks",
            Self::Souvenirs => "souvenirs",
            Self::Shopping => "shopping",
            Self::Transit => "transit",
            Self::Fun => "fun",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Money {
    #[schemars(with = "f64")]
    pub amount: Decimal,
    #[schemars(regex(pattern = r"^[A-Z]{3}$"))]
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum PaidBy {
    /// One member's (or group's) name, or `each`.
    One(String),
    /// Members' and/or groups' names; they split the payment equally.
    Many(Vec<String>),
}

impl PaidBy {
    /// Every beneficiary paid their own share.
    pub fn is_each(&self) -> bool {
        matches!(self, Self::One(id) if id == "each")
    }

    pub fn ids(&self) -> Vec<String> {
        match self {
            Self::One(id) if id == "each" => Vec::new(),
            Self::One(id) => vec![id.clone()],
            Self::Many(ids) => ids.clone(),
        }
    }
}

/// What a cost was paid with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PaidWith {
    /// A card or another account, which charges in its own currency (`charged`).
    #[default]
    Card,
    Cash,
}

impl PaidWith {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if signature"
    )]
    fn is_card(&self) -> bool {
        *self == Self::Card
    }
}

/// How a cost is shared among the item's participants.
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize, JsonSchema)]
#[serde(from = "SplitRepr", into = "SplitRepr")]
#[schemars(with = "SplitRepr")]
pub enum Split {
    #[default]
    Equal,
    Personal,
    Shares(IndexMap<String, Decimal>),
    Exact(IndexMap<String, Decimal>),
}

/// YAML has no externally tagged enums without `!tags`, so a split is a
/// keyword or a single-key map.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
enum SplitRepr {
    Keyword(SplitKeyword),
    Shares {
        /// Proportional weights by member name.
        #[schemars(with = "IndexMap<String, f64>")]
        shares: IndexMap<String, Decimal>,
    },
    Exact {
        /// Exact amounts by member name, in the cost's currency; must sum to it.
        #[schemars(with = "IndexMap<String, f64>")]
        exact: IndexMap<String, Decimal>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum SplitKeyword {
    /// Evenly among participants.
    Equal,
    /// Borne by the payer alone.
    Personal,
}

impl From<SplitRepr> for Split {
    fn from(repr: SplitRepr) -> Self {
        match repr {
            SplitRepr::Keyword(SplitKeyword::Equal) => Self::Equal,
            SplitRepr::Keyword(SplitKeyword::Personal) => Self::Personal,
            SplitRepr::Shares { shares } => Self::Shares(shares),
            SplitRepr::Exact { exact } => Self::Exact(exact),
        }
    }
}

impl From<Split> for SplitRepr {
    fn from(split: Split) -> Self {
        match split {
            Split::Equal => Self::Keyword(SplitKeyword::Equal),
            Split::Personal => Self::Keyword(SplitKeyword::Personal),
            Split::Shares(shares) => Self::Shares { shares },
            Split::Exact(exact) => Self::Exact { exact },
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackingCategory {
    pub category: String,
    /// Default for the category's items: names of members and/or groups;
    /// omitted means everyone packs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Vec<String>>,
    pub items: Vec<PackingItem>,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum PackingItem {
    Name(String),
    Detailed {
        name: String,
        /// Names of members and/or groups who pack it; defaults to the category's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        who: Option<Vec<String>>,
        /// What it costs to get before packing; counts in the budget. `who`
        /// defaults to the item's packers.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        costs: Vec<Cost>,
        /// Already bought: its costs count as committed.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bought: bool,
        /// How many, when more than one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qty: Option<u32>,
        /// Which bag it goes in, such as `carry-on` or `suitcase`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bag: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

impl PackingItem {
    pub fn name(&self) -> &str {
        match self {
            Self::Name(name) | Self::Detailed { name, .. } => name,
        }
    }

    pub fn who(&self) -> Option<&[String]> {
        match self {
            Self::Name(_) => None,
            Self::Detailed { who, .. } => who.as_deref(),
        }
    }

    pub fn costs(&self) -> &[Cost] {
        match self {
            Self::Name(_) => &[],
            Self::Detailed { costs, .. } => costs,
        }
    }

    pub fn bought(&self) -> bool {
        matches!(self, Self::Detailed { bought: true, .. })
    }

    /// Quantity, bag and notes, when given.
    pub fn details(&self) -> (Option<u32>, Option<&str>, Option<&str>) {
        match self {
            Self::Name(_) => (None, None, None),
            Self::Detailed {
                qty, bag, notes, ..
            } => (*qty, bag.as_deref(), notes.as_deref()),
        }
    }
}

/// The deployment: which trips it serves and who may see them.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(title = "taac Site")]
pub struct SiteFile {
    pub api_version: ApiVersion,
    pub kind: SiteKind,
    pub metadata: SiteMetadata,
    pub trips: Vec<SiteTrip>,
    /// Who sees the site: everyone, or people signed in with GitHub.
    #[serde(default)]
    pub access: SiteAccess,
    /// Where the trip files live, so the site can link each entry to its line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceRepo>,
    /// Where confidential values come from, first match winning.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<SecretSource>,
    /// Extism WebAssembly plugins used by the CLI (e.g. route providers),
    /// keyed by plugin name. Ignored by offline builds and the web frontend.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub plugins: IndexMap<String, PluginConfig>,
}

/// One place secrets are kept: a `KeePass` file only browsers and `taac
/// secret` open, or values the server holds and shows to signed-in people.
/// Either way it serves the members of `trips` (all, by default), or only
/// `owners`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretSource {
    /// Names the source in `taac secret --vault` and in vault links.
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9-]*$"))]
    pub id: String,
    /// A `KeePass` 4 file, relative to the site file. Its password never
    /// reaches the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdbx: Option<String>,
    /// Values the server reads at runtime; needs `access: github`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<SecretProvider>,
    /// Trips it serves, by their `path` in `trips`; empty for all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trips: Vec<String>,
    /// Only these people (`name`s, as in `who`), out of those trips' members.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
    /// Members with `role: viewer` get it too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub viewers: bool,
}

impl SecretSource {
    /// Serves the trip listed at `path` in the site file.
    #[must_use]
    pub fn serves(&self, path: &str) -> bool {
        self.trips.is_empty() || self.trips.iter().any(|p| p == path)
    }
}

/// How the server reads a source's values: exactly one of these.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecretProvider {
    /// A `.env`, YAML or JSON file of `NAME: value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// A directory with one file per secret, named after it: a mounted
    /// Kubernetes or Docker secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Environment variables starting with this prefix, which is dropped
    /// from the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    /// A command printing `NAME: value` lines (YAML, JSON or `.env`), given
    /// the names wanted on stdin, one per line; run once and remembered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exec: Vec<String>,
}

/// Configuration for an Extism WebAssembly plugin declared on `site.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginConfig {
    /// Path to the compiled `.wasm` plugin file, relative to `site.yaml`.
    /// Without one, the plugin built into `taac` with this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Disable the plugin without removing its configuration (default: true).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Hostnames the plugin is permitted to contact in the Extism sandbox.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts: Vec<String>,
    /// Key-value configuration passed to the plugin (e.g. `baseUrl`, `contact`);
    /// an API key can be `{ secret: NAME }`, read from the site's `secrets`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub config: IndexMap<String, PluginValue>,
}

/// One plugin setting: written out, or a secret looked up like a trip's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum PluginValue {
    Text(String),
    Secret(Secret),
}

fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_true(v: &bool) -> bool {
    *v
}

/// A repository browsable on the web (GitHub, Gitea, Forgejo, GitLab:
/// `<repo>/blob/<branch>/<path>#L<line>`).
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceRepo {
    /// Web URL of the repository, such as `https://github.com/you/trips`.
    pub repo: String,
    #[serde(default = "default_branch")]
    pub branch: String,
    /// Directory of the site file inside the repository; empty for the root.
    #[serde(default)]
    pub dir: String,
}

fn default_branch() -> String {
    "main".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub enum SiteKind {
    Site,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteMetadata {
    pub title: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<Text>,
}

/// Text shown in the interface: one string for every language, or one per
/// language (`{ en: …, ru: … }`), falling back to English, then the first.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Text {
    Plain(String),
    Localized(IndexMap<String, String>),
}

impl Text {
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Self::Plain(text) => text,
            Self::Localized(map) => map
                .get(lang)
                .or_else(|| map.get("en"))
                .or_else(|| map.values().next())
                .map_or("", String::as_str),
        }
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SiteTrip {
    /// Trip file or directory, relative to the site file.
    pub path: String,
    /// On a `github` site: open to everyone, signed in or not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub public: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SiteAccess {
    /// Everything is open.
    #[default]
    Public,
    /// Signing in with GitHub is required; a trip shows to its members (by
    /// their `github`), to its view-only links, or to everyone when `public`.
    Github,
}
