//! A day's notes sit apart from its plans.

use taac_core::loader::Files;

#[test]
fn notes_head_the_day_and_plans_stay_plans() {
    let trip = "apiVersion: taac/v1alpha4
kind: Trip
metadata: { title: T, timezone: Asia/Tokyo }
members: [{ name: A }]
spending: [{ who: [everyone], amount: 0, currency: EUR }]
places:
  flat: { geo: [35.70, 139.80] }
itinerary:
  - { kind: other, title: ATM, start: 2026-12-12T09:00:00+09:00, end: 2026-12-12T09:05:00+09:00, places: [flat], who: [everyone] }
  - { kind: note, title: Museums closed, date: 2026-12-12, who: [everyone] }
";
    let files: Files = [("trip.yaml".to_owned(), trip.to_owned())].into();
    let export = taac_core::export(&files, "trip.yaml").expect("no errors");
    let trip = &export.trips[0];
    assert!(trip.diagnostics.is_empty(), "{:?}", trip.diagnostics);
    let day = &trip.days[0];
    assert_eq!(day.notes, ["museums-closed"]);
    assert_eq!(day.items, ["atm"]);
}
