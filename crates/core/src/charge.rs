//! When a battery that runs down is worth a word.

const LEVELS: [u8; 3] = [5, 10, 20];

/// The lowest level that was passed on the way from `was` to `is` percent.
pub fn passed(was: u8, is: u8) -> Option<u8> {
    LEVELS.into_iter().find(|l| was > *l && is <= *l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_each_level_once() {
        assert_eq!((passed(21, 20), passed(20, 19), passed(100, 80)), (Some(20), None, None));
        assert_eq!((passed(25, 8), passed(11, 3)), (Some(10), Some(5)), "after sleep only the lowest counts");
        assert_eq!(passed(9, 30), None);
    }
}
