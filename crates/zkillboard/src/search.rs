//! Finding the first file uploaded since a given time (spec #382 §12.5).
//!
//! Upload times rise with the numbers, so this narrows down between a file
//! uploaded before the mark and one uploaded since, guessing from their
//! times where the mark lies between them. That takes about 10 requests
//! for the 1,800 or so files of 3 hours.

use polarized_core::Timestamp;

/// How many numbers back from the newest file to look first: 3 hours of
/// files on an average day.
const FIRST_STEP: u64 = 1800;

/// A number and when its file was uploaded, if known.
type Upload = (u64, Option<Timestamp>);

#[derive(Debug, Clone)]
pub(crate) struct Search {
    mark: Timestamp,
    newest: Upload,
    /// The highest number known to be from before the mark.
    before: Upload,
    /// The lowest number known to be from since the mark.
    since: Upload,
    /// How much less the mark's distance from `before` and from `since`
    /// counts in a guess: halved each time the other one moves twice
    /// running. Files come faster at some hours than others, and guesses
    /// would otherwise creep up on the mark from one side.
    weights: (f64, f64),
    last: Option<Side>,
}

/// Which side of the mark a file turned out to be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    Since,
}

impl Search {
    /// For the first file since `mark` above `floor`. `newest` is from
    /// since the mark, and above `floor` too.
    pub fn new(mark: Timestamp, newest: Upload, floor: u64) -> Self {
        Self {
            mark,
            newest,
            before: (floor, None),
            since: newest,
            weights: (1.0, 1.0),
            last: None,
        }
    }

    /// The number whose upload time to look up next, or the answer.
    pub fn next(&self) -> Result<u64, u64> {
        let (before, since) = (self.before.0, self.since.0);
        if since - before <= 1 {
            return Err(since);
        }
        let guess = self.guess().unwrap_or(before + (since - before) / 2);
        Ok(guess.clamp(before + 1, since - 1))
    }

    /// Notes that `number`'s file was uploaded at `uploaded_at`. One that
    /// doesn't say counts as since the mark: starting early loses nothing.
    pub fn uploaded(&mut self, number: u64, uploaded_at: Option<Timestamp>) {
        if uploaded_at.is_some_and(|at| at < self.mark) {
            self.is_before(number, uploaded_at);
        } else {
            self.since = (number, uploaded_at);
            self.weights.1 = 1.0;
            if self.last == Some(Side::Since) {
                self.weights.0 /= 2.0;
            }
            self.last = Some(Side::Since);
        }
    }

    /// Notes that `number` has no file any more: it is older than files are
    /// kept, and so than the mark.
    pub fn missing(&mut self, number: u64) {
        self.is_before(number, None);
    }

    fn is_before(&mut self, number: u64, uploaded_at: Option<Timestamp>) {
        self.before = (number, uploaded_at);
        self.weights.0 = 1.0;
        if self.last == Some(Side::Before) {
            self.weights.1 /= 2.0;
        }
        self.last = Some(Side::Before);
    }

    /// Where the mark lies if files came at an even pace. `None` if there
    /// is nothing to go by, or the last guess overshot the files there are.
    fn guess(&self) -> Option<u64> {
        let (since, since_at) = (self.since.0, self.since.1?);
        let past_mark = millis(self.mark, since_at);
        if let (before, Some(before_at)) = self.before {
            let to_mark = millis(before_at, self.mark) * self.weights.0;
            let past_mark = past_mark * self.weights.1;
            let share = to_mark / (to_mark + past_mark);
            return Some(before + ((since - before) as f64 * share).round() as u64);
        }
        if self.last == Some(Side::Before) {
            return None;
        }
        if since == self.newest.0 {
            return Some(since.saturating_sub(FIRST_STEP));
        }
        // A little further than it takes at the pace so far, to land before
        // the mark.
        let took = millis(since_at, self.newest.1?).max(1.0);
        let pace = (self.newest.0 - since) as f64 / took;
        Some(since.saturating_sub((1.2 * past_mark * pace) as u64))
    }
}

/// The milliseconds from `from` to `to`.
fn millis(from: Timestamp, to: Timestamp) -> f64 {
    to.0 as f64 - from.0 as f64
}
