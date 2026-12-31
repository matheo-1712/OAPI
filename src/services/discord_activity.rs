use crate::models::{DiscordChannel, DiscordStats, DiscordVoiceConnection, discord_activity::*};
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};

/// Business date of a record (`YYYY-MM-DD`), or `None` when absent or invalid.
fn business_date(raw: &str) -> Option<&str> {
    let date = raw.trim().trim_start_matches('\u{feff}');
    date.get(..10).filter(|date| parse_date(date).is_some())
}

fn parse_date(date: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

/// Channel total for `ch`, keeping its latest stored name.
fn channel_entry<'a>(
    totals: &'a mut BTreeMap<String, ChannelTotal>,
    ch: &DiscordChannel,
) -> &'a mut ChannelTotal {
    let entry = totals.entry(ch.id.clone()).or_insert_with(|| ChannelTotal {
        id: ch.id.clone(),
        name: ch.name.clone(),
        message_count: 0,
        vocal_hours: 0.0,
    });
    entry.name.clone_from(&ch.name);
    entry
}

/// Migration snapshot: cumulative 2025 history, not a real activity day.
const MIGRATION_DATE: &str = "2025-01-01";

/// Older days were imported on 2026-05-24 and may hold several days under one date:
/// they count in totals and `daily`, never as day records.
const RECORDS_SINCE: &str = "2026-05-24";

/// One member cannot spend more than this in voice during a day. The bot sometimes stores
/// more on a single date: those hours stay in the totals but cannot be a day record.
const MAX_MEMBER_DAY_HOURS: f64 = 24.0;

/// Voice time worth as much as one message when both are added up: three minutes.
const MESSAGE_HOURS: f64 = 0.05;

/// Companions listed for a year.
const GANG_SIZE: usize = 4;

/// Statistics of several members together: a day may exceed 24 hours.
pub fn aggregate(stats: &[DiscordStats]) -> Result<DiscordActivity, String> {
    aggregate_rows(stats, &[], f64::INFINITY)
}

/// Statistics of one member, with `mentions`: `(date_stats, companion)` taken from other
/// members' records that mention this member. The bot does not fill `vocal_with`
/// symmetrically, so a day counts as shared when either member recorded the other.
pub fn aggregate_member(
    stats: &[DiscordStats],
    mentions: &[(String, DiscordVoiceConnection)],
) -> Result<DiscordActivity, String> {
    aggregate_rows(stats, mentions, MAX_MEMBER_DAY_HOURS)
}

/// Year of a business date. The migration snapshot covers several years and belongs to none.
fn activity_year(stat: &DiscordStats) -> Option<i32> {
    business_date(&stat.date_stats)
        .filter(|date| *date != MIGRATION_DATE)
        .and_then(|date| date.get(..4)?.parse().ok())
}

/// Messages and voice time as a single number, to compare days or months.
fn weight(messages: i64, hours: f64) -> f64 {
    messages as f64 * MESSAGE_HOURS + hours
}

/// Remarkable moments of a year. Imported days may hold several days under one date, so the
/// busiest day and the favorite weekday ignore them, as the records do.
pub fn highlights(activity: &YearActivity) -> YearHighlights {
    let of_day = |day: &ActivityDay| weight(day.message_count, day.vocal_hours);
    let of_month = |month: &ActivityMonth| weight(month.message_count, month.vocal_hours);
    let active: Vec<_> = activity.daily.iter().filter(|d| of_day(d) > 0.0).collect();
    let reliable: Vec<_> = active
        .iter()
        .copied()
        .filter(|d| d.date.as_str() >= RECORDS_SINCE && d.vocal_hours <= MAX_MEMBER_DAY_HOURS)
        .collect();

    // Reversed, as `max_by` keeps the last of equal values: the earliest day wins.
    let busiest_day = reliable
        .iter()
        .rev()
        .max_by(|a, b| of_day(a).total_cmp(&of_day(b)))
        .filter(|_| active.len() > 1)
        .map(|day| (*day).clone());

    let mut weekdays = [0.0; 7];
    for day in &reliable {
        if let Some(date) = parse_date(&day.date) {
            weekdays[date.weekday().num_days_from_monday() as usize] += of_day(day);
        }
    }
    let total: f64 = weekdays.iter().sum();
    let favorite_weekday = (0..7)
        .rev()
        .max_by(|a, b| weekdays[*a].total_cmp(&weekdays[*b]))
        .filter(|_| reliable.len() >= 7)
        .map(|weekday| FavoriteWeekday {
            weekday,
            share: weekdays[weekday] / total,
        });

    let months = activity.months.iter().filter(|m| of_month(m) > 0.0);
    let busiest_month = months
        .clone()
        .rev()
        .max_by(|a, b| of_month(a).total_cmp(&of_month(b)))
        .filter(|_| months.count() > 1)
        .cloned();
    YearHighlights {
        busiest_day,
        longest_streak: longest_streak(&active),
        favorite_weekday,
        busiest_month,
    }
}

/// Longest run of consecutive dates, the earliest one when several are as long.
fn longest_streak(days: &[&ActivityDay]) -> Option<ActivityStreak> {
    let mut best: Option<ActivityStreak> = None;
    let mut current: Option<ActivityStreak> = None;
    for day in days {
        let follows = |streak: &ActivityStreak| {
            parse_date(&streak.to).and_then(|date| date.succ_opt()) == parse_date(&day.date)
        };
        let (from, before) = match current.take().filter(follows) {
            Some(streak) => (streak.from, streak.days),
            None => (day.date.clone(), 0),
        };
        let streak = ActivityStreak {
            days: before + 1,
            from,
            to: day.date.clone(),
        };
        if best.as_ref().is_none_or(|best| streak.days > best.days) {
            best = Some(streak.clone());
        }
        current = Some(streak);
    }
    best.filter(|streak| streak.days > 1)
}

/// Statistics of one member for one calendar year; a year without activity has zero totals.
pub fn aggregate_year(stats: &[DiscordStats], year: i32) -> Result<YearActivity, String> {
    let rows: Vec<_> = stats
        .iter()
        .filter(|stat| activity_year(stat) == Some(year))
        .cloned()
        .collect();
    let activity = aggregate_member(&rows, &[])?;
    let mut voice_companions = ranked(companions(&rows));
    voice_companions.truncate(GANG_SIZE);
    let mut months: Vec<_> = (1..=12)
        .map(|month| ActivityMonth {
            month,
            ..Default::default()
        })
        .collect();
    let mut active_days = 0;
    for day in &activity.daily {
        if day.message_count > 0 || day.vocal_hours > 0.0 {
            active_days += 1;
        }
        let number: Option<u32> = day.date.get(5..7).and_then(|month| month.parse().ok());
        if let Some(month) = months.iter_mut().find(|month| Some(month.month) == number) {
            month.message_count += day.message_count;
            month.vocal_hours += day.vocal_hours;
        }
    }
    let active = |stat: &&DiscordStats| {
        stat.message_count > 0 || stat.vocal_time.parse().is_ok_and(|hours: f64| hours > 0.0)
    };
    let years: BTreeSet<_> = stats
        .iter()
        .filter(active)
        .filter_map(activity_year)
        .collect();
    let undated =
        |stat: &&DiscordStats| stat.id != "dummy" && business_date(&stat.date_stats).is_none();
    Ok(YearActivity {
        year,
        available_years: years.into_iter().collect(),
        total_messages: activity.total_messages,
        total_vocal_hours: activity.total_vocal_hours,
        active_days,
        record_messages_day: activity.record_messages_day,
        record_vocal_day: activity.record_vocal_day,
        records_since: activity.records_since,
        favorite_text_channel: activity.favorite_text_channel,
        favorite_voice_channel: activity.favorite_voice_channel,
        channels: busiest_channels(&rows)?,
        top_voice_companion: activity.top_voice_companion,
        voice_companions,
        channel_counters_complete: activity.channel_counters_complete,
        undated_records: stats.iter().filter(undated).count() as u64,
        months,
        daily: activity.daily,
        fetched_at: activity.fetched_at,
    })
}

type Companions<'a> = BTreeMap<String, (VoiceCompanion, BTreeSet<&'a str>)>;

fn new_companion<'a>(companion: &DiscordVoiceConnection) -> (VoiceCompanion, BTreeSet<&'a str>) {
    let companion = VoiceCompanion {
        id: companion.id.clone(),
        username: companion.username.clone(),
        records_together: 0,
    };
    (companion, BTreeSet::new())
}

/// Members met in voice, with the days together. A companion counts once per business day,
/// however many rows that day holds. Undated rows cannot be attributed to a day and are
/// ignored, like the migration snapshot.
fn companions(stats: &[DiscordStats]) -> Companions<'_> {
    let mut companions = Companions::new();
    for stat in stats.iter().filter(|stat| stat.id != "dummy") {
        let Some(date) = business_date(&stat.date_stats).filter(|date| *date != MIGRATION_DATE)
        else {
            continue;
        };
        for companion in stat.vocal_with.iter().flatten() {
            let (entry, dates) = companions
                .entry(companion.id.clone())
                .or_insert_with(|| new_companion(companion));
            entry.username.clone_from(&companion.username);
            dates.insert(date);
        }
    }
    companions
}

/// The most regular companion first; the lowest ID wins a tie.
fn ranked(companions: Companions<'_>) -> Vec<VoiceCompanion> {
    let mut ranked: Vec<_> = companions
        .into_values()
        .map(|(mut companion, dates)| {
            companion.records_together = dates.len() as u64;
            companion
        })
        .collect();
    ranked.sort_by_key(|companion| std::cmp::Reverse(companion.records_together));
    ranked
}

/// Totals of each channel by ID; `complete` is false when some counters are missing.
struct ChannelTotals {
    text: BTreeMap<String, ChannelTotal>,
    voice: BTreeMap<String, ChannelTotal>,
    complete: bool,
}

fn channel_totals(stats: &[DiscordStats]) -> Result<ChannelTotals, String> {
    let mut text: BTreeMap<String, ChannelTotal> = BTreeMap::new();
    let mut voice: BTreeMap<String, ChannelTotal> = BTreeMap::new();
    let mut complete = true;
    for stat in stats {
        if stat.id == "dummy" || business_date(&stat.date_stats) == Some(MIGRATION_DATE) {
            continue;
        }
        let hours: f64 = stat.vocal_time.parse().map_err(|_| "Invalid vocal time")?;
        for ch in stat.text_channels.iter().flatten() {
            let entry = channel_entry(&mut text, ch);
            match ch.nb_message {
                Some(n) if n >= 0 => {
                    entry.message_count = entry
                        .message_count
                        .checked_add(n)
                        .ok_or("Channel overflow")?
                }
                None => complete = false,
                _ => return Err("Invalid channel messages".into()),
            }
        }
        // The bot's per-channel voice counters undercount sessions, while the row's own
        // vocal_time is reliable: share it among the row's channels, all of it to a single
        // channel, otherwise pro rata of their counters (equal shares without usable ones).
        if let Some(channels) = stat.voice_channels.as_deref().filter(|c| !c.is_empty()) {
            let mut weights = Vec::with_capacity(channels.len());
            for ch in channels {
                match ch.vocal_time {
                    Some(h) if h.is_finite() && h >= 0.0 => weights.push(Some(h)),
                    None => weights.push(None),
                    _ => return Err("Invalid channel vocal time".into()),
                }
            }
            let known: f64 = weights.iter().flatten().sum();
            let pro_rata = weights.iter().all(Option::is_some) && known > 0.0;
            if channels.len() > 1 && !pro_rata {
                complete = false;
            }
            for (ch, weight) in channels.iter().zip(weights) {
                let share = match weight {
                    Some(weight) if pro_rata => weight / known,
                    _ => 1.0 / channels.len() as f64,
                };
                channel_entry(&mut voice, ch).vocal_hours += hours * share;
            }
        }
    }
    Ok(ChannelTotals {
        text,
        voice,
        complete,
    })
}

/// Channels with some activity, messages and voice time together, the busiest first.
fn busiest_channels(stats: &[DiscordStats]) -> Result<Vec<ChannelTotal>, String> {
    let ChannelTotals {
        text, mut voice, ..
    } = channel_totals(stats)?;
    for (id, channel) in text {
        // A voice channel has its own chat.
        voice
            .entry(id)
            .and_modify(|known| known.message_count = channel.message_count)
            .or_insert(channel);
    }
    let of_channel = |channel: &ChannelTotal| weight(channel.message_count, channel.vocal_hours);
    let mut channels: Vec<_> = voice.into_values().collect();
    channels.retain(|channel| of_channel(channel) > 0.0);
    channels.sort_by(|a, b| of_channel(b).total_cmp(&of_channel(a)));
    Ok(channels)
}

fn aggregate_rows(
    stats: &[DiscordStats],
    mentions: &[(String, DiscordVoiceConnection)],
    max_day_hours: f64,
) -> Result<DiscordActivity, String> {
    let mut days: BTreeMap<String, ActivityDay> = BTreeMap::new();
    let mut companions = companions(stats);
    let mut total_messages = 0i64;
    let mut total_vocal_hours = 0.0;
    let mut undated_records = 0u64;
    let mut undated_messages = 0i64;
    let mut undated_vocal_hours = 0.0;
    for stat in stats {
        // Synthetic badge-only entries do not represent activity.
        if stat.id == "dummy" {
            continue;
        }
        let hours: f64 = stat.vocal_time.parse().map_err(|_| "Invalid vocal time")?;
        if !hours.is_finite() || hours < 0.0 || stat.message_count < 0 {
            return Err("Invalid activity counters".into());
        }
        total_messages = total_messages
            .checked_add(stat.message_count)
            .ok_or("Message overflow")?;
        total_vocal_hours += hours;
        let date = business_date(&stat.date_stats);
        // Keep the migration snapshot counters in lifetime totals only.
        if date == Some(MIGRATION_DATE) {
            continue;
        }
        if let Some(date) = date {
            let day = days.entry(date.into()).or_insert_with(|| ActivityDay {
                date: date.into(),
                ..Default::default()
            });
            day.message_count = day
                .message_count
                .checked_add(stat.message_count)
                .ok_or("Message overflow")?;
            day.vocal_hours += hours;
        } else {
            undated_records += 1;
            undated_messages = undated_messages
                .checked_add(stat.message_count)
                .ok_or("Message overflow")?;
            undated_vocal_hours += hours;
        }
    }
    let ChannelTotals {
        text,
        voice,
        complete,
    } = channel_totals(stats)?;
    let daily: Vec<_> = days.into_values().collect();
    if !total_vocal_hours.is_finite() || voice.values().any(|c| !c.vocal_hours.is_finite()) {
        return Err("Vocal overflow".into());
    }
    // Sorted keys and strict comparison make ties deterministic (earliest date / lowest ID).
    let record_messages_day = daily
        .iter()
        .filter(|d| d.date.as_str() >= RECORDS_SINCE && d.message_count > 0)
        .fold(None::<&ActivityDay>, |best, d| {
            if best.is_none_or(|b| d.message_count > b.message_count) {
                Some(d)
            } else {
                best
            }
        })
        .cloned();
    let record_vocal_day = daily
        .iter()
        .filter(|d| {
            d.date.as_str() >= RECORDS_SINCE
                && d.vocal_hours > 0.0
                && d.vocal_hours <= max_day_hours
        })
        .fold(None::<&ActivityDay>, |best, d| {
            if best.is_none_or(|b| d.vocal_hours > b.vocal_hours) {
                Some(d)
            } else {
                best
            }
        })
        .cloned();
    let favorite_text_channel =
        text.into_values()
            .filter(|c| c.message_count > 0)
            .fold(None::<ChannelTotal>, |best, c| {
                if best
                    .as_ref()
                    .is_none_or(|b| c.message_count > b.message_count)
                {
                    Some(c)
                } else {
                    best
                }
            });
    let favorite_voice_channel = voice.into_values().filter(|c| c.vocal_hours > 0.0).fold(
        None::<ChannelTotal>,
        |best, c| {
            if best.as_ref().is_none_or(|b| c.vocal_hours > b.vocal_hours) {
                Some(c)
            } else {
                best
            }
        },
    );
    for (raw_date, companion) in mentions {
        let Some(date) = business_date(raw_date).filter(|date| *date != MIGRATION_DATE) else {
            continue;
        };
        // The member's own records name their companions best: never rename from a mention.
        let (_, dates) = companions
            .entry(companion.id.clone())
            .or_insert_with(|| new_companion(companion));
        dates.insert(date);
    }
    let top_voice_companion = ranked(companions).into_iter().next();
    Ok(DiscordActivity {
        total_messages,
        total_vocal_hours,
        undated_records,
        undated_messages,
        undated_vocal_hours,
        daily_complete: undated_records == 0,
        record_messages_day,
        record_vocal_day,
        records_since: RECORDS_SINCE.into(),
        favorite_text_channel,
        favorite_voice_channel,
        top_voice_companion,
        channel_counters_complete: complete,
        daily,
        fetched_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_year_only_counts_its_own_dated_activity() {
        let empty = || serde_json::json!([]);
        let general =
            |messages: i64| serde_json::json!([{"id":"a","name":"général","nb_message":messages}]);
        let rows = [
            row("2025-01-01", 9000, 900.0, empty(), empty()),
            row("2025-12-31", 70, 7.0, empty(), empty()),
            row("2026-01-01 00:00:00.000Z", 10, 1.0, general(10), empty()),
            row("2026-06-14", 30, 0.0, general(30), empty()),
            row("2026-06-14", 5, 2.5, general(5), empty()),
            // Recorded without any activity: not an active day.
            row("2026-07-01", 0, 0.0, empty(), empty()),
            row("2026-12-31", 0, 3.0, empty(), empty()),
            row("2027-01-01", 80, 8.0, empty(), empty()),
            row("", 60, 6.0, empty(), empty()),
        ];
        let result = aggregate_year(&rows, 2026).unwrap();
        assert_eq!(result.total_messages, 45);
        assert_eq!(result.total_vocal_hours, 6.5);
        assert_eq!(result.active_days, 3);
        assert_eq!(result.available_years, [2025, 2026, 2027]);
        assert_eq!(result.undated_records, 1);
        let month = |number: usize| {
            let month = &result.months[number - 1];
            assert_eq!(month.month as usize, number);
            (month.message_count, month.vocal_hours)
        };
        assert_eq!(result.months.len(), 12);
        assert_eq!(month(1), (10, 1.0));
        assert_eq!(month(6), (35, 2.5));
        assert_eq!(month(12), (0, 3.0));
        let record = result.record_messages_day.as_ref().unwrap();
        assert_eq!(
            (record.date.as_str(), record.message_count),
            ("2026-06-14", 35)
        );
        assert_eq!(
            result.favorite_text_channel.as_ref().unwrap().name,
            "général"
        );
        // The migration snapshot is not activity of 2025.
        assert_eq!(aggregate_year(&rows, 2025).unwrap().total_messages, 70);
        let empty = aggregate_year(&rows, 2024).unwrap();
        assert_eq!((empty.total_messages, empty.active_days), (0, 0));
        assert!(empty.daily.is_empty() && empty.record_messages_day.is_none());
    }

    #[test]
    fn channels_are_ranked_by_messages_and_voice_time_together() {
        let text =
            |id: &str, count: i64| serde_json::json!([{"id":id,"name":id,"nb_message":count}]);
        let voice = |id: &str| serde_json::json!([{"id":id,"name":id,"vocal_time":1.0}]);
        let rows = [
            // Another year.
            row("2025-06-01", 900, 9.0, text("old", 900), voice("old")),
            row("2026-06-01", 100, 2.0, text("chat", 100), voice("lounge")),
            // Written in the chat of the voice channel.
            row("2026-06-02", 80, 2.0, text("lounge", 80), voice("lounge")),
            row(
                "2026-06-03",
                0,
                0.0,
                text("silent", 0),
                serde_json::json!([]),
            ),
        ];
        let channels = aggregate_year(&rows, 2026).unwrap().channels;
        let totals: Vec<_> = channels
            .iter()
            .map(|c| (c.name.as_str(), c.message_count, c.vocal_hours))
            .collect();
        assert_eq!(totals, [("lounge", 80, 4.0), ("chat", 100, 0.0)]);
    }

    #[test]
    fn highlights_add_up_messages_and_voice_time() {
        let empty = || serde_json::json!([]);
        let year = |days: &[(&str, i64, f64)]| {
            let row = |(date, messages, hours): &(&str, i64, f64)| {
                row(date, *messages, *hours, empty(), empty())
            };
            let rows: Vec<_> = days.iter().map(row).collect();
            highlights(&aggregate_year(&rows, 2026).unwrap())
        };
        let result = year(&[
            // Imported: its messages count for the month only.
            ("2026-03-02", 900, 0.0),
            // More than a day of voice is a recording error.
            ("2026-06-30", 1, 40.0),
            ("2026-07-01", 10, 0.0),
            // 100 messages and 6 hours are worth more than 10 hours alone.
            ("2026-07-02", 100, 6.0),
            ("2026-07-03", 0, 10.0),
            // The same as the 2nd, later.
            ("2026-08-06", 100, 6.0),
            ("2026-08-07", 1, 0.0),
            ("2026-08-08", 1, 0.0),
            ("2026-08-10", 1, 0.0),
        ]);
        assert_eq!(result.busiest_day.unwrap().date, "2026-07-02");
        let streak = result.longest_streak.unwrap();
        assert_eq!(
            (streak.days, streak.from.as_str(), streak.to.as_str()),
            (4, "2026-06-30", "2026-07-03")
        );
        // Both days with 100 messages are Thursdays.
        let favorite = result.favorite_weekday.unwrap();
        assert_eq!(favorite.weekday, 3);
        assert!((favorite.share - 22.0 / 32.65).abs() < 1e-9);
        assert_eq!(result.busiest_month.unwrap().month, 3);

        // A single day is not a highlight of the year, and an empty one has none.
        for days in [&[("2026-07-02", 5, 1.0)][..], &[]] {
            let result = year(days);
            assert!(result.busiest_day.is_none() && result.longest_streak.is_none());
            assert!(result.favorite_weekday.is_none() && result.busiest_month.is_none());
        }
    }

    #[test]
    fn unreliable_days_stay_in_totals_but_are_never_records() {
        let empty = || serde_json::json!([]);
        let rows = [
            // Imported history: several days may be stored on a single date.
            row("2026-04-21", 500, 23.0, empty(), empty()),
            row("2026-05-23", 400, 20.0, empty(), empty()),
            // Two rows of the same date add up to more than a day.
            row("2026-06-01", 1, 16.3, empty(), empty()),
            row("2026-06-01", 1, 60.0, empty(), empty()),
            row("2026-05-24", 5, 9.25, empty(), empty()),
        ];
        let member = aggregate_member(&rows, &[]).unwrap();
        let record = member.record_vocal_day.unwrap();
        assert_eq!(
            (record.date.as_str(), record.vocal_hours),
            ("2026-05-24", 9.25)
        );
        assert_eq!(member.record_messages_day.unwrap().date, "2026-05-24");
        assert_eq!(member.records_since, "2026-05-24");
        assert_eq!(member.total_messages, 907);
        assert!((member.total_vocal_hours - 128.55).abs() < 1e-9);
        assert_eq!(member.daily.len(), 4);
        // Several members together can exceed 24 hours in a day.
        let global = aggregate(&rows).unwrap();
        assert_eq!(global.record_vocal_day.unwrap().date, "2026-06-01");
        // Only unreliable days: no record rather than a wrong one.
        let imported = aggregate_member(&rows[..2], &[]).unwrap();
        assert!(imported.record_vocal_day.is_none() && imported.record_messages_day.is_none());
    }

    #[test]
    fn a_year_lists_its_four_most_regular_companions() {
        let make = |date: &str, ids: &[&str]| {
            let empty = || serde_json::json!([]);
            let mut stat = row(date, 0, 1.0, empty(), empty());
            let companions = ids
                .iter()
                .map(|id| serde_json::json!({"id": id, "username": id}));
            let companions = serde_json::Value::Array(companions.collect());
            stat.vocal_with = Some(serde_json::from_value(companions).unwrap());
            stat
        };
        let rows = [
            make("2026-03-01", &["e", "d", "c", "b", "a"]),
            make("2026-03-02", &["e", "b"]),
            // The same day only counts once.
            make("2026-03-02", &["b"]),
            make("2026-03-03", &["e"]),
            make("2025-03-03", &["a"]),
            make("2025-01-01", &["a"]),
        ];
        let year = aggregate_year(&rows, 2026).unwrap();
        let gang: Vec<_> = year
            .voice_companions
            .iter()
            .map(|companion| (companion.id.as_str(), companion.records_together))
            .collect();
        assert_eq!(gang, [("e", 3), ("b", 2), ("a", 1), ("c", 1)]);
        assert_eq!(year.top_voice_companion.unwrap().id, "e");
    }

    #[test]
    fn companions_rank_by_regularity_even_when_durations_are_available() {
        let make = |date: &str, companions: serde_json::Value| {
            let mut stat = row(date, 1, 10.0, serde_json::json!([]), serde_json::json!([]));
            stat.vocal_with = Some(serde_json::from_value(companions).unwrap());
            stat
        };
        let result = aggregate(&[
            make(
                "2026-10-20",
                serde_json::json!([
                    {"id":"a","username":"Frequent","vocal_time":1.0},
                    {"id":"b","username":"Longer","vocal_time":5.0}
                ]),
            ),
            make(
                "2026-10-21",
                serde_json::json!([
                    {"id":"a","username":"Renamed","vocal_time":1.0}
                ]),
            ),
            // Several rows on the same day count as one day together.
            make(
                "2026-10-20",
                serde_json::json!([{"id":"b","username":"Longer"}]),
            ),
            make(
                "2026-10-20",
                serde_json::json!([{"id":"b","username":"Longer"}]),
            ),
            // Undated rows cannot be attributed to a day.
            make("", serde_json::json!([{"id":"b","username":"Longer"}])),
            make(
                "2025-01-01",
                serde_json::json!([
                    {"id":"old","username":"Legacy","vocal_time":999.0}
                ]),
            ),
        ])
        .unwrap();
        let top = result.top_voice_companion.unwrap();
        assert_eq!(top.id, "a");
        assert_eq!(top.username, "Renamed");
        assert_eq!(top.records_together, 2);
        let b_only = aggregate(&[
            make(
                "2026-10-20",
                serde_json::json!([{"id":"b","username":"Longer"}]),
            ),
            make(
                "2026-10-20",
                serde_json::json!([{"id":"b","username":"Longer"}]),
            ),
            make("", serde_json::json!([{"id":"b","username":"Longer"}])),
        ])
        .unwrap();
        assert_eq!(b_only.top_voice_companion.unwrap().records_together, 1);
        let undated_only = aggregate(&[make(
            "",
            serde_json::json!([{"id":"b","username":"Longer"}]),
        )])
        .unwrap();
        assert!(undated_only.top_voice_companion.is_none());
        let json = serde_json::to_value(&top).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 3);
        let unknown = aggregate(&[make(
            "2026-10-21",
            serde_json::json!([
                {"id":"a","username":"Unknown"}, {"id":"a","username":"Unknown"}
            ]),
        )])
        .unwrap();
        assert_eq!(unknown.top_voice_companion.as_ref().unwrap().id, "a");
        assert_eq!(unknown.top_voice_companion.unwrap().records_together, 1);
    }
    #[test]
    fn migration_snapshot_only_contributes_to_lifetime_totals() {
        let legacy = row(
            "2025-01-01 00:00:00.000Z",
            5211,
            307.1,
            serde_json::json!([{"id":"old", "name":"Old", "nb_message":5211}]),
            serde_json::json!([{"id":"old", "name":"Old"}]),
        );
        let modern = row(
            "2026-10-21",
            10,
            2.0,
            serde_json::json!([{"id":"new", "name":"New", "nb_message":10}]),
            serde_json::json!([{"id":"new", "name":"New", "vocal_time":2.0}]),
        );
        let result = aggregate(&[legacy.clone(), modern]).unwrap();
        assert_eq!(result.total_messages, 5221);
        assert!((result.total_vocal_hours - 309.1).abs() < 1e-9);
        assert_eq!(result.daily.len(), 1);
        assert_eq!(result.record_messages_day.unwrap().date, "2026-10-21");
        assert_eq!(result.record_vocal_day.unwrap().vocal_hours, 2.0);
        assert_eq!(result.favorite_text_channel.unwrap().id, "new");
        assert_eq!(result.favorite_voice_channel.unwrap().id, "new");
        assert!(result.channel_counters_complete);
        assert!(result.daily_complete);
        let legacy_only = aggregate(&[legacy]).unwrap();
        assert_eq!(legacy_only.total_vocal_hours, 307.1);
        assert!(legacy_only.daily.is_empty());
        assert!(legacy_only.record_vocal_day.is_none());
        assert!(legacy_only.favorite_text_channel.is_none());
    }

    #[test]
    fn available_channel_counters_produce_favorites_despite_other_missing_counters() {
        let result = aggregate(&[row("2026-10-21", 10, 2.0,
            serde_json::json!([{"id":"a", "name":"Missing"}, {"id":"b", "name":"Known", "nb_message":10}]),
            serde_json::json!([{"id":"c", "name":"Known", "vocal_time":2.0}]))]).unwrap();
        assert!(!result.channel_counters_complete);
        assert_eq!(result.favorite_text_channel.unwrap().id, "b");
        assert_eq!(result.favorite_voice_channel.unwrap().id, "c");
    }
    #[test]
    fn undated_history_preserves_totals_without_fabricating_day_records() {
        let mut rows = vec![row(
            "2026-10-21T00:00:00.000Z",
            10,
            2.0,
            serde_json::json!([]),
            serde_json::json!([]),
        )];
        for date in ["", "invalid", "2026-02-30", "2026"] {
            rows.push(row(
                date,
                3,
                0.5,
                serde_json::json!([]),
                serde_json::json!([]),
            ));
        }
        let result = aggregate(&rows).unwrap();
        assert_eq!(result.total_messages, 22);
        assert_eq!(result.total_vocal_hours, 4.0);
        assert_eq!(result.undated_records, 4);
        assert_eq!(result.undated_messages, 12);
        assert_eq!(result.undated_vocal_hours, 2.0);
        assert!(!result.daily_complete);
        assert_eq!(result.daily.len(), 1);
        assert_eq!(result.daily[0].message_count, 10);
        assert_eq!(result.record_messages_day.unwrap().date, "2026-10-21");
        assert_eq!(result.record_vocal_day.unwrap().date, "2026-10-21");
    }

    #[test]
    fn missing_and_null_dates_and_pocketbase_timestamp_formats_are_supported() {
        for date in [serde_json::Value::Null, serde_json::json!("")] {
            let rows = crate::actions::discord_activity::parse_stats(vec![serde_json::json!({"id":"legacy", "discord_user":"owner", "message_count":1, "vocal_time":1, "date_stats":date})]).unwrap();
            assert_eq!(aggregate(&rows).unwrap().undated_records, 1);
        }
        let rows = crate::actions::discord_activity::parse_stats(vec![serde_json::json!({"id":"legacy", "discord_user":"owner", "message_count":1, "vocal_time":1})]).unwrap();
        assert_eq!(aggregate(&rows).unwrap().undated_records, 1);
        for date in [
            "2026-10-21",
            "2026-10-21 00:00:00.000Z",
            "2026-10-21T00:00:00Z",
            " 2026-10-21 00:00:00 ",
        ] {
            let result = aggregate(&[row(
                date,
                1,
                1.0,
                serde_json::json!([]),
                serde_json::json!([]),
            )])
            .unwrap();
            assert!(result.daily_complete);
            assert_eq!(result.daily[0].date, "2026-10-21");
        }
    }
    fn row(
        date: &str,
        messages: i64,
        hours: f64,
        text: serde_json::Value,
        voice: serde_json::Value,
    ) -> DiscordStats {
        crate::actions::discord_activity::parse_stats(vec![serde_json::json!({
            "id":"row", "discord_user":"owner", "date_stats":date,
            "message_count":messages,"vocal_time":hours,"text_channels":text,"voice_channels":voice
        })])
        .unwrap()
        .remove(0)
    }
    #[test]
    fn weighted_channels_daily_merge_and_records() {
        let rows = vec![
            row(
                "2026-10-21 00:00:00",
                10,
                1.0,
                serde_json::json!([{"id":"a","name":"A","nb_message":1},{"id":"b","name":"B","nb_message":9}]),
                serde_json::json!([{"id":"v","name":"V","vocal_time":0.8}]),
            ),
            row(
                "2026-10-20",
                3,
                2.0,
                serde_json::json!([{"id":"a","name":"A","nb_message":3}]),
                serde_json::json!([{"id":"w","name":"W","vocal_time":2.0}]),
            ),
            row(
                "2026-10-21",
                5,
                2.0,
                serde_json::json!([{"id":"a","name":"renamed","nb_message":5}]),
                serde_json::json!([{"id":"v","name":"V","vocal_time":2.0}]),
            ),
        ];
        let stats = aggregate(&rows).unwrap();
        assert_eq!(stats.total_messages, 18);
        assert_eq!(stats.total_vocal_hours, 5.0);
        assert_eq!(stats.daily.len(), 2);
        assert_eq!(stats.record_messages_day.unwrap().message_count, 15);
        assert_eq!(stats.record_vocal_day.unwrap().date, "2026-10-21");
        assert_eq!(stats.favorite_text_channel.unwrap().id, "a");
        assert_eq!(stats.favorite_voice_channel.unwrap().id, "v");
    }
    #[test]
    fn row_vocal_time_is_shared_among_its_voice_channels() {
        let voice = |channels: serde_json::Value, hours: f64| {
            row("2026-10-21", 0, hours, serde_json::json!([]), channels)
        };
        // Hours of the favorite voice channel, when it is `id`.
        let hours = |result: &DiscordActivity, id: &str| {
            result
                .favorite_voice_channel
                .as_ref()
                .filter(|c| c.id == id)
                .map(|c| c.vocal_hours)
        };
        // A single channel receives the whole row, despite an undercounted counter.
        let single = aggregate(&[voice(
            serde_json::json!([{"id":"a","name":"A","vocal_time":0.01}]),
            0.9,
        )])
        .unwrap();
        assert_eq!(hours(&single, "a"), Some(0.9));
        assert!(single.channel_counters_complete);
        // Several channels share the row pro rata of their counters.
        let shared = aggregate(&[voice(
            serde_json::json!([{"id":"a","name":"A","vocal_time":0.3},{"id":"b","name":"B","vocal_time":0.1}]),
            2.0,
        )])
        .unwrap();
        assert!((hours(&shared, "a").unwrap() - 1.5).abs() < 1e-9);
        assert!(shared.channel_counters_complete);
        // Without usable counters, equal shares, flagged as incomplete.
        let equal = aggregate(&[voice(
            serde_json::json!([{"id":"a","name":"A"},{"id":"b","name":"B","vocal_time":0.0}]),
            2.0,
        )])
        .unwrap();
        assert_eq!(hours(&equal, "a"), Some(1.0));
        assert!(!equal.channel_counters_complete);
        // Rows without channels stay unattributed.
        let none = aggregate(&[voice(serde_json::json!([]), 2.0)]).unwrap();
        assert!(none.favorite_voice_channel.is_none());
    }

    #[test]
    fn empty_legacy_invalid_and_overflow_are_explicit() {
        let empty = aggregate(&[]).unwrap();
        assert!(empty.record_vocal_day.is_none());
        assert_eq!(empty.total_messages, 0);
        let legacy = row(
            "2026-10-21",
            1,
            1.0,
            serde_json::json!([{"id":"a","name":"A"}]),
            serde_json::json!([]),
        );
        assert!(!aggregate(&[legacy]).unwrap().channel_counters_complete);
        assert!(
            aggregate(&[row(
                "2026-10-21",
                -1,
                1.0,
                serde_json::json!([]),
                serde_json::json!([])
            )])
            .is_err()
        );
        let large = row(
            "2026-10-21",
            i64::MAX,
            1.0,
            serde_json::json!([]),
            serde_json::json!([]),
        );
        assert!(aggregate(&[large.clone(), large]).is_err());
    }
}
