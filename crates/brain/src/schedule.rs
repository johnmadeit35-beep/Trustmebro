//! When to post. Pure functions over local time, so they can be tested and simulated.
use crate::settings::{GroupSettings, Weekend};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Timelike};
use chrono_tz::Tz;
use rand::Rng;

/// Local calendar day (days since 1970-01-01) and minute of the day.
pub fn local(tz: Tz, ts: i64) -> (i64, u32) {
    let t = DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&tz);
    ((t.date_naive() - NaiveDate::default()).num_days(), t.hour() * 60 + t.minute())
}

/// Unix time at which a local calendar day begins. Safe across clock changes.
pub fn day_start(tz: Tz, day: i64) -> i64 {
    let d = NaiveDate::default() + chrono::Duration::days(day);
    (0..4).find_map(|h| tz.from_local_datetime(&d.and_hms_opt(h, 0, 0)?).earliest()).map(|t| t.timestamp()).unwrap_or(day * crate::DAY)
}

pub fn minutes(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && hhmm.len() == 5).then_some(h * 60 + m)
}

/// True when `minute` falls in `[from, to)`, including windows that cross midnight. Equal ends mean no quiet hours.
pub fn within(minute: u32, from: u32, to: u32) -> bool {
    if from <= to { (from..to).contains(&minute) } else { minute >= from || minute < to }
}

/// Monday is 0.
pub fn weekday(tz: Tz, ts: i64) -> usize {
    DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&tz).weekday().num_days_from_monday() as usize
}

/// Whether automatic posts are allowed at this moment.
pub fn open(s: &GroupSettings, ts: i64) -> bool {
    let tz = s.tz();
    let wd = weekday(tz, ts);
    let (_, m) = local(tz, ts);
    let quiet = within(m, minutes(&s.quiet_from).unwrap_or(0), minutes(&s.quiet_to).unwrap_or(0));
    s.active_days[wd] && !(wd >= 5 && s.weekend == Weekend::Off) && !quiet
}

/// Picks the next time for one content type. `taken` holds other posts already planned or sent for the
/// group, which are kept at least `min_gap_min` apart and under the daily cap. `None` means switched off.
pub fn next_slot(s: &GroupSettings, hours: [f32; 2], weight: u8, from: i64, taken: &[i64], rng: &mut impl Rng) -> Option<i64> {
    if weight == 0 || s.max_posts_per_day == 0 {
        return None;
    }
    let tz = s.tz();
    let mut t = from;
    // Each failed roll skips one interval, which is what a lower content probability means.
    for _ in 0..12 {
        let f = match (weekday(tz, t) >= 5, s.weekend) {
            (true, Weekend::Relaxed) => 1.6,
            (true, Weekend::More) => 0.65,
            _ => 1.0,
        };
        t += (rng.random_range(hours[0] as f64..=hours[1].max(hours[0]) as f64) * f * 3600.0) as i64;
        if rng.random_range(0..100) < weight {
            break;
        }
    }
    let gap = s.min_gap_min as i64 * 60;
    for _ in 0..400 {
        if !open(s, t) {
            // Step to the next open quarter hour, then land somewhere inside it so posts do not all wake up together.
            t += 900;
            if open(s, t) {
                t += rng.random_range(0..2400);
            }
            continue;
        }
        if let Some(clash) = taken.iter().filter(|x| (**x - t).abs() < gap).max() {
            t = clash + gap + rng.random_range(0..600);
            continue;
        }
        let (day, _) = local(tz, t);
        if taken.iter().filter(|x| local(tz, **x).0 == day).count() >= s.max_posts_per_day as usize {
            t = day_start(tz, day + 1);
            continue;
        }
        return Some(t);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};

    const NOW: i64 = 1_800_000_000; // 2027-01-15 08:00 UTC, 11:00 in Istanbul

    #[test]
    fn local_time() {
        let tz = chrono_tz::Europe::Istanbul;
        let (d, m) = local(tz, NOW);
        assert_eq!(m, 11 * 60);
        assert_eq!(day_start(tz, d), NOW - 11 * 3600);
        assert!(within(30, 23 * 60, 7 * 60) && within(23 * 60 + 5, 23 * 60, 7 * 60) && !within(12 * 60, 23 * 60, 7 * 60));
        assert!(!within(5, 0, 0));
        assert_eq!((minutes("09:30"), minutes("24:00"), minutes("9:30"), minutes("x")), (Some(570), None, None, None));
    }

    #[test]
    fn slots_respect_every_rule() {
        let s = GroupSettings { max_posts_per_day: 4, ..Default::default() };
        let mut rng = StdRng::seed_from_u64(1);
        for _ in 0..300 {
            let mut taken: Vec<i64> = vec![];
            for h in [s.video_hours, s.picture_hours, s.joke_hours, s.picture_hours, s.picture_hours, s.picture_hours] {
                let t = next_slot(&s, h, 100, NOW, &taken, &mut rng).unwrap();
                assert!(open(&s, t), "quiet hours");
                assert!(t >= NOW + (h[0] * 3600.0) as i64, "minimum interval");
                assert!(taken.iter().all(|x| (x - t).abs() >= 75 * 60), "spacing");
                taken.push(t);
            }
            let mut per_day = std::collections::HashMap::new();
            taken.iter().for_each(|t| *per_day.entry(local(s.tz(), *t).0).or_insert(0) += 1);
            assert!(per_day.values().all(|n| *n <= 4), "daily cap");
        }
    }

    #[test]
    fn slots_are_randomised_and_can_be_off() {
        let s = GroupSettings::default();
        let mut rng = StdRng::seed_from_u64(2);
        let seen: std::collections::HashSet<i64> = (0..50).map(|_| next_slot(&s, [6.0, 9.0], 100, NOW, &[], &mut rng).unwrap()).collect();
        assert!(seen.len() > 40);
        assert_eq!(next_slot(&s, [6.0, 9.0], 0, NOW, &[], &mut rng), None);
        let off = GroupSettings { active_days: [false; 7], ..Default::default() };
        assert_eq!(next_slot(&off, [6.0, 9.0], 100, NOW, &[], &mut rng), None);
    }
}
