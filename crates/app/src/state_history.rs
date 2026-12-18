//! What the device panel's state history shows, from the speaker's trends: spans of warnings,
//! standby and unreachable, what held at a moment, and the wall clock time of a moment.

use crate::history::ClockTime;
use crate::link::Link;
use crate::trend::{Trend, TrendPoint};

#[derive(Clone, Debug, PartialEq)]
pub enum SpanKind {
    /// The warnings as the speaker reported them.
    Warning(Vec<String>),
    Standby,
    Unreachable,
}

/// One stretch of time (UI seconds) a state held that reaches into the shown window, with its
/// real start (the band cuts it at the window's edge, the list tells since when).
#[derive(Clone, Debug, PartialEq)]
pub struct StateSpan {
    pub from: f64,
    /// `None` while it still holds.
    pub to: Option<f64>,
    pub kind: SpanKind,
}

/// What held at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateAt {
    pub link: Option<Link>,
    pub warnings: Vec<String>,
}

/// Every warning, standby and unreachable span that reaches into the window from `start`,
/// oldest first.
pub fn spans(link: &Trend<Link>, warnings: &Trend<Vec<String>>, start: f64) -> Vec<StateSpan> {
    let mut spans = Vec::new();
    let link_points: Vec<&TrendPoint<Link>> = link.points().collect();
    for (index, point) in link_points.iter().enumerate() {
        let kind = match point.value {
            Some(Link::Standby) => SpanKind::Standby,
            Some(Link::Unreachable) => SpanKind::Unreachable,
            _ => continue,
        };
        let to = link_points.get(index + 1).map(|next| next.time);
        push_in_window(&mut spans, point.time, to, kind, start);
    }
    let warning_points: Vec<&TrendPoint<Vec<String>>> = warnings.points().collect();
    for (index, point) in warning_points.iter().enumerate() {
        let Some(active) = point.value.as_ref().filter(|active| !active.is_empty()) else {
            continue;
        };
        let to = warning_points.get(index + 1).map(|next| next.time);
        let kind = SpanKind::Warning(active.clone());
        push_in_window(&mut spans, point.time, to, kind, start);
    }
    spans.sort_by(|left, right| left.from.total_cmp(&right.from));
    spans
}

/// Where the speaker was reachable, from `start` on, as (from, until) with `None` while it
/// still is; before the history begins nothing is known.
pub fn reachable(link: &Trend<Link>, start: f64) -> Vec<(f64, Option<f64>)> {
    let points: Vec<&TrendPoint<Link>> = link.points().collect();
    points
        .iter()
        .enumerate()
        .filter(|(_, point)| point.value == Some(Link::Reachable))
        .map(|(index, point)| (point.time, points.get(index + 1).map(|next| next.time)))
        .filter(|(_, to)| to.is_none_or(|to| to > start))
        .collect()
}

fn push_in_window(
    spans: &mut Vec<StateSpan>,
    from: f64,
    to: Option<f64>,
    kind: SpanKind,
    start: f64,
) {
    let ended_before = to.is_some_and(|to| to <= start);
    if ended_before {
        return;
    }
    spans.push(StateSpan { from, to, kind });
}

/// The event list's newest rows.
const EVENT_ROWS: usize = 8;
/// An event this long shows its end too, a shorter one only its start.
const RANGE_FROM_SECONDS: f64 = 300.0;

/// One row of the event list.
#[derive(Clone, Debug, PartialEq)]
pub struct EventRow {
    pub from: f64,
    /// `None` while it still holds.
    pub to: Option<f64>,
    pub lasted: f64,
    pub with_end: bool,
    pub kind: SpanKind,
}

/// The event list: the spans newest first, at most `EVENT_ROWS`.
pub fn event_rows(spans: &[StateSpan], now: f64) -> Vec<EventRow> {
    spans
        .iter()
        .rev()
        .take(EVENT_ROWS)
        .map(|span| {
            let lasted = span.to.unwrap_or(now) - span.from;
            EventRow {
                from: span.from,
                to: span.to,
                lasted,
                with_end: lasted >= RANGE_FROM_SECONDS,
                kind: span.kind.clone(),
            }
        })
        .collect()
}

pub fn state_at(link: &Trend<Link>, warnings: &Trend<Vec<String>>, time: f64) -> StateAt {
    StateAt {
        link: link.value_at(time).copied(),
        warnings: warnings.value_at(time).cloned().unwrap_or_default(),
    }
}

/// The wall clock time of `time` (UI seconds), from the wall clock at `now`.
pub fn clock_at(wall_now: time::OffsetDateTime, now: f64, time: f64) -> ClockTime {
    let then = wall_now - time::Duration::seconds_f64((now - time).max(0.0));
    ClockTime {
        hour: then.hour(),
        minute: then.minute(),
        second: then.second(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warnings_of(points: &[(f64, &[&str])]) -> Trend<Vec<String>> {
        let mut trend = Trend::default();
        for (time, active) in points {
            let active = active.iter().map(|text| (*text).to_owned()).collect();
            trend.record(*time, Some(active));
        }
        trend
    }

    fn link_of(points: &[(f64, Link)]) -> Trend<Link> {
        let mut trend = Trend::default();
        for (time, link) in points {
            trend.record(*time, Some(*link));
        }
        trend
    }

    #[test]
    fn spans_come_from_the_link_and_the_warnings_oldest_first() {
        let link = link_of(&[
            (0.0, Link::Reachable),
            (100.0, Link::Standby),
            (400.0, Link::Reachable),
        ]);
        let warnings = warnings_of(&[(0.0, &[]), (500.0, &["HOT"]), (560.0, &[])]);
        assert_eq!(
            spans(&link, &warnings, 0.0),
            [
                StateSpan {
                    from: 100.0,
                    to: Some(400.0),
                    kind: SpanKind::Standby
                },
                StateSpan {
                    from: 500.0,
                    to: Some(560.0),
                    kind: SpanKind::Warning(vec!["HOT".to_owned()])
                },
            ]
        );
    }

    #[test]
    fn a_warning_before_a_standby_comes_first() {
        let link = link_of(&[(0.0, Link::Reachable), (100.0, Link::Standby)]);
        let warnings = warnings_of(&[(0.0, &[]), (20.0, &["HOT"]), (30.0, &[])]);
        let kinds: Vec<SpanKind> = spans(&link, &warnings, 0.0)
            .into_iter()
            .map(|span| span.kind)
            .collect();
        assert_eq!(
            kinds,
            [SpanKind::Warning(vec!["HOT".to_owned()]), SpanKind::Standby]
        );
    }

    /// The band is green only where the speaker was known reachable: not before the history
    /// begins, not while it was unreachable or in standby.
    #[test]
    fn the_reachable_stretches_are_where_the_link_held_reachable() {
        let link = link_of(&[
            (10.0, Link::Reachable),
            (40.0, Link::Unreachable),
            (60.0, Link::Reachable),
            (80.0, Link::Standby),
            (90.0, Link::Reachable),
        ]);
        assert_eq!(
            reachable(&link, 50.0),
            vec![(60.0, Some(80.0)), (90.0, None)]
        );
        assert_eq!(reachable(&link, 0.0)[0], (10.0, Some(40.0)));
        assert!(reachable(&Trend::default(), 0.0).is_empty());
    }

    #[test]
    fn a_state_that_still_holds_has_no_end() {
        let link = link_of(&[(0.0, Link::Reachable), (50.0, Link::Unreachable)]);
        let found = spans(&link, &Trend::default(), 0.0);
        assert_eq!(found[0].to, None);
        assert_eq!(found[0].kind, SpanKind::Unreachable);
    }

    /// A span that began before the window keeps its real start: the list says since when; only
    /// the band cuts it at its edge.
    #[test]
    fn a_span_reaching_into_the_window_keeps_its_start() {
        let link = link_of(&[
            (0.0, Link::Unreachable),
            (10.0, Link::Reachable),
            (20.0, Link::Standby),
            (40.0, Link::Reachable),
        ]);
        let found = spans(&link, &Trend::default(), 30.0);
        assert_eq!(
            found,
            [StateSpan {
                from: 20.0,
                to: Some(40.0),
                kind: SpanKind::Standby
            }]
        );
    }

    fn span(from: f64, to: Option<f64>) -> StateSpan {
        StateSpan {
            from,
            to,
            kind: SpanKind::Unreachable,
        }
    }

    #[test]
    fn events_come_newest_first_and_at_most_eight() {
        let spans: Vec<StateSpan> = (0..10)
            .map(|index| {
                span(
                    f64::from(index) * 100.0,
                    Some(f64::from(index) * 100.0 + 10.0),
                )
            })
            .collect();
        let rows = event_rows(&spans, 2000.0);
        let starts: Vec<f64> = rows.iter().map(|row| row.from).collect();
        assert_eq!(
            starts,
            [900.0, 800.0, 700.0, 600.0, 500.0, 400.0, 300.0, 200.0]
        );
    }

    #[test]
    fn a_long_event_shows_its_end_a_short_one_only_its_start() {
        let rows = event_rows(
            &[span(0.0, Some(299.0)), span(1000.0, Some(1300.0))],
            2000.0,
        );
        assert!(rows[0].with_end);
        assert_eq!(rows[0].lasted, 300.0);
        assert!(!rows[1].with_end);
    }

    #[test]
    fn an_ongoing_event_lasts_until_now() {
        let rows = event_rows(&[span(100.0, None)], 160.0);
        assert_eq!(rows[0].to, None);
        assert_eq!(rows[0].lasted, 60.0);
    }

    #[test]
    fn inside_a_warning_its_texts_are_known() {
        let warnings = warnings_of(&[(0.0, &[]), (10.0, &["HOT", "LIMIT"])]);
        let link = link_of(&[(0.0, Link::Reachable)]);
        let at = state_at(&link, &warnings, 12.0);
        assert_eq!(at.link, Some(Link::Reachable));
        assert_eq!(at.warnings, ["HOT", "LIMIT"]);
    }

    #[test]
    fn a_time_before_midnight_reads_as_the_evening_before() {
        let date = time::Date::from_calendar_date(2026, time::Month::December, 18).unwrap();
        let wall_now = date.with_hms(0, 10, 0).unwrap().assume_utc();
        let clock = clock_at(wall_now, 1000.0, 1000.0 - 20.0 * 60.0);
        assert_eq!((clock.hour, clock.minute, clock.second), (23, 50, 0));
    }
}
