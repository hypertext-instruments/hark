//! Points in time, as written in ISO 8601.

/// A point in time, with the offset it was written in.
///
/// Two times are equal when they are the same instant, whatever their offsets.
#[derive(Debug, Clone, Copy)]
pub struct Time {
    /// Microseconds since 1970-01-01T00:00:00Z.
    micros: i64,

    /// Minutes east of UTC.
    offset: i32,
}

const MICROS_PER_MS: i64 = 1_000;
const MICROS_PER_DAY: i64 = 86_400_000_000;

impl Time {
    /// Parses ISO 8601 text, such as `2026-03-01T12:30:00.250+01:00`.
    ///
    /// Seconds, and the time as a whole, are optional. A time without an offset is taken
    /// as UTC. Anything finer than a microsecond is dropped.
    #[must_use]
    pub fn parse(text: &[u8]) -> Option<Self> {
        let mut scan = Scan(text.trim_ascii());
        let year = scan.digits(4)?;
        scan.expect(b'-')?;
        let month = scan.digits(2)?;
        scan.expect(b'-')?;
        let day = scan.digits(2)?;
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
            return None;
        }
        let mut micros = days_from_civil(year, month, day) * MICROS_PER_DAY;
        let mut offset = 0;
        if !scan.0.is_empty() {
            if !(scan.eat(b'T') || scan.eat(b't') || scan.eat(b' ')) {
                return None;
            }
            micros += scan.time_of_day()?;
            offset = scan.offset()?;
        }
        if !scan.0.is_empty() {
            return None;
        }
        Some(Self {
            micros: micros - i64::from(offset) * 60_000 * MICROS_PER_MS,
            offset,
        })
    }

    /// Milliseconds since 1970-01-01T00:00:00Z.
    #[must_use]
    pub fn epoch_ms(self) -> Ms {
        Ms(self.micros)
    }

    /// The time `ms` milliseconds later, unless that is out of range.
    #[must_use]
    pub fn plus_ms(self, ms: f64) -> Option<Self> {
        let micros = ms * MICROS_PER_MS as f64;
        if !micros.is_finite() || micros.abs() > 9e18 {
            return None;
        }
        Some(Self {
            micros: self.micros.checked_add(micros.round() as i64)?,
            offset: self.offset,
        })
    }

    /// The time from `earlier` to `self`.
    #[must_use]
    pub fn since(self, earlier: Self) -> Ms {
        Ms(self.micros.saturating_sub(earlier.micros))
    }

    /// The hour, 0 to 23, in the time's own offset.
    #[must_use]
    pub fn hour(self) -> i64 {
        self.local().rem_euclid(MICROS_PER_DAY) / (3_600_000 * MICROS_PER_MS)
    }

    /// The day of the week, from 1 for Monday, in the time's own offset.
    #[must_use]
    pub fn weekday(self) -> i64 {
        // 1970-01-01 was a Thursday.
        (self.local().div_euclid(MICROS_PER_DAY) + 3).rem_euclid(7) + 1
    }

    /// The date as `YYYY-MM-DD`, in the time's own offset.
    #[must_use]
    pub fn date(self) -> String {
        let (year, month, day) = civil_from_days(self.local().div_euclid(MICROS_PER_DAY));
        format!("{year:04}-{month:02}-{day:02}")
    }

    const fn local(self) -> i64 {
        self.micros
            .saturating_add(self.offset as i64 * 60_000 * MICROS_PER_MS)
    }
}

impl PartialEq for Time {
    fn eq(&self, other: &Self) -> bool {
        self.micros == other.micros
    }
}

impl Eq for Time {}

impl PartialOrd for Time {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Time {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.micros.cmp(&other.micros)
    }
}

/// A number of milliseconds, exact to the microsecond.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ms(i64);

impl Ms {
    /// The value, if it is a whole number of milliseconds.
    #[must_use]
    pub const fn whole(self) -> Option<i64> {
        if self.0 % MICROS_PER_MS == 0 {
            Some(self.0 / MICROS_PER_MS)
        } else {
            None
        }
    }

    /// The value, with a fraction.
    #[must_use]
    pub const fn as_f64(self) -> f64 {
        self.0 as f64 / MICROS_PER_MS as f64
    }
}

struct Scan<'a>(&'a [u8]);

impl Scan<'_> {
    fn eat(&mut self, byte: u8) -> bool {
        match self.0.split_first() {
            Some((&first, rest)) if first == byte => {
                self.0 = rest;
                true
            }
            _ => false,
        }
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        self.eat(byte).then_some(())
    }

    fn digits(&mut self, count: usize) -> Option<i64> {
        let (digits, rest) = self.0.split_at_checked(count)?;
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.0 = rest;
        Some(
            digits
                .iter()
                .fold(0, |value, digit| value * 10 + i64::from(digit - b'0')),
        )
    }

    /// `HH:MM[:SS[.fraction]]`, in microseconds.
    fn time_of_day(&mut self) -> Option<i64> {
        let hour = self.digits(2)?;
        self.expect(b':')?;
        let minute = self.digits(2)?;
        let second = if self.eat(b':') { self.digits(2)? } else { 0 };
        // 60 is a leap second.
        if hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        let mut micros = ((hour * 60 + minute) * 60 + second) * 1_000 * MICROS_PER_MS;
        if self.eat(b'.') || self.eat(b',') {
            let len = self.0.iter().take_while(|b| b.is_ascii_digit()).count();
            if len == 0 {
                return None;
            }
            let mut unit = 100_000;
            for digit in &self.0[..len] {
                micros += i64::from(digit - b'0') * unit;
                unit /= 10;
            }
            self.0 = &self.0[len..];
        }
        Some(micros)
    }

    /// `Z`, `+HH:MM`, `+HHMM`, `+HH` or nothing, in minutes.
    fn offset(&mut self) -> Option<i32> {
        if self.0.is_empty() || self.eat(b'Z') || self.eat(b'z') {
            return Some(0);
        }
        let sign = if self.eat(b'-') {
            -1
        } else {
            self.expect(b'+')?;
            1
        };
        let hours = self.digits(2)?;
        let minutes = if self.0.is_empty() {
            0
        } else {
            self.eat(b':');
            self.digits(2)?
        };
        if hours > 23 || minutes > 59 {
            return None;
        }
        i32::try_from(sign * (hours * 60 + minutes)).ok()
    }
}

const fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Both conversions count in 400-year eras that start on 1 March, so that the leap day is
// the last day of a year. See https://howardhinnant.github.io/date_algorithms.html.

const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> Time {
        Time::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn parses_the_forms_har_writers_use() {
        let base = time("2026-03-01T12:30:00Z");
        assert_eq!(base.epoch_ms().whole(), Some(1_772_368_200_000));
        assert_eq!(time("2026-03-01T13:30:00.000+01:00"), base);
        assert_eq!(time("2026-03-01T07:00:00-0530"), base);
        assert_eq!(time("2026-03-01T12:30Z"), base);
        assert_eq!(time("2026-03-01 12:30:00"), base);
        let fine = time("2026-03-01T12:30:00.1234567Z");
        assert_eq!(fine.since(base).as_f64(), 123.456);
        assert_eq!(fine.since(base).whole(), None);
        assert_eq!(time("2026-03-01").hour(), 0);
    }

    #[test]
    fn rejects_malformed_dates() {
        for bad in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-29",
            "2026-03-01T",
            "2026-03-01T24:00:00Z",
            "2026-03-01T12:00:00Zz",
            "2026-03-01T12:00:00.Z",
            "2026-03-01T12:00:00+1",
            "Thu, 01 Jan 1970 00:00:00 GMT",
        ] {
            assert!(Time::parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn parts_use_the_written_offset() {
        let late = time("2026-03-01T23:30:00-08:00");
        assert_eq!((late.hour(), late.weekday()), (23, 7));
        assert_eq!(late.date(), "2026-03-01");
        assert_eq!(late.epoch_ms().whole(), Some(1_772_436_600_000));
        let old = time("1969-12-31T23:00:00Z");
        assert_eq!((old.hour(), old.weekday()), (23, 3));
        assert_eq!(old.date(), "1969-12-31");
    }

    #[test]
    fn dates_round_trip() {
        for days in (-800_000..800_000).step_by(97) {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
    }

    #[test]
    fn adding_out_of_range_is_none() {
        assert!(time("2026-03-01").plus_ms(f64::INFINITY).is_none());
        assert!(time("2026-03-01").plus_ms(1e300).is_none());
    }
}
