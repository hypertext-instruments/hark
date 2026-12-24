//! Finds chains of entries that follow each other in time.

use hark_har::time::Time;

/// An entry's place in time. `->` orders by start time, and by index where those are equal.
pub(crate) type Moment = (Time, usize);

/// The first chain with one entry from each step, each after the one before, and at most
/// `within` milliseconds from first to last.
///
/// "First" means with the earliest first entry, and after it the earliest entry that fits
/// each step. Taking the earliest also gives the shortest chain from that first entry, so
/// no chain within the limit is missed. Each step MUST be sorted.
pub(crate) fn first_chain(steps: &[Vec<Moment>], within: Option<f64>) -> Option<Vec<usize>> {
    let (firsts, rest) = steps.split_first()?;
    // A later first entry never needs an earlier one in any other step, so these only move
    // forward and the search is linear.
    let mut positions = vec![0; rest.len()];
    for first in firsts {
        let mut chain = vec![first.1];
        let mut last = *first;
        for (step, position) in rest.iter().zip(&mut positions) {
            while step.get(*position)? <= &last {
                *position += 1;
            }
            last = step[*position];
            chain.push(last.1);
        }
        if within.is_none_or(|within| last.0.since(first.0).as_f64() <= within) {
            return Some(chain);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moments(items: &[(u32, usize)]) -> Vec<Moment> {
        let time = |second: u32| {
            let text = format!("2026-01-01T00:{:02}:{:02}Z", second / 60, second % 60);
            Time::parse(text.as_bytes()).unwrap()
        };
        let mut moments: Vec<_> = items.iter().map(|&(s, index)| (time(s), index)).collect();
        moments.sort_unstable();
        moments
    }

    #[test]
    fn a_set_can_appear_more_than_once() {
        let failed = moments(&[(0, 0), (1, 1), (2, 2)]);
        let success = moments(&[(3, 3)]);
        let steps = [
            failed.clone(),
            failed.clone(),
            failed.clone(),
            success.clone(),
        ];
        assert_eq!(first_chain(&steps, None), Some(vec![0, 1, 2, 3]));
        let steps = [
            failed.clone(),
            failed.clone(),
            failed.clone(),
            failed,
            success,
        ];
        assert_eq!(first_chain(&steps, None), None);
    }

    #[test]
    fn the_limit_is_inclusive_and_later_chains_are_tried() {
        let a = moments(&[(0, 0), (50, 1)]);
        let b = moments(&[(55, 2)]);
        let steps = [a, b];
        assert_eq!(first_chain(&steps, Some(55_000.0)), Some(vec![0, 2]));
        assert_eq!(first_chain(&steps, Some(5_000.0)), Some(vec![1, 2]));
        assert_eq!(first_chain(&steps, Some(4_999.0)), None);
    }

    #[test]
    fn the_index_breaks_ties() {
        let a = moments(&[(0, 5)]);
        assert_eq!(
            first_chain(&[a.clone(), moments(&[(0, 6)])], None),
            Some(vec![5, 6])
        );
        assert_eq!(first_chain(&[a.clone(), moments(&[(0, 4)])], None), None);
        assert_eq!(first_chain(&[a.clone(), a], None), None);
    }
}
