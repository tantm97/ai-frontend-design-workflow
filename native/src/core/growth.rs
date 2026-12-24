//! Proof that work is bounded by the size of its input, whatever else the machine does. Test code
//! only. A limit in seconds measures the machine too: on a loaded one a linear reader breaks it, on
//! a fast one a quadratic reader can keep it. [`assert_linear`] compares the work with itself
//! instead: one input of size n against [`STEP`] inputs of size n / `STEP`, timed one after the
//! other. Linear work takes the same time for both, quadratic work `STEP` times as long for the
//! large one, and load slows both.

use std::time::{Duration, Instant};

/// How much larger each input is than the one it is compared with.
const STEP: usize = 8;

/// The large input may take this many times as long as the `STEP` small ones together: 1 is linear,
/// `STEP` is quadratic, and 3 is about the middle of the two (their geometric mean).
const LIMIT: u32 = 3;

/// A burst of load in one half of a round can look like growth, so a round over the limit is
/// measured again and the shortest time of each half counts. Growth that is real stays over the
/// limit in every round, unless load hits only the small half, and hard.
const ROUNDS: usize = 12;

/// Halves that take seconds even bursts out: after [`FEW`] rounds and this long, more rounds would
/// only make a real failure slow.
const ENOUGH: Duration = Duration::from_secs(10);
const FEW: usize = 3;

/// Fails when `work` on `input(n)` grows clearly faster than n, for n up to `full`. The smaller
/// sizes come first, so that quadratic work fails there and not after minutes at the full size.
pub fn assert_linear(
    what: &str,
    full: usize,
    input: impl Fn(usize) -> String,
    work: impl Fn(&str),
) {
    for large in [full / STEP / STEP, full / STEP, full] {
        let (few, many) = (input(large / STEP), input(large));
        let (mut small, mut big) = (Duration::MAX, Duration::MAX);
        let started = Instant::now();
        let mut rounds = (0..ROUNDS).take_while(|round| *round < FEW || started.elapsed() < ENOUGH);
        let linear = rounds.any(|_| {
            small = small.min(time(|| (0..STEP).for_each(|_| work(&few))));
            big = big.min(time(|| work(&many)));
            big <= small * LIMIT
        });
        assert!(
            linear,
            "{what}: size {large} took {big:?}, {STEP} times size {} took {small:?}: the work \
             grows faster than its input",
            large / STEP
        );
    }
}

fn time(work: impl FnOnce()) -> Duration {
    let started = Instant::now();
    work();
    started.elapsed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;

    fn letters(n: usize) -> String {
        "a".repeat(n)
    }

    #[test]
    fn linear_work_passes() {
        assert_linear("one pass", 200_000, letters, |s| {
            black_box(s.chars().filter(|c| *c == 'b').count());
        });
    }

    #[test]
    #[should_panic(expected = "grows faster than its input")]
    fn quadratic_work_fails() {
        assert_linear("a pass per character", 16_000, letters, |s| {
            for _ in 0..s.len() {
                black_box(black_box(s).bytes().filter(|c| *c == b'b').count());
            }
        });
    }
}
