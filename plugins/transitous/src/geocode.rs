//! Place search against the MOTIS 2 `/geocode` endpoint.

use serde::Deserialize;
use taac_plugin_api::{FoundPlace, FoundPlaceKind, PlaceSearchRequest, PlaceSearchResponse};

use crate::motis::{attribution, encode_query_component};

pub const DEFAULT_GEOCODE_PATH: &str = "/v1/geocode";

/// Build the full MOTIS 2 `/geocode` GET URL for a [`PlaceSearchRequest`].
pub fn build_geocode_url(base_url: &str, req: &PlaceSearchRequest) -> String {
    let mut params = vec![("text", req.text.clone())];
    if let Some(near) = &req.near {
        params.push(("place", format!("{:.6},{:.6}", near.lat, near.lon)));
    }
    if let Some(language) = &req.language {
        params.push(("language", language.clone()));
    }
    let query = params
        .into_iter()
        .map(|(k, v)| format!("{k}={}", encode_query_component(&v)))
        .collect::<Vec<_>>()
        .join("&");
    format!(
        "{}{DEFAULT_GEOCODE_PATH}?{query}",
        base_url.trim_end_matches('/')
    )
}

#[derive(Debug, Deserialize)]
struct MotisMatch {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    lat: f64,
    lon: f64,
    #[serde(default)]
    category: Option<String>,
}

/// Parse a `/geocode` response, keeping the first `limit` matches.
pub fn parse_geocode_response(
    body: &str,
    limit: u32,
) -> Result<PlaceSearchResponse, serde_json::Error> {
    let matches: Vec<MotisMatch> = serde_json::from_str(body)?;
    let places = matches
        .into_iter()
        .take(limit.max(1) as usize)
        .map(|m| FoundPlace {
            name: m.name,
            lat: m.lat,
            lon: m.lon,
            kind: match m.kind.as_str() {
                "STOP" => FoundPlaceKind::Stop,
                "ADDRESS" => FoundPlaceKind::Address,
                _ => FoundPlaceKind::Place,
            },
            // MOTIS appends the zoom level it shows a category at (`buddhist_16`).
            category: m
                .category
                .map(|c| {
                    c.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '_')
                        .to_owned()
                })
                .filter(|c| !c.is_empty() && c != "none"),
        })
        .collect();
    Ok(PlaceSearchResponse {
        places,
        attribution: Some(attribution()),
    })
}

#[cfg(test)]
mod tests {
    use taac_plugin_api::GeoPoint;

    use super::*;

    #[test]
    fn builds_a_search_near_a_point() {
        let req = PlaceSearchRequest {
            text: "Izu-Nagaoka Station".to_owned(),
            near: Some(GeoPoint {
                lat: 35.0337,
                lon: 138.9306,
                name: None,
            }),
            language: Some("en".to_owned()),
            limit: 5,
        };
        assert_eq!(
            build_geocode_url("https://api.transitous.org/api/", &req),
            "https://api.transitous.org/api/v1/geocode?text=Izu-Nagaoka%20Station&place=35.033700,138.930600&language=en"
        );
    }

    #[test]
    fn parses_matches_and_their_kinds() {
        let body = r#"[
            {"type":"STOP","name":"Izu-Nagaoka","id":"x","lat":35.03992,"lon":138.94756,"tokens":[]},
            {"type":"PLACE","name":"Shuzenji Temple","id":"y","lat":34.97153,"lon":138.92757,"category":"buddhist_16","tokens":[]},
            {"type":"ADDRESS","name":"Main St","id":"z","lat":1.0,"lon":2.0,"tokens":[]}
        ]"#;
        let resp = parse_geocode_response(body, 2).unwrap();
        assert_eq!(resp.places.len(), 2);
        assert_eq!(resp.places[0].kind, FoundPlaceKind::Stop);
        assert_eq!(resp.places[1].category.as_deref(), Some("buddhist"));
    }
}
