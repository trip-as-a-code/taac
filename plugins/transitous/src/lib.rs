//! Transitous route-provider Extism plugin for `taac`.
//!
//! Pure MOTIS query/parsing and verification logic lives in [`motis`] and [`verify`]
//! so it can be unit-tested natively. The Extism Wasm exports are compiled under
//! `#[cfg(target_arch = "wasm32")]`.

pub mod geocode;
pub mod motis;
pub mod verify;

#[cfg(target_arch = "wasm32")]
#[allow(clippy::unnecessary_wraps)]
mod wasm {
    use extism_pdk::{FnResult, HttpRequest, Json, WithReturnCode, config, http, plugin_fn};
    use taac_plugin_api::{
        PlaceSearchRequest, PlaceSearchResponse, PlanRouteRequest, PlanRouteResponse, PluginInfo,
        VerifyRouteRequest, VerifyRouteResponse,
    };

    use crate::geocode::{build_geocode_url, parse_geocode_response};
    use crate::motis::{
        DEFAULT_BASE_URL, DEFAULT_PLAN_PATH, DEFAULT_USER_AGENT, MotisPlanResponse, build_plan_url,
        encode_query_component, parse_plan_response, plugin_info,
    };
    use crate::verify::{parse_rfc3339_unix, search_time, verify_against_response};

    fn cfg(key: &str, default: &str) -> String {
        config::get(key)
            .ok()
            .flatten()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| default.to_owned())
    }

    fn base_url() -> String {
        cfg("baseUrl", &cfg("base_url", DEFAULT_BASE_URL))
    }

    fn fetch_plan(req: &PlanRouteRequest) -> FnResult<String> {
        let plan_path = cfg("planPath", &cfg("plan_path", DEFAULT_PLAN_PATH));
        // Names in this language where the feeds have them; checks compare
        // against what comes back, so trips name carriers the same way.
        let language = encode_query_component(&cfg("language", "en"));
        fetch(&format!(
            "{}&language={language}",
            build_plan_url(&base_url(), &plan_path, req)
        ))
    }

    fn fetch(url: &str) -> FnResult<String> {
        let user_agent = cfg("user_agent", DEFAULT_USER_AGENT);
        let http_req = HttpRequest::new(url)
            .with_method("GET")
            .with_header("User-Agent", &user_agent)
            .with_header("Accept", "application/json");

        let res = http::request::<Vec<u8>>(&http_req, None)?;
        let status = res.status_code();
        let body =
            String::from_utf8(res.body()).map_err(|err| WithReturnCode::new(err.into(), 1))?;

        if !(200..300).contains(&status) {
            return Err(WithReturnCode::new(
                extism_pdk::Error::msg(format!(
                    "Transitous API returned HTTP {status} for {url}: {}",
                    body.chars().take(240).collect::<String>()
                )),
                1,
            ));
        }

        Ok(body)
    }

    #[plugin_fn]
    pub fn taac_plugin_info() -> FnResult<Json<PluginInfo>> {
        Ok(Json(plugin_info()))
    }

    #[plugin_fn]
    pub fn taac_route_plan(Json(req): Json<PlanRouteRequest>) -> FnResult<Json<PlanRouteResponse>> {
        let body = fetch_plan(&req)?;
        let parsed = parse_plan_response(&body, &req)?;
        Ok(Json(parsed))
    }

    #[plugin_fn]
    pub fn taac_route_verify(
        Json(req): Json<VerifyRouteRequest>,
    ) -> FnResult<Json<VerifyRouteResponse>> {
        let plan_req = PlanRouteRequest {
            from: req.from.clone(),
            to: req.to.clone(),
            time: search_time(&req.start, req.time_tolerance_mins),
            arrive_by: false,
            modes: vec![req.kind],
            num_itineraries: 5,
            // A walk, bike or car leg may be long: let the route run to twice
            // the plan's time, and an hour at least.
            max_direct_secs: match (parse_rfc3339_unix(&req.start), parse_rfc3339_unix(&req.end)) {
                (Some(start), Some(end)) if end > start => u64::try_from(end - start)
                    .ok()
                    .map(|secs| (secs * 2).max(3600)),
                _ => None,
            },
        };
        let body = fetch_plan(&plan_req)?;
        let raw: MotisPlanResponse = serde_json::from_str(&body)?;
        let now_unix = config::get("now_unix")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok());
        Ok(Json(verify_against_response(&raw, &req, now_unix)))
    }

    #[plugin_fn]
    pub fn taac_place_search(
        Json(req): Json<PlaceSearchRequest>,
    ) -> FnResult<Json<PlaceSearchResponse>> {
        let body = fetch(&build_geocode_url(&base_url(), &req))?;
        Ok(Json(parse_geocode_response(&body, req.limit)?))
    }
}
