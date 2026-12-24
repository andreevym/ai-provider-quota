//! RFC 3339 / ISO-8601 timestamps used by local Codex JSONL logs.

/// Parse an RFC 3339 timestamp into Unix seconds (UTC).
///
/// Accepts `Z` or a numeric offset, optional fractional seconds, and `T` or a
/// space between the date and time. Returns `None` for truncated, non-digit,
/// or impossible civil dates instead of inventing a value.
pub fn parse_rfc3339_unix(input: &str) -> Option<u64> {
    let raw = input.trim();
    if raw.len() < 19 {
        return None;
    }

    let bytes = raw.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(&b'T' | &b't' | &b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }

    let year = parse_digits(&raw[0..4])? as i32;
    let month = parse_digits(&raw[5..7])? as u32;
    let day = parse_digits(&raw[8..10])? as u32;
    let hour = parse_digits(&raw[11..13])? as u32;
    let minute = parse_digits(&raw[14..16])? as u32;
    let second = parse_digits(&raw[17..19])? as u32;

    if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    if day == 0 || day > days_in_month(year, month) {
        return None;
    }

    let mut rest = &raw[19..];
    if let Some(stripped) = rest.strip_prefix('.') {
        let frac_len = stripped.chars().take_while(|c| c.is_ascii_digit()).count();
        if frac_len == 0 {
            return None;
        }
        rest = &stripped[frac_len..];
    }

    let offset_secs = parse_offset(rest)?;
    let utc_seconds = days_from_civil(year, month, day)?
        .checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3_600)?
        .checked_add(i64::from(minute) * 60)?
        .checked_add(i64::from(second.min(59)))?
        .checked_sub(offset_secs)?;

    u64::try_from(utc_seconds).ok()
}

fn parse_digits(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn parse_offset(text: &str) -> Option<i64> {
    if text.is_empty() || text == "Z" || text == "z" {
        return Some(0);
    }
    let (sign, rest) = match text.as_bytes().first() {
        Some(&b'+') => (1i64, &text[1..]),
        Some(&b'-') => (-1i64, &text[1..]),
        _ => return None,
    };
    let (hours, minutes) = if rest.len() == 5 && rest.as_bytes().get(2) == Some(&b':') {
        (parse_digits(&rest[0..2])?, parse_digits(&rest[3..5])?)
    } else if rest.len() == 4 {
        (parse_digits(&rest[0..2])?, parse_digits(&rest[2..4])?)
    } else if rest.len() == 2 {
        (parse_digits(rest)?, 0)
    } else {
        return None;
    };
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (i64::from(hours) * 3_600 + i64::from(minutes) * 60))
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since Unix epoch for a civil UTC date. Howard Hinnant's algorithm.
fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    let mut year = i64::from(year);
    let month = i64::from(month);
    let day = i64::from(day);
    year -= i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

#[cfg(test)]
mod tests {
    use super::parse_rfc3339_unix;

    #[test]
    fn parses_codex_millis_zulu() {
        assert_eq!(
            parse_rfc3339_unix("2026-12-18T15:49:33.068Z"),
            Some(1_797_608_973)
        );
    }

    #[test]
    fn parses_zulu_without_fraction() {
        assert_eq!(
            parse_rfc3339_unix("2026-12-18T15:49:33Z"),
            Some(1_797_608_973)
        );
    }

    #[test]
    fn parses_positive_offset() {
        assert_eq!(
            parse_rfc3339_unix("2026-12-18T18:49:33+03:00"),
            Some(1_797_608_973)
        );
    }

    #[test]
    fn parses_nanosecond_fraction() {
        assert_eq!(
            parse_rfc3339_unix("2026-10-30T10:26:30.420508071Z"),
            Some(1_793_355_990)
        );
    }

    #[test]
    fn rejects_digit_stripped_and_impossible_dates() {
        assert_eq!(parse_rfc3339_unix("20261218154933"), None);
        assert_eq!(parse_rfc3339_unix("2026-02-31T00:00:00Z"), None);
        assert_eq!(parse_rfc3339_unix("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_rfc3339_unix("not-a-timestamp"), None);
        assert_eq!(parse_rfc3339_unix(""), None);
    }

    #[test]
    fn does_not_treat_concatenated_digits_as_unix_time() {
        let parsed = parse_rfc3339_unix("2026-12-18T15:49:33.068Z").unwrap();
        let fake = ((((2026 * 13 + 12) * 32 + 18) * 24 + 15) * 3600) + 49 * 60 + 33;
        assert_ne!(parsed, fake);
        assert!(parsed > 1_700_000_000);
    }
}
