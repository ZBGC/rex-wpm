//! Where a typing speed stands among other people's.

/// The percentage of people who type at least as fast, at 0, 10, 20... WPM.
///
/// An estimate: a gamma distribution with the mean (51.56 WPM), standard deviation (20.2) and
/// skewness (0.513) of 168,000 people in Dhakal et al., "Observations on Typing from 136 Million
/// Keystrokes" (CHI 2018), <https://doi.org/10.1145/3173574.3174220>.
const FASTER: [f64; 14] = [
    100.0, 99.5, 96.0, 86.35, 69.72, 49.68, 31.25, 17.51, 8.84, 4.07, 1.73, 0.68, 0.25, 0.09,
];

/// Below this accuracy, or in less time, a speed says little.
const MIN_ACCURACY: f64 = 80.0;
const MIN_ELAPSED_MS: u64 = 10_000;

/// Such as `top 9% of typists`, or `None` if the sprint is too short or inaccurate to tell.
pub fn rank(wpm: f64, accuracy: f64, elapsed_ms: u64) -> Option<String> {
    if !wpm.is_finite() || wpm <= 0.0 || accuracy < MIN_ACCURACY || elapsed_ms < MIN_ELAPSED_MS {
        return None;
    }
    let faster = faster(wpm);
    Some(if faster < 1.0 {
        "top 1% of typists".to_owned()
    } else if faster <= 50.0 {
        format!("top {:.0}% of typists", faster.ceil())
    } else {
        format!("faster than {:.0}% of typists", (100.0 - faster).floor())
    })
}

/// Reads between the entries of [`FASTER`].
fn faster(wpm: f64) -> f64 {
    let mut before = FASTER[0];
    for (index, &share) in FASTER.iter().enumerate().skip(1) {
        let at = index as f64 * 10.0;
        if wpm <= at {
            return share + (before - share) * (at - wpm) / 10.0;
        }
        before = share;
    }
    before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_a_speed_stands() {
        let at = |wpm| rank(wpm, 97.0, 15_000).unwrap_or_default();
        assert_eq!(at(100.0), "top 2% of typists");
        assert_eq!(at(80.0), "top 9% of typists");
        assert_eq!(at(52.0), "top 46% of typists");
        assert_eq!(at(40.0), "faster than 30% of typists");
        assert_eq!(at(110.0), "top 1% of typists");
        assert_eq!(at(400.0), "top 1% of typists");
    }

    #[test]
    fn a_faster_speed_never_ranks_lower() {
        let shares: Vec<f64> = (0..200).map(|wpm| faster(f64::from(wpm))).collect();
        assert!(shares.windows(2).all(|pair| pair[1] <= pair[0]));
    }

    #[test]
    fn says_nothing_about_a_sprint_that_does_not_count() {
        assert_eq!(rank(100.0, 60.0, 15_000), None);
        assert_eq!(rank(100.0, 97.0, 3_000), None);
        assert_eq!(rank(0.0, 100.0, 15_000), None);
        assert_eq!(rank(f64::NAN, 100.0, 15_000), None);
    }
}
