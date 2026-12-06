//! Names as outside sources give them, and what people read instead.

use taac_core::loader::Files;

fn trip(itinerary: &str) -> Files {
    let trip = format!(
        r"apiVersion: taac/v1alpha4
kind: Trip
metadata: {{ title: T, timezone: Asia/Tokyo }}
members: [{{ name: A }}]
spending: [{{ who: [everyone], amount: 0, currency: EUR }}]
places:
  mishima: {{ geo: [35.12636, 138.91098], category: station, listedAs: 三島 }}
  kyoto: {{ geo: [34.98547, 135.75876], category: station }}
itinerary:
{itinerary}"
    );
    [("trip.yaml".to_owned(), trip)].into()
}

#[test]
fn transport_names_show_their_display_and_stay_searchable() {
    let files = trip(
        "  - kind: train
    title: Shinkansen
    start: 2026-12-20T11:46:00+09:00
    end: 2026-12-20T13:37:00+09:00
    places: [mishima, kyoto]
    who: [everyone]
    transport:
      carrier: [{ name: Tokyo Metropolitan Bureau of Transportation, display: Toei }, JR Central]
      number: { name: ひかり709号, display: Hikari 709 }",
    );
    let export = taac_core::export(&files, "trip.yaml").expect("no errors");
    let trip = &export.trips[0];
    assert!(trip.diagnostics.is_empty(), "{:?}", trip.diagnostics);
    let transport = trip.items[0].transport.as_ref().unwrap();
    assert_eq!(transport.carrier.as_deref(), Some("Toei / JR Central"));
    assert_eq!(transport.number.as_deref(), Some("Hikari 709"));
    assert_eq!(
        transport.source_names,
        ["Tokyo Metropolitan Bureau of Transportation", "ひかり709号"]
    );
    assert!(trip.artifacts.ics.contains("Toei / JR Central Hikari 709"));
}

#[test]
fn a_plain_name_is_both() {
    let files = trip(
        "  - kind: train
    title: Shinkansen
    start: 2026-12-20T11:46:00+09:00
    end: 2026-12-20T13:37:00+09:00
    places: [mishima, kyoto]
    who: [everyone]
    transport: { carrier: JR Central, number: Hikari 709 }",
    );
    let export = taac_core::export(&files, "trip.yaml").expect("no errors");
    let transport = export.trips[0].items[0].transport.as_ref().unwrap();
    assert_eq!(transport.carrier.as_deref(), Some("JR Central"));
    assert_eq!(transport.number.as_deref(), Some("Hikari 709"));
    assert_eq!(transport.source_names, Vec::<String>::new());
}

#[test]
fn a_name_needs_its_display_when_written_out() {
    let files = trip(
        "  - kind: train
    title: Shinkansen
    start: 2026-12-20T11:46:00+09:00
    end: 2026-12-20T13:37:00+09:00
    places: [mishima, kyoto]
    who: [everyone]
    transport: { number: { name: ひかり709号 } }",
    );
    assert!(taac_core::export(&files, "trip.yaml").is_err());
}
