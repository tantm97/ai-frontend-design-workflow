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

/// One try: the halves take turns up to this often, and the shortest time of each half counts, so a
/// burst of load in one half does not. The first try ends early when it is within the limit, after
/// [`FEW`] turns or when it has taken [`SETTLED`]: linear work costs no more than that. Each early
/// end is a chance for growth to hide behind a burst in the small half, so the later tries, which
/// only work over the limit gets to, have none: they go on, but not past [`LONG`].
const ROUNDS: usize = 12;
const FEW: usize = 3;
const SETTLED: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(1);

/// Small inputs take microseconds, so a whole try can lie within one burst of load, and one lucky
/// time of the small half would count against every round after it. A try over the limit therefore
/// proves nothing alone: the next one starts afresh after a pause, each pause twice as long as the
/// one before, and only growth that every try shows is real.
const TRIES: u32 = 6;
const PAUSE: Duration = Duration::from_millis(20);

/// Work that takes seconds outlasts a burst: after two tries and this long, more tries would only
/// make a real failure slow.
const ENOUGH: Duration = Duration::from_secs(10);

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
        let started = Instant::now();
        let mut tries = 0;
        let growth = growth(|| {
            if tries > 1 && started.elapsed() > ENOUGH {
                return None;
            }
            if tries > 0 {
                std::thread::sleep(PAUSE * 2u32.pow(tries - 1));
            }
            tries += 1;
            let small = || time(|| (0..STEP).for_each(|_| work(&few)));
            Some(shortest(tries == 1, small, || time(|| work(&many))))
        });
        if let Some((small, big)) = growth {
            panic!(
                "{what}: size {large} took {big:?}, {STEP} times size {} took {small:?}, and \
                 {tries} tries agree: the work grows faster than its input",
                large / STEP
            );
        }
    }
}

/// The times of the last try when every try is over the limit; `None` as soon as one is not.
/// `measure` gives the times of the small half and the large one, or `None` for no more tries.
fn growth(
    mut measure: impl FnMut() -> Option<(Duration, Duration)>,
) -> Option<(Duration, Duration)> {
    let mut last = None;
    for _ in 0..TRIES {
        let Some((small, big)) = measure() else {
            break;
        };
        if big <= small * LIMIT {
            return None;
        }
        last = Some((small, big));
    }
    last
}

/// The shortest time of each half, measured in turns.
fn shortest(
    first: bool,
    small: impl Fn() -> Duration,
    big: impl Fn() -> Duration,
) -> (Duration, Duration) {
    let started = Instant::now();
    let mut least = (Duration::MAX, Duration::MAX);
    for round in 1..=ROUNDS {
        least = (least.0.min(small()), least.1.min(big()));
        if enough(first, round, started.elapsed(), least) {
            break;
        }
    }
    least
}

/// Whether a try (the `first` one or a later one) can end after `round` turns that took `taken`.
fn enough(first: bool, round: usize, taken: Duration, (small, big): (Duration, Duration)) -> bool {
    let few = round >= FEW;
    let settled = first && big <= small * LIMIT && (few || taken > SETTLED);
    settled || few && taken > LONG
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

    /// Halves that take this many microseconds in each try.
    fn judged(tries: &[(u64, u64)]) -> (bool, usize) {
        let mut asked = 0;
        let grows = growth(|| {
            let (small, big) = tries.get(asked)?;
            asked += 1;
            Some((Duration::from_micros(*small), Duration::from_micros(*big)))
        });
        (grows.is_some(), asked)
    }

    #[test]
    fn one_try_within_the_limit_is_enough() {
        assert_eq!(judged(&[(50, 50)]), (false, 1));
        // A run in CI: linear work, and the load lasted longer than the first try.
        assert_eq!(judged(&[(53, 182), (53, 54)]), (false, 2));
        // The lucky time of the small half does not count against the next try.
        assert_eq!(judged(&[(10, 182), (180, 182)]), (false, 2));
    }

    #[test]
    fn growth_in_every_try_is_growth() {
        let quadratic = [(50, 400); 2 * TRIES as usize];
        assert_eq!(judged(&quadratic), (true, TRIES as usize));
        assert_eq!(judged(&quadratic[..2]), (true, 2), "no time for more");
    }

    /// A later try ends early for no result: that would be one more chance for growth to hide.
    #[test]
    fn only_the_first_try_ends_early() {
        let ms = Duration::from_millis;
        let (within, over) = ((ms(5), ms(5)), (ms(5), ms(40)));
        let (short, settled, long) = (ms(1), SETTLED + ms(1), LONG + ms(1));
        assert!(enough(true, FEW, short, within));
        assert!(enough(true, 1, settled, within));
        assert!(!enough(true, 1, short, within));
        assert!(!enough(true, FEW, settled, over));
        for times in [within, over] {
            assert!(!enough(false, FEW, settled, times));
            assert!(!enough(false, 1, long, times));
            assert!(enough(false, FEW, long, times));
        }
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
