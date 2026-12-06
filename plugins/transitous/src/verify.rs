//! Pure route verification logic comparing a declared trip leg against Transitous results.

use taac_plugin_api::{
    IssueSeverity, RouteLeg, RouteMode, RouteOption, VerifyIssue, VerifyRouteRequest,
    VerifyRouteResponse, VerifyStatus, names_match,
};

use crate::motis::{MotisPlanResponse, attribution, convert_itinerary};

/// Threshold beyond which an empty transit response is treated as outside GTFS horizon (90 days).
const COVERAGE_HORIZON_SECS: i64 = 90 * 24 * 3600;

/// Minimum absolute duration discrepancy in seconds before warning (avoids noisy short-leg alerts).
const MIN_DURATION_DIFF_SECS: u64 = 10 * 60;

/// Parse an RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SS(.frac)?(Z|[+-]HH:MM)`) into Unix seconds.
pub fn parse_rfc3339_unix(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.len() < 20 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    if s.as_bytes().get(4) != Some(&b'-') {
        return None;
    }
    let month: i64 = s.get(5..7)?.parse().ok()?;
    if s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let sep = *s.as_bytes().get(10)?;
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    if s.as_bytes().get(13) != Some(&b':') {
        return None;
    }
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    if s.as_bytes().get(16) != Some(&b':') {
        return None;
    }
    let second: i64 = s.get(17..19)?.parse().ok()?;

    let mut rest = s.get(19..)?;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        rest = after_dot.get(digits..)?;
    }

    let offset_secs: i64 = if rest == "Z" || rest == "z" {
        0
    } else if rest.len() == 6 {
        let sign: i64 = match rest.as_bytes()[0] {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let oh: i64 = rest.get(1..3)?.parse().ok()?;
        if rest.as_bytes()[3] != b':' {
            return None;
        }
        let om: i64 = rest.get(4..6)?.parse().ok()?;
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day)?;
    let local_secs = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(local_secs - offset_secs)
}

/// Howard Hinnant's civil-from-days inverse: days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Howard Hinnant's days-from-civil: (year, month, day) for days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// When to start looking for a declared leg: `tolerance_mins` before it, so a
/// train leaving right on time isn't lost to the walk to its platform that
/// starts every itinerary. Unparseable times are passed through.
pub fn search_time(start: &str, tolerance_mins: u32) -> String {
    let Some(unix) = parse_rfc3339_unix(start) else {
        return start.to_owned();
    };
    let t = unix - i64::from(tolerance_mins) * 60;
    let (year, month, day) = civil_from_days(t.div_euclid(86_400));
    let secs = t.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// The ride itself: from the first leg that isn't a walk to the last one, as
/// (departure, Unix departure, seconds). Every itinerary walks to the
/// platform and away from it, which a declared train or bus leg doesn't
/// include. A route that is only walking (or a bike, a car) counts whole.
fn ride(option: &RouteOption) -> (&str, Option<i64>, u64) {
    let rides: Vec<&RouteLeg> = option
        .legs
        .iter()
        .filter(|l| l.kind != RouteMode::Walk)
        .collect();
    if let (Some(first), Some(last)) = (rides.first(), rides.last())
        && let (Some(start), Some(end)) = (
            parse_rfc3339_unix(&first.start),
            parse_rfc3339_unix(&last.end),
        )
        && end >= start
    {
        return (
            &first.start,
            Some(start),
            u64::try_from(end - start).unwrap_or(0),
        );
    }
    (
        &option.start,
        parse_rfc3339_unix(&option.start),
        option.duration_secs,
    )
}

/// What a route's legs report for one field (carriers, numbers), when any leg
/// reports one; `None` means there's nothing to compare against.
fn reported(option: &RouteOption, field: fn(&RouteLeg) -> Option<&str>) -> Option<Vec<&str>> {
    let found: Vec<&str> = option
        .legs
        .iter()
        .filter_map(field)
        .filter(|f| !f.trim().is_empty())
        .collect();
    (!found.is_empty()).then_some(found)
}

fn leg_carrier(leg: &RouteLeg) -> Option<&str> {
    leg.carrier.as_deref()
}

/// Every name the route's legs give their services; `None` when there are none.
fn reported_numbers(option: &RouteOption) -> Option<Vec<&str>> {
    let found: Vec<&str> = option
        .legs
        .iter()
        .flat_map(|l| {
            if l.names.is_empty() {
                l.number.as_deref().into_iter().collect::<Vec<_>>()
            } else {
                l.names.iter().map(String::as_str).collect()
            }
        })
        .filter(|n| !n.trim().is_empty())
        .collect();
    (!found.is_empty()).then_some(found)
}

/// Every declared carrier runs part of the route; `None` when the route
/// reports no carrier at all (a walk, a car).
fn carriers_match(declared: &[String], option: &RouteOption) -> Option<bool> {
    let found = reported(option, leg_carrier)?;
    Some(
        declared
            .iter()
            .all(|c| found.iter().any(|f| names_match(c, f))),
    )
}

/// The declared number is one of the route's; `None` when it reports none.
fn number_matches(declared: &str, option: &RouteOption) -> Option<bool> {
    let found = reported_numbers(option)?;
    Some(found.iter().any(|f| names_match(declared, f)))
}

/// A walk, bike or car leg is only ever one of those the whole way: a bus
/// ride with a walk to its stop isn't a walk.
fn mode_matches(declared: RouteMode, option: &RouteOption) -> bool {
    if is_direct_mode(declared) {
        !option.legs.is_empty() && option.legs.iter().all(|l| l.kind == declared)
    } else {
        option.legs.iter().any(|l| l.kind == declared)
    }
}

fn is_direct_mode(mode: RouteMode) -> bool {
    matches!(
        mode,
        RouteMode::Walk | RouteMode::Ride | RouteMode::Transfer
    )
}

/// Evaluate a MOTIS `/plan` response against a declared [`VerifyRouteRequest`].
pub fn verify_against_response(
    raw: &MotisPlanResponse,
    req: &VerifyRouteRequest,
    now_unix: Option<i64>,
) -> VerifyRouteResponse {
    let declared_start = parse_rfc3339_unix(&req.start);
    let declared_end = parse_rfc3339_unix(&req.end);
    let declared_duration_secs = match (declared_start, declared_end) {
        (Some(s), Some(e)) if e >= s => u64::try_from(e - s).unwrap_or(0),
        _ => 0,
    };

    let prefer_direct = is_direct_mode(req.kind);
    let candidates: Vec<RouteOption> = if prefer_direct {
        raw.direct
            .iter()
            .chain(raw.itineraries.iter())
            .map(|it| convert_itinerary(it, req.from.name.as_deref(), req.to.name.as_deref()))
            .filter(|opt| mode_matches(req.kind, opt))
            .collect()
    } else {
        raw.itineraries
            .iter()
            .map(|it| convert_itinerary(it, req.from.name.as_deref(), req.to.name.as_deref()))
            .collect()
    };

    if candidates.is_empty() {
        let far_future = match (declared_start, now_unix) {
            (Some(s), Some(now)) => s - now > COVERAGE_HORIZON_SECS,
            _ => false,
        };
        if far_future && !prefer_direct {
            return VerifyRouteResponse {
                status: VerifyStatus::OutOfCoverage,
                issues: vec![VerifyIssue {
                    code: "route.out_of_coverage".to_owned(),
                    severity: IssueSeverity::Info,
                    message: format!(
                        "no Transitous timetable data found for {} (date is more than 90 days ahead and likely outside current GTFS feeds)",
                        req.start
                    ),
                }],
                alternatives: Vec::new(),
                attribution: Some(attribution()),
            };
        }
        return VerifyRouteResponse {
            status: VerifyStatus::NotFound,
            issues: vec![VerifyIssue {
                code: "route.not_found".to_owned(),
                severity: IssueSeverity::Warning,
                message: format!(
                    "Transitous found no {} route between {} and {} around {}",
                    req.kind.as_str(),
                    req.from.name.as_deref().unwrap_or("origin"),
                    req.to.name.as_deref().unwrap_or("destination"),
                    req.start
                ),
            }],
            alternatives: Vec::new(),
            attribution: Some(attribution()),
        };
    }

    // Score candidates: lower score is a closer match.
    let best_idx = candidates
        .iter()
        .enumerate()
        .min_by_key(|(_, opt)| score_option(opt, req, declared_start, declared_duration_secs))
        .map_or(0, |(idx, _)| idx);

    let best = &candidates[best_idx];
    let (best_departure, best_start, best_secs) = ride(best);
    let mut issues = Vec::new();
    let mut schedule_mismatch = false;
    let mut service_mismatch = false;

    // 1. Duration: a plan that leaves too little time. More than enough is
    // slack the plan chose (a change of trains, a slow walk), not a mistake.
    if declared_duration_secs > 0 && best_secs > declared_duration_secs {
        let diff = best_secs - declared_duration_secs;
        let pct_diff = diff.saturating_mul(100) / best_secs.max(1);
        let threshold = u64::from(req.duration_tolerance_pct.max(1));
        if diff >= MIN_DURATION_DIFF_SECS && pct_diff > threshold {
            let declared_mins = declared_duration_secs / 60;
            let actual_mins = best_secs / 60;
            issues.push(VerifyIssue {
                code: "route.duration_mismatch".to_owned(),
                severity: IssueSeverity::Warning,
                message: format!(
                    "declared duration is {declared_mins} min, but Transitous needs {actual_mins} min"
                ),
            });
        }
    }

    // 2. Schedule alignment (for scheduled transit modes).
    if !prefer_direct && let (Some(decl_s), Some(best_s)) = (declared_start, best_start) {
        let shift_mins = decl_s.abs_diff(best_s) / 60;
        if shift_mins > u64::from(req.time_tolerance_mins) {
            schedule_mismatch = true;
            issues.push(VerifyIssue {
                code: "route.schedule_mismatch".to_owned(),
                severity: IssueSeverity::Warning,
                message: format!(
                    "closest Transitous departure is at {} ({shift_mins} min from declared {})",
                    best_departure, req.start
                ),
            });
        }
    }

    // 3. Carriers, compared exactly as timetables name them.
    let declared_carriers: Vec<String> = req
        .carriers
        .iter()
        .filter(|c| !c.trim().is_empty())
        .cloned()
        .collect();
    if !declared_carriers.is_empty() && carriers_match(&declared_carriers, best) == Some(false) {
        service_mismatch = true;
        let found = reported(best, leg_carrier).unwrap_or_default();
        let declared = declared_carriers.join("`, `");
        let hint = match (found.as_slice(), declared_carriers.as_slice()) {
            ([one], [ours]) => format!("`carrier: {{ name: {one}, display: {ours} }}`"),
            _ => "each carrier as `{ name: <Transitous's>, display: <yours> }`".to_owned(),
        };
        issues.push(VerifyIssue {
            code: "route.carrier_mismatch".to_owned(),
            severity: IssueSeverity::Warning,
            message: format!(
                "declared carrier `{declared}` isn't what Transitous names it (`{}`); if it's the same, write {hint}",
                found.join("`, `")
            ),
        });
    }

    // 4. Route/train/bus number, compared exactly as timetables name it.
    if let Some(number) = req.number.as_deref().filter(|s| !s.trim().is_empty())
        && number_matches(number, best) == Some(false)
    {
        service_mismatch = true;
        // Suggest the name the timetable shows; any of its names would match.
        let found = reported(best, |l| l.number.as_deref()).unwrap_or_default();
        let hint = match found.as_slice() {
            [one] => format!("`number: {{ name: {one}, display: {number} }}`"),
            _ => format!("`number: {{ name: <Transitous's>, display: {number} }}`"),
        };
        issues.push(VerifyIssue {
            code: "route.number_mismatch".to_owned(),
            severity: IssueSeverity::Warning,
            message: format!(
                "declared service number `{number}` isn't what Transitous names it (`{}`); if it's the same, write {hint}",
                found.join("`, `")
            ),
        });
    }

    let status = if issues.is_empty() {
        VerifyStatus::Verified
    } else if schedule_mismatch && service_mismatch {
        VerifyStatus::Mismatch
    } else {
        VerifyStatus::Warning
    };

    let alternatives = if status == VerifyStatus::Verified {
        Vec::new()
    } else {
        candidates.into_iter().take(3).collect()
    };

    VerifyRouteResponse {
        status,
        issues,
        alternatives,
        attribution: Some(attribution()),
    }
}

fn score_option(
    opt: &RouteOption,
    req: &VerifyRouteRequest,
    declared_start: Option<i64>,
    declared_duration_secs: u64,
) -> (u8, u8, u8, u64, u64) {
    let number_penalty = u8::from(
        req.number
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty() && number_matches(n, opt) == Some(false)),
    );
    let carrier_penalty =
        u8::from(!req.carriers.is_empty() && carriers_match(&req.carriers, opt) == Some(false));
    let mode_penalty = u8::from(!mode_matches(req.kind, opt));
    let (_, start, secs) = ride(opt);
    let start_diff = match (declared_start, start) {
        (Some(d), Some(o)) => d.abs_diff(o),
        _ => u64::MAX / 2,
    };
    let duration_diff = declared_duration_secs.abs_diff(secs);
    (
        mode_penalty,
        number_penalty,
        carrier_penalty,
        start_diff,
        duration_diff,
    )
}

#[cfg(test)]
mod tests {
    use taac_plugin_api::GeoPoint;

    use super::*;
    use crate::motis::{MotisItinerary, MotisLeg, MotisPlace};

    fn sample_req() -> VerifyRouteRequest {
        VerifyRouteRequest {
            from: GeoPoint {
                lat: 38.7058,
                lon: -9.1445,
                name: Some("Cais do Sodré".into()),
            },
            to: GeoPoint {
                lat: 38.6975,
                lon: -9.2032,
                name: Some("Belém".into()),
            },
            start: "2026-11-30T09:05:00Z".into(),
            end: "2026-11-30T09:15:00Z".into(),
            kind: RouteMode::Train,
            carriers: vec!["CP".into()],
            number: Some("U 19001".into()),
            time_tolerance_mins: 15,
            duration_tolerance_pct: 50,
        }
    }

    fn sample_response(
        start: &str,
        end: &str,
        duration: u64,
        carrier: &str,
        number: &str,
    ) -> MotisPlanResponse {
        MotisPlanResponse {
            itineraries: vec![MotisItinerary {
                duration: Some(duration),
                start_time: start.into(),
                end_time: end.into(),
                transfers: Some(0),
                legs: vec![MotisLeg {
                    mode: "REGIONAL_RAIL".into(),
                    from: MotisPlace {
                        name: Some("Cais do Sodré".into()),
                        lat: 38.7058,
                        lon: -9.1445,
                    },
                    to: MotisPlace {
                        name: Some("Belém".into()),
                        lat: 38.6975,
                        lon: -9.2032,
                    },
                    start_time: start.into(),
                    end_time: end.into(),
                    duration: Some(duration),
                    agency_name: Some(carrier.into()),
                    route_short_name: Some("U".into()),
                    trip_short_name: None,
                    display_name: Some(number.into()),
                    headsign: Some("Cascais".into()),
                }],
            }],
            direct: vec![],
        }
    }

    #[test]
    fn parses_rfc3339_timestamps_with_offsets() {
        let z = parse_rfc3339_unix("2026-11-30T09:00:00Z").unwrap();
        let plus_one = parse_rfc3339_unix("2026-11-30T10:00:00+01:00").unwrap();
        assert_eq!(z, plus_one);
    }

    #[test]
    fn verifies_exact_match() {
        let req = sample_req();
        let resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:15:00Z",
            600,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let result = verify_against_response(&resp, &req, None);
        assert_eq!(result.status, VerifyStatus::Verified);
        assert_eq!(result.issues.len(), 0);
        assert_eq!(result.alternatives.len(), 0);
    }

    #[test]
    fn detects_schedule_and_number_mismatch_with_alternatives() {
        let req = sample_req();
        let resp = sample_response(
            "2026-11-30T10:30:00Z",
            "2026-11-30T10:40:00Z",
            600,
            "Carris",
            "728",
        );
        let result = verify_against_response(&resp, &req, None);
        assert_eq!(result.status, VerifyStatus::Mismatch);
        assert!(
            result
                .issues
                .iter()
                .any(|i| i.code == "route.schedule_mismatch")
        );
        assert!(
            result
                .issues
                .iter()
                .any(|i| i.code == "route.carrier_mismatch")
        );
        assert!(
            result
                .issues
                .iter()
                .any(|i| i.code == "route.number_mismatch")
        );
        assert_eq!(result.alternatives.len(), 1);
    }

    #[test]
    fn handles_far_future_dates_as_out_of_coverage() {
        let mut req = sample_req();
        req.start = "2027-06-15T09:05:00Z".into();
        req.end = "2027-06-15T09:15:00Z".into();
        let empty = MotisPlanResponse {
            itineraries: vec![],
            direct: vec![],
        };
        let now = parse_rfc3339_unix("2026-11-28T12:00:00Z").unwrap();
        let result = verify_against_response(&empty, &req, Some(now));
        assert_eq!(result.status, VerifyStatus::OutOfCoverage);
        assert_eq!(result.issues[0].code, "route.out_of_coverage");
    }

    #[test]
    fn searches_from_before_the_declared_departure() {
        assert_eq!(
            search_time("2026-12-20T11:46:00+09:00", 15),
            "2026-12-20T02:31:00Z"
        );
        // Across midnight and a month boundary.
        assert_eq!(
            search_time("2027-01-01T00:05:00Z", 15),
            "2026-12-31T23:50:00Z"
        );
        assert_eq!(search_time("not a time", 15), "not a time");
    }

    fn issue_codes(result: &VerifyRouteResponse) -> Vec<&str> {
        result.issues.iter().map(|i| i.code.as_str()).collect()
    }

    #[test]
    fn a_number_in_another_script_is_a_different_name() {
        let resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:15:00Z",
            600,
            "JR",
            "ひかり709号",
        );
        let mut req = sample_req();
        req.carriers = vec!["JR".to_owned()];
        req.number = Some("Hikari 709".to_owned());
        let result = verify_against_response(&resp, &req, None);
        assert_eq!(issue_codes(&result), ["route.number_mismatch"]);
        assert!(
            result.issues[0]
                .message
                .contains("`number: { name: ひかり709号, display: Hikari 709 }`"),
            "{}",
            result.issues[0].message
        );

        req.number = Some("ひかり709号".to_owned());
        let result = verify_against_response(&resp, &req, None);
        assert!(result.issues.is_empty(), "{:?}", result.issues);
    }

    #[test]
    fn every_declared_carrier_runs_part_of_the_route() {
        let resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:15:00Z",
            600,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let mut req = sample_req();
        req.carriers = vec!["CP".to_owned(), "Carris".to_owned()];
        let result = verify_against_response(&resp, &req, None);
        assert_eq!(issue_codes(&result), ["route.carrier_mismatch"]);
    }

    #[test]
    fn nothing_reported_means_nothing_to_compare() {
        let resp = sample_response("2026-11-30T09:05:00Z", "2026-11-30T09:15:00Z", 600, "", "");
        let mut req = sample_req();
        req.carriers = vec!["Taxi".to_owned()];
        req.number = None;
        let result = verify_against_response(&resp, &req, None);
        assert!(
            !issue_codes(&result)
                .iter()
                .any(|c| c.ends_with("carrier_mismatch") || c.ends_with("number_mismatch")),
            "{:?}",
            result.issues
        );
    }

    #[test]
    fn the_walks_to_and_from_the_platform_dont_count() {
        let mut resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:16:00Z",
            660,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let walk = |start: &str, end: &str| MotisLeg {
            mode: "WALK".into(),
            from: MotisPlace {
                name: None,
                lat: 38.7058,
                lon: -9.1445,
            },
            to: MotisPlace {
                name: None,
                lat: 38.7058,
                lon: -9.1445,
            },
            start_time: start.into(),
            end_time: end.into(),
            duration: Some(300),
            agency_name: None,
            route_short_name: None,
            trip_short_name: None,
            display_name: None,
            headsign: None,
        };
        let itinerary = &mut resp.itineraries[0];
        itinerary
            .legs
            .insert(0, walk("2026-11-30T08:57:00Z", "2026-11-30T09:05:00Z"));
        itinerary
            .legs
            .push(walk("2026-11-30T09:16:00Z", "2026-11-30T09:24:00Z"));
        itinerary.start_time = "2026-11-30T08:57:00Z".into();
        itinerary.end_time = "2026-11-30T09:24:00Z".into();
        // 27 minutes in all, 11 on the train.
        itinerary.duration = Some(1620);

        let mut req = sample_req();
        req.end = "2026-11-30T09:16:00Z".into();
        let result = verify_against_response(&resp, &req, None);
        assert!(result.issues.is_empty(), "{:?}", result.issues);
    }

    #[test]
    fn only_too_little_time_is_a_duration_mismatch() {
        let mut req = sample_req();
        // Declared 09:05-09:15; the train takes 35 minutes.
        let slow = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:40:00Z",
            2100,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let result = verify_against_response(&slow, &req, None);
        assert!(issue_codes(&result).contains(&"route.duration_mismatch"));

        // Declared 09:05-09:45 for a 10-minute train: slack, not a mistake.
        req.end = "2026-11-30T09:45:00Z".into();
        let quick = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:15:00Z",
            600,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let result = verify_against_response(&quick, &req, None);
        assert!(result.issues.is_empty(), "{:?}", result.issues);
    }

    #[test]
    fn a_walk_isnt_checked_against_a_bus() {
        let mut req = sample_req();
        req.kind = RouteMode::Walk;
        req.carriers.clear();
        req.number = None;
        // Only a train route comes back: there's no walk to compare with.
        let resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:10:00Z",
            300,
            "CP - Comboios de Portugal",
            "U19001",
        );
        let result = verify_against_response(&resp, &req, None);
        assert_eq!(issue_codes(&result), ["route.not_found"]);
    }

    #[test]
    fn a_train_matches_by_its_own_name_too() {
        let mut resp = sample_response(
            "2026-11-30T09:05:00Z",
            "2026-11-30T09:15:00Z",
            600,
            "Tobu Railway",
            "TS",
        );
        resp.itineraries[0].legs[0].trip_short_name = Some("1037 Kegon 37".into());
        let mut req = sample_req();
        req.carriers = vec!["Tobu Railway".to_owned()];
        req.number = Some("Kegon 37".to_owned());
        let result = verify_against_response(&resp, &req, None);
        assert!(result.issues.is_empty(), "{:?}", result.issues);
    }
}
