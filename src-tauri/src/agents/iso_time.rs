/// Milliseconds since 1970 of a time such as `2026-12-24T15:10:00.123Z` or
/// `2026-12-24T15:10:00+00:00`, the two ways the agents write one.
pub fn millis(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let rest = text.get(19..)?;
    let zone_at = rest.find(['Z', '+', '-'])?;
    let fraction = rest[..zone_at].strip_prefix('.').unwrap_or("0");
    let millis: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let zone = &rest[zone_at..];
    let offset = if zone == "Z" {
        0
    } else {
        let minutes = zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6)?.parse::<i64>().ok()?;
        if zone.starts_with('-') { -minutes } else { minutes }
    };
    // Counts from March, so that a leap day is the last of its year.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let era = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5 + day - 1 - 719_468;
    Some((((days * 24 + hour) * 60 + minute - offset) * 60 + second) * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::millis;

    #[test]
    fn reads_the_times_of_the_agents() {
        assert_eq!(millis("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(millis("2026-12-24T12:02:28.5Z"), Some(1_798_113_748_500));
        assert_eq!(millis("2026-12-24T12:02:28.459876+00:00"), Some(1_798_113_748_459));
        assert_eq!(millis("2026-12-24T17:32:28+05:30"), Some(1_798_113_748_000));
        assert_eq!(millis("2024-02-29T00:00:00Z"), Some(1_709_164_800_000));
        assert_eq!(millis("yesterday"), None);
        assert_eq!(millis(""), None);
    }
}
