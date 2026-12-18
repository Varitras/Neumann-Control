//! The writes of this session, newest last: one entry per user action, each change of it
//! revertible on its own. Lives only as long as the app runs.

use std::collections::VecDeque;

use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use crate::state::SpeakerKey;

/// A session that runs for days still keeps a bounded list.
pub const HISTORY_LIMIT: usize = 500;

/// The wall clock time of an entry, as the user reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockTime {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// One write to one speaker.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub speaker: SpeakerKey,
    pub path: SscPath,
    /// `None` when the speaker had not reported the value: such a change cannot be taken back.
    pub before: Option<Value>,
    pub after: Value,
    pub taken_back: bool,
    /// The speaker's number for the write, to follow its answer.
    pub write: Option<u64>,
    /// The speaker refused the write, or never got it: there is nothing to take back.
    pub refused: bool,
}

/// Everything one user action wrote: a gesture, a group move, a linked write.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub clock: ClockTime,
    pub changes: Vec<Change>,
    /// The entry this one took back.
    pub takes_back: Option<u64>,
}

#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    next_id: u64,
}

impl History {
    /// The speaker's key changed (its serial became known): its changes go with it.
    pub fn rename_speaker(&mut self, before: &SpeakerKey, after: &SpeakerKey) {
        let changes = self.entries.iter_mut().flat_map(|entry| &mut entry.changes);
        for change in changes.filter(|change| change.speaker == *before) {
            change.speaker = after.clone();
        }
    }

    /// Adds the changes of one action as an entry (what `logic` or the drawing of a frame
    /// wrote); none adds nothing.
    pub fn push(
        &mut self,
        clock: ClockTime,
        changes: Vec<Change>,
        takes_back: Option<u64>,
    ) -> Option<u64> {
        if changes.is_empty() {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push_back(Entry {
            id,
            clock,
            changes,
            takes_back,
        });
        if self.entries.len() > HISTORY_LIMIT {
            self.entries.pop_front();
        }
        Some(id)
    }

    /// Newest first, as the history window lists them.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry at `place` in the newest-first order, without walking the others.
    pub fn newest(&self, place: usize) -> Option<&Entry> {
        let index = self.entries.len().checked_sub(place + 1)?;
        self.entries.get(index)
    }

    pub fn entry(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The newest entry with a change that can still be taken back: what Ctrl+Z takes back.
    pub fn newest_open(&self) -> Option<u64> {
        self.newest_open_where(|_| true)
    }

    /// Like `newest_open`, among the entries `keep` accepts (the EQ window's undo).
    pub fn newest_open_where(&self, keep: impl Fn(&Entry) -> bool) -> Option<u64> {
        self.entries()
            .find(|entry| entry.changes.iter().any(is_open) && keep(entry))
            .map(|entry| entry.id)
    }

    pub fn mark_taken_back(&mut self, id: u64, change: usize) {
        if let Some(change) = self.change_mut(id, change) {
            change.taken_back = true;
        }
    }

    /// A take-back the speaker refused did not happen: the change can be taken back again.
    pub fn reopen(&mut self, id: u64, change: usize) {
        if let Some(change) = self.change_mut(id, change) {
            change.taken_back = false;
        }
    }

    /// The change that `write` to `speaker` made did not happen.
    pub fn mark_refused(&mut self, speaker: &SpeakerKey, write: u64) {
        let changes = self.entries.iter_mut().flat_map(|entry| &mut entry.changes);
        for change in changes {
            if change.speaker == *speaker && change.write == Some(write) {
                change.refused = true;
            }
        }
    }

    /// Write `write` did not leave what it sent while the writes `later` to its path, oldest
    /// first, were on their way. Each took the sent value as its value before, which the speaker
    /// never held: they take what it `confirmed` instead, or for a refused write that write's
    /// own value before, place by place for an array, each place by the first of them that
    /// wrote it.
    pub fn pass_on_before(
        &mut self,
        speaker: &SpeakerKey,
        write: u64,
        later: &[u64],
        confirmed: Option<&Value>,
    ) {
        let source = self
            .entries
            .iter()
            .flat_map(|entry| &entry.changes)
            .find(|change| change.speaker == *speaker && change.write == Some(write))
            .cloned();
        let Some(mut source) = source else {
            return;
        };
        if let Some(confirmed) = confirmed {
            source.before = Some(confirmed.clone());
        }
        let mut open = given_places(&source.after);
        for write in later {
            if open.is_empty() {
                return;
            }
            let mut changes = self.entries.iter_mut().flat_map(|entry| &mut entry.changes);
            let found =
                changes.find(|change| change.speaker == *speaker && change.write == Some(*write));
            if let Some(change) = found {
                change.before = before_from(&source, change, &mut open);
            }
        }
    }

    fn change_mut(&mut self, id: u64, change: usize) -> Option<&mut Change> {
        let entry = self.entries.iter_mut().find(|entry| entry.id == id)?;
        entry.changes.get_mut(change)
    }
}

/// The places a write gave: an array's entries that are not `null`, or the one place of any
/// other value.
fn given_places(value: &Value) -> Vec<usize> {
    let Some(entries) = value.as_array() else {
        return vec![0];
    };
    let given = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.is_null());
    given.map(|(place, _)| place).collect()
}

/// `change`'s value before, once the places in `open` it wrote take `source`'s value before
/// instead; those places leave `open`. Unknown where `source`'s value before is.
fn before_from(source: &Change, change: &Change, open: &mut Vec<usize>) -> Option<Value> {
    let arrays = (source.after.as_array(), change.after.as_array());
    let (Some(refused), Some(written)) = arrays else {
        open.clear();
        let both_whole = arrays.0.is_none() && arrays.1.is_none();
        return both_whole.then(|| source.before.clone()).flatten();
    };
    if refused.len() != written.len() {
        open.clear();
        return None;
    }
    let taken: Vec<usize> = open
        .iter()
        .copied()
        .filter(|place| !written[*place].is_null())
        .collect();
    open.retain(|place| !taken.contains(place));
    if taken.is_empty() {
        return change.before.clone();
    }
    let source_before = source.before.as_ref().and_then(Value::as_array)?;
    let mut before = change.before.as_ref().and_then(Value::as_array)?.clone();
    for place in taken {
        let value = source_before.get(place).filter(|value| !value.is_null())?;
        *before.get_mut(place)? = value.clone();
    }
    Some(Value::Array(before))
}

/// Whether the speaker's latest value (`SpeakerState::latest`) is another than the change at
/// `index` of an entry's `changes` wrote, where no later change of the entry wrote over it. A
/// value it has not reported is no reason to ask: the write policy decides about that speaker
/// anyway.
pub fn changed_since(
    changes: &[Change],
    index: usize,
    latest: Option<&Value>,
    step: Option<f64>,
) -> bool {
    let left = left_by_later(changes, index);
    is_given(&left) && latest.is_some_and(|latest| !same_value(latest, &left, step))
}

/// Why an entry without an open change is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    TakenBack,
    NotWritten,
    /// Some changes were not written, the others are taken back.
    PartlyNotWritten,
    /// A change whose value before the speaker had not reported.
    BeforeUnknown,
}

pub fn closed_because(changes: &[Change]) -> Closed {
    let all = |test: fn(&Change) -> bool| changes.iter().all(test);
    if all(|change| change.taken_back) {
        return Closed::TakenBack;
    }
    if all(|change| change.refused) {
        return Closed::NotWritten;
    }
    if all(|change| change.refused || change.taken_back) {
        return Closed::PartlyNotWritten;
    }
    Closed::BeforeUnknown
}

pub fn is_open(change: &Change) -> bool {
    !change.taken_back && !change.refused && change.before.is_some()
}

/// Whether a reported value still is the written one: numbers within half a catalog step (the
/// speaker may report 84 for a written 84.0, or round to its own grid), anything else exactly.
/// A written array counts only where it gave a value: its `null` places were not written.
pub fn same_value(reported: &Value, written: &Value, step: Option<f64>) -> bool {
    if let (Some(reported), Some(written)) = (reported.as_array(), written.as_array()) {
        return reported.len() == written.len()
            && reported.iter().zip(written).all(|(reported, written)| {
                written.is_null() || same_value(reported, written, step)
            });
    }
    let (Some(reported_number), Some(written_number)) = (reported.as_f64(), written.as_f64())
    else {
        return reported == written;
    };
    let tolerance = step.map_or(0.0, |step| step / 2.0);
    (reported_number - written_number).abs() < tolerance || reported_number == written_number
}

/// What the speaker holds after `written` arrived: an array write with `null` places keeps the
/// entries of `base` there.
pub fn merged(base: Option<&Value>, written: &Value) -> Value {
    let (Some(base), Some(given)) = (base.and_then(Value::as_array), written.as_array()) else {
        return written.clone();
    };
    if base.len() != given.len() {
        return written.clone();
    }
    let entries = base.iter().zip(given).map(|(held, given)| {
        if given.is_null() {
            held.clone()
        } else {
            given.clone()
        }
    });
    Value::Array(entries.collect())
}

/// What the change at `index` still says once the later open changes of its entry to the same
/// setting were written: `null` where they gave a value, `null` altogether for a value that is
/// not an array or does not line up. One action can write a setting twice (a held field and a
/// click on its neighbour), and only what the last write left is to be found on the speaker.
fn left_by_later(changes: &[Change], index: usize) -> Value {
    let change = &changes[index];
    let later = changes[index + 1..].iter().filter(|later| {
        is_open(later) && later.speaker == change.speaker && later.path == change.path
    });
    later.fold(change.after.clone(), |left, later| {
        let (Some(left), Some(given)) = (left.as_array(), later.after.as_array()) else {
            return Value::Null;
        };
        if left.len() != given.len() {
            return Value::Null;
        }
        let entries = left
            .iter()
            .zip(given)
            .map(|(left, given)| match given.is_null() {
                true => left.clone(),
                false => Value::Null,
            });
        Value::Array(entries.collect())
    })
}

/// The part of `before` that `after` overwrites, in the same `null` form, so taking a band
/// write back touches that band only; all of `before` when the places do not line up.
pub fn matching(before: &Value, after: &Value) -> Value {
    let (Some(held), Some(given)) = (before.as_array(), after.as_array()) else {
        return before.clone();
    };
    if held.len() != given.len() {
        return before.clone();
    }
    let entries = held.iter().zip(given).map(|(held, given)| {
        if given.is_null() {
            Value::Null
        } else {
            held.clone()
        }
    });
    Value::Array(entries.collect())
}

/// Whether a value says anything: not `null`, and an array with at least one entry given.
pub fn is_given(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(entries) => entries.iter().any(|entry| !entry.is_null()),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use crate::paths;

    const NOON: ClockTime = ClockTime {
        hour: 12,
        minute: 0,
        second: 0,
    };

    fn change(before: Option<Value>, after: Value) -> Change {
        Change {
            speaker: SpeakerKey::Serial("SIM0001234".to_owned()),
            path: paths::path(paths::OUTPUT_LEVEL),
            before,
            after,
            taken_back: false,
            write: None,
            refused: false,
        }
    }

    /// A refused list write and a later whole-value write of the same path do not match up:
    /// the later one's value before is unknown, not the list's.
    #[test]
    fn a_refused_list_write_passes_nothing_to_a_later_whole_value() {
        let mut history = History::default();
        let key = SpeakerKey::Serial("SIM0001234".to_owned());
        let written = |write, before, after| Change {
            write: Some(write),
            ..change(Some(before), after)
        };
        history.push(NOON, vec![written(1, json!([0, 0]), json!([1, 1]))], None);
        history.push(NOON, vec![written(2, json!(5), json!(7))], None);
        history.pass_on_before(&key, 1, &[2], None);
        assert_eq!(history.newest(0).unwrap().changes[0].before, None);
    }

    #[test]
    fn a_history_is_empty_until_its_first_entry() {
        let mut history = History::default();
        assert!(history.is_empty());
        history.push(NOON, vec![change(Some(json!(80.0)), json!(70.0))], None);
        assert!(!history.is_empty());
    }

    #[test]
    fn only_null_and_lists_of_null_say_nothing() {
        assert!(!is_given(&json!(null)));
        assert!(!is_given(&json!([null, null])));
        assert!(is_given(&json!([null, 1])));
        assert!(is_given(&json!(0)));
    }

    /// Within half a step is the same value; half a step off is another.
    #[test]
    fn half_a_step_off_is_another_value() {
        assert!(!same_value(&json!(84.0), &json!(84.3), Some(0.5)));
        assert!(!same_value(&json!(84.0), &json!(84.25), Some(0.5)));
        assert!(same_value(&json!(84.0), &json!(84.2), Some(0.5)));
    }

    /// The speaker refused a write of places 0 and 1 while two later writes were on their way:
    /// place 1's value before goes to the first later write of it, place 0's to the second,
    /// and place 2 keeps the value before the first later write found.
    #[test]
    fn a_refused_write_passes_its_values_before_on_place_by_place() {
        let mut history = History::default();
        let key = SpeakerKey::Serial("SIM0001234".to_owned());
        let written = |write, before, after| Change {
            write: Some(write),
            ..change(Some(before), after)
        };
        let changes = [
            written(1, json!([0, 0, null]), json!([1, 1, null])),
            written(2, json!([null, 1, 0]), json!([null, 2, 2])),
            written(3, json!([1, null, null]), json!([3, null, null])),
        ];
        for change in changes {
            history.push(NOON, vec![change], None);
        }
        history.pass_on_before(&key, 1, &[2, 3], None);
        let before = |place| history.newest(place).unwrap().changes[0].before.clone();
        assert_eq!(before(1), Some(json!([null, 0, 0])));
        assert_eq!(before(0), Some(json!([0, null, null])));
    }

    /// A scalar refused with its value before unknown: the next write's value before is unknown
    /// too, so it cannot be taken back.
    #[test]
    fn a_refused_write_with_an_unknown_value_before_passes_that_on() {
        let mut history = History::default();
        let key = SpeakerKey::Serial("SIM0001234".to_owned());
        let refused = Change {
            write: Some(1),
            ..change(None, json!(2.0))
        };
        let next = Change {
            write: Some(2),
            ..change(Some(json!(2.0)), json!(3.0))
        };
        history.push(NOON, vec![refused], None);
        history.push(NOON, vec![next], None);
        history.pass_on_before(&key, 1, &[2], None);
        assert_eq!(history.newest(0).unwrap().changes[0].before, None);
    }

    /// Why a closed entry cannot be taken back, from what became of each change: a group
    /// action with one member refused and the other taken back since is closed with both
    /// values before known.
    #[test]
    fn a_closed_entry_says_what_became_of_its_changes() {
        let taken_back = Change {
            taken_back: true,
            ..change(Some(json!(1.0)), json!(2.0))
        };
        let refused = Change {
            refused: true,
            ..change(Some(json!(1.0)), json!(2.0))
        };
        let unknown = change(None, json!(2.0));
        let cases = [
            (vec![taken_back.clone()], Closed::TakenBack),
            (vec![refused.clone()], Closed::NotWritten),
            (
                vec![refused.clone(), taken_back.clone()],
                Closed::PartlyNotWritten,
            ),
            (vec![unknown, taken_back], Closed::BeforeUnknown),
        ];
        for (changes, expected) in cases {
            assert_eq!(closed_because(&changes), expected, "{changes:?}");
        }
    }

    #[test]
    fn empty_frames_make_no_entry() {
        let mut history = History::default();
        assert_eq!(history.push(NOON, Vec::new(), None), None);
        assert_eq!(history.entries().count(), 0);
    }

    #[test]
    fn entries_come_newest_first() {
        let mut history = History::default();
        let first = history.push(NOON, vec![change(Some(json!(80)), json!(84))], None);
        let second = history.push(NOON, vec![change(Some(json!(84)), json!(90))], first);
        let ids: Vec<u64> = history.entries().map(|entry| entry.id).collect();
        assert_eq!(ids, vec![second.unwrap(), first.unwrap()]);
        assert_eq!(history.entry(second.unwrap()).unwrap().takes_back, first);
    }

    #[test]
    fn entries_are_found_by_their_place_newest_first() {
        let mut history = History::default();
        let first = history.push(NOON, vec![change(Some(json!(1)), json!(2))], None);
        let second = history.push(NOON, vec![change(Some(json!(2)), json!(3))], None);
        assert_eq!(history.len(), 2);
        assert_eq!(history.newest(0).map(|entry| entry.id), second);
        assert_eq!(history.newest(1).map(|entry| entry.id), first);
        assert!(history.newest(2).is_none());
    }

    #[test]
    fn the_oldest_entry_drops_out_at_the_limit() {
        let mut history = History::default();
        let first = history.push(NOON, vec![change(Some(json!(1)), json!(2))], None);
        for _ in 0..HISTORY_LIMIT {
            history.push(NOON, vec![change(Some(json!(1)), json!(2))], None);
        }
        assert_eq!(history.entries().count(), HISTORY_LIMIT);
        assert!(history.entry(first.unwrap()).is_none());
    }

    #[test]
    fn newest_open_skips_taken_back_and_unknown_before() {
        let mut history = History::default();
        let known = history.push(NOON, vec![change(Some(json!(80)), json!(84))], None);
        let unknown = history.push(NOON, vec![change(None, json!(84))], None);
        assert_eq!(history.newest_open(), known);
        assert!(!is_open(
            &history.entry(unknown.unwrap()).unwrap().changes[0]
        ));
        history.mark_taken_back(known.unwrap(), 0);
        assert_eq!(history.newest_open(), None);
    }

    #[test]
    fn newest_open_where_skips_entries_it_does_not_keep() {
        let mut history = History::default();
        let older = history.push(NOON, vec![change(Some(json!(1)), json!(2))], None);
        let newer = history.push(NOON, vec![change(Some(json!(80)), json!(84))], None);
        let kept = |entry: &Entry| entry.changes[0].after == json!(2);
        assert_eq!(history.newest_open_where(kept), older);
        history.mark_taken_back(older.unwrap(), 0);
        assert_eq!(history.newest_open_where(kept), None);
        assert_eq!(history.newest_open_where(|_| true), newer);
    }

    #[test]
    fn a_change_counts_as_changed_since_only_when_the_speaker_reports_another_value() {
        let written = [change(Some(json!(80.0)), json!(84.0))];
        assert!(!changed_since(&written, 0, Some(&json!(84)), Some(0.5)));
        assert!(changed_since(&written, 0, Some(&json!(78.0)), Some(0.5)));
        assert!(!changed_since(&written, 0, None, Some(0.5)));
    }

    /// Only what the last write of one action to a setting left is on the speaker: the first
    /// write is not "changed since" for the second.
    #[test]
    fn a_change_written_over_in_its_own_entry_is_compared_where_it_still_counts() {
        let mix = [
            change(Some(json!([-100.0, -6.0])), json!([0.0, -6.0])),
            change(Some(json!([0.0, -6.0])), json!([0.0, -6.5])),
        ];
        let now = json!([0.0, -6.5]);
        assert!(!changed_since(&mix, 0, Some(&now), Some(0.5)));
        assert!(!changed_since(&mix, 1, Some(&now), Some(0.5)));
        let bands = [
            change(Some(json!([1.0, 2.0])), json!([5.0, null])),
            change(Some(json!([5.0, 2.0])), json!([null, 6.0])),
        ];
        assert!(changed_since(&bands, 0, Some(&json!([9.0, 6.0])), None));
        assert!(!changed_since(&bands, 0, Some(&json!([5.0, 6.0])), None));
    }

    #[test]
    fn merged_keeps_other_bands() {
        let base = json!([1.0, 2.0, 3.0]);
        assert_eq!(
            merged(Some(&base), &json!([null, 5.0, null])),
            json!([1.0, 5.0, 3.0])
        );
        assert_eq!(merged(None, &json!([null, 5.0])), json!([null, 5.0]));
        assert_eq!(merged(Some(&json!(1.0)), &json!(2.0)), json!(2.0));
    }

    #[test]
    fn matching_takes_the_written_places() {
        let before = json!([1.0, 2.0, 3.0]);
        assert_eq!(
            matching(&before, &json!([null, 5.0, null])),
            json!([null, 2.0, null])
        );
        assert_eq!(matching(&json!(80.0), &json!(84.0)), json!(80.0));
    }

    /// The speaker reported another band count than the app wrote: the places do not line up,
    /// so the take-back writes back everything the speaker held, as `merged` keeps the write.
    #[test]
    fn arrays_of_another_length_are_taken_whole() {
        let before = json!([1.0, 2.0]);
        let after = json!([null, 5.0, null]);
        assert_eq!(matching(&before, &after), before);
        assert_eq!(merged(Some(&before), &after), after);
    }

    #[test]
    fn same_value_ignores_null_places() {
        let reported = json!([9.0, 5.0, 7.0]);
        assert!(same_value(&reported, &json!([null, 5.0, null]), None));
        assert!(!same_value(&reported, &json!([null, 6.0, null]), None));
    }

    #[test]
    fn numbers_within_half_a_step_are_the_same() {
        assert!(same_value(&json!(84), &json!(84.0), Some(0.5)));
        assert!(same_value(&json!(84.0), &json!(84.2), Some(0.5)));
        assert!(!same_value(&json!(84.0), &json!(84.5), Some(0.5)));
        assert!(!same_value(&json!(84.0), &json!(84.2), None));
        assert!(same_value(&json!(true), &json!(true), None));
        assert!(!same_value(&json!("a"), &json!("b"), Some(1.0)));
    }
}
