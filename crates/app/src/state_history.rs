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

/// One stretch of time (UI seconds) a state held, cut to the shown window.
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
    spans.push(StateSpan {
        from: from.max(start),
        to,
        kind,
    });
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

    #[test]
    fn a_state_that_still_holds_has_no_end() {
        let link = link_of(&[(0.0, Link::Reachable), (50.0, Link::Unreachable)]);
        let found = spans(&link, &Trend::default(), 0.0);
        assert_eq!(found[0].to, None);
        assert_eq!(found[0].kind, SpanKind::Unreachable);
    }

    #[test]
    fn spans_are_cut_to_the_window() {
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
                from: 30.0,
                to: Some(40.0),
                kind: SpanKind::Standby
            }]
        );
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
