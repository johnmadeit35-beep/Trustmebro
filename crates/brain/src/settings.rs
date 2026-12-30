//! Owner-tunable behavior. A group stores only what it overrides; `merged` applies that to the defaults.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Sarcastic,
    Deadpan,
    Chaotic,
    Sleepy,
    Philosophical,
    Detective,
    Corporate,
    Dramatic,
    Confused,
    Suspicious,
    Npc,
    Mysterious,
    Overconfident,
    #[default]
    Chill,
}

impl Mood {
    pub const ALL: [Mood; 14] = [
        Mood::Sarcastic,
        Mood::Deadpan,
        Mood::Chaotic,
        Mood::Sleepy,
        Mood::Philosophical,
        Mood::Detective,
        Mood::Corporate,
        Mood::Dramatic,
        Mood::Confused,
        Mood::Suspicious,
        Mood::Npc,
        Mood::Mysterious,
        Mood::Overconfident,
        Mood::Chill,
    ];

    /// How the mood colors a reply. Goes into the prompt and is shown in the dashboard.
    pub fn hint(self) -> &'static str {
        match self {
            Mood::Sarcastic => "dry sarcasm, says the opposite of what is obviously true",
            Mood::Deadpan => "completely flat delivery, treats absurd things as normal",
            Mood::Chaotic => "unexpected turns, jumps to a strange but related thought",
            Mood::Sleepy => "low energy, wants to postpone everything",
            Mood::Philosophical => "finds fake deep meaning in small things",
            Mood::Detective => "notices inconsistencies, builds a case from tiny evidence",
            Mood::Corporate => "treats the chat like a failing office, meeting language used ironically",
            Mood::Dramatic => "reacts to minor events like historic tragedies",
            Mood::Confused => "genuinely unsure what is happening, asks the obvious question",
            Mood::Suspicious => "does not believe the story, wants a source",
            Mood::Npc => "talks like a video game side character with limited dialogue",
            Mood::Mysterious => "short cryptic remarks, implies knowing more",
            Mood::Overconfident => "absurdly sure of itself, takes credit for everything",
            Mood::Chill => "relaxed, friendly, says little",
        }
    }

    pub fn name(self) -> String {
        serde_json::to_value(self).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
    }

    pub fn parse(s: &str) -> Option<Mood> {
        serde_json::from_value(Value::String(s.to_lowercase())).ok()
    }
}

/// The sliders. 0..=100 unless noted. Each one is read by `effects`, the prompt or the offline model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personality {
    pub creativity: u8,
    pub sarcasm: u8,
    pub humor: u8,
    pub chaos: u8,
    pub roast: u8,
    pub brainrot: u8,
    pub seriousness: u8,
    pub curiosity: u8,
    pub reply_frequency: u8,
    pub sticker_frequency: u8,
    pub emoji_frequency: u8,
    pub response_length: u8,
    /// Messages, 10..=60.
    pub context_window: u8,
    /// Longest typing delay in seconds, 2..=20.
    pub typing_delay: u8,
    /// Days, 1..=180.
    pub memory_days: u8,
}

impl Default for Personality {
    fn default() -> Self {
        Personality {
            creativity: 65,
            sarcasm: 55,
            humor: 60,
            chaos: 30,
            roast: 45,
            brainrot: 20,
            seriousness: 40,
            curiosity: 40,
            reply_frequency: 50,
            sticker_frequency: 50,
            emoji_frequency: 20,
            response_length: 45,
            context_window: 30,
            typing_delay: 8,
            memory_days: 30,
        }
    }
}

impl Personality {
    pub fn clamped(mut self) -> Self {
        for v in [
            &mut self.creativity,
            &mut self.sarcasm,
            &mut self.humor,
            &mut self.chaos,
            &mut self.roast,
            &mut self.brainrot,
            &mut self.seriousness,
            &mut self.curiosity,
            &mut self.reply_frequency,
            &mut self.sticker_frequency,
            &mut self.emoji_frequency,
            &mut self.response_length,
        ] {
            *v = (*v).min(100);
        }
        self.context_window = self.context_window.clamp(10, 60);
        self.typing_delay = self.typing_delay.clamp(2, 20);
        self.memory_days = self.memory_days.clamp(1, 180);
        self
    }

    /// Model temperature: 0.2 at 0, 0.8 near the default, 1.2 at 100.
    pub fn temperature(&self) -> f32 {
        0.2 + self.creativity as f32 / 100.0
    }

    /// Word limit for unprompted remarks. The default lands on the 15 words the brief asks for.
    pub fn max_words(&self) -> usize {
        4 + (self.response_length as usize * 25) / 100
    }

    /// Word limit when someone asked a genuine question.
    pub fn max_answer_words(&self) -> usize {
        25 + self.response_length as usize
    }

    pub fn max_emojis(&self) -> usize {
        match self.emoji_frequency {
            0 => 0,
            1..=60 => 1,
            61..=85 => 2,
            _ => 3,
        }
    }

    /// Frequency sliders scale the base chance: 0 turns it off, 50 keeps it, 100 is four times.
    pub fn scale(slider: u8) -> f64 {
        let x = slider as f64 / 50.0;
        x * x
    }

    pub fn typing_range(&self) -> (f32, f32) {
        let max = self.typing_delay as f32;
        ((max / 4.0).max(1.0), max)
    }
}

pub const PRESETS: [(&str, &str, Personality); 9] = {
    const fn p(a: [u8; 12], context_window: u8, typing_delay: u8) -> Personality {
        Personality {
            creativity: a[0],
            sarcasm: a[1],
            humor: a[2],
            chaos: a[3],
            roast: a[4],
            brainrot: a[5],
            seriousness: a[6],
            curiosity: a[7],
            reply_frequency: a[8],
            sticker_frequency: a[9],
            emoji_frequency: a[10],
            response_length: a[11],
            context_window,
            typing_delay,
            memory_days: 30,
        }
    }
    [
        (
            "Balanced",
            "The default. Dry, helpful when asked, quiet the rest of the time.",
            p([65, 55, 60, 30, 45, 20, 40, 40, 50, 50, 20, 45], 30, 8),
        ),
        ("Certified Troll", "Talks more, roasts more, answers less seriously.", p([80, 85, 85, 65, 80, 45, 15, 35, 75, 65, 35, 40], 30, 6)),
        ("Brainrot Maximum", "Internet nonsense at full volume.", p([95, 50, 90, 95, 55, 100, 5, 40, 75, 85, 80, 35], 24, 4)),
        ("Silent Observer", "Almost never speaks first. Precise when it does.", p([55, 60, 55, 15, 25, 5, 55, 25, 15, 20, 5, 25], 40, 10)),
        ("Professional Hater", "Unimpressed by everything, including itself.", p([70, 95, 70, 35, 90, 20, 30, 20, 60, 40, 10, 40], 30, 7)),
        ("Philosophical", "Finds meaning where there is none.", p([85, 40, 50, 45, 20, 5, 55, 85, 45, 25, 5, 60], 40, 10)),
        ("Gaming Friend", "Knows the meta, remembers your losses.", p([65, 55, 70, 40, 60, 40, 35, 60, 60, 60, 30, 45], 36, 6)),
        ("Corporate Employee", "Per my last message.", p([60, 75, 65, 25, 35, 0, 50, 35, 50, 25, 0, 55], 30, 9)),
        ("Detective", "Remembers what you said yesterday.", p([65, 60, 55, 25, 55, 5, 50, 95, 50, 30, 5, 45], 50, 9)),
    ]
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoodPlan {
    /// `rotate` picks a new mood each day, `fixed` keeps one, `schedule` follows `slots`.
    pub mode: MoodMode,
    pub fixed: Mood,
    pub slots: Vec<MoodSlot>,
    /// Moods the rotation may use. Empty means all.
    pub pool: Vec<Mood>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MoodMode {
    #[default]
    Rotate,
    Fixed,
    Schedule,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoodSlot {
    /// Local time, `HH:MM`.
    pub from: String,
    pub mood: Mood,
}
impl Default for MoodPlan {
    fn default() -> Self {
        MoodPlan { mode: MoodMode::Rotate, fixed: Mood::Chill, slots: vec![], pool: vec![] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Weekend {
    #[default]
    Same,
    /// Longer intervals.
    Relaxed,
    /// Shorter intervals.
    More,
    Off,
}

/// Rare behaviors. `chance` is the likelihood per group per day that one of the enabled ones happens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RareEvents {
    pub chance: f32,
    pub caught_in_4k: bool,
    pub dead_chat: bool,
    pub fourth_wall: bool,
    pub patch_notes: bool,
    pub group_lore: bool,
    pub perfect_timing: bool,
    pub corporate: bool,
    pub anti_joke: bool,
    pub existential: bool,
    pub achievements: bool,
}
impl Default for RareEvents {
    fn default() -> Self {
        RareEvents {
            chance: 12.0,
            caught_in_4k: true,
            dead_chat: true,
            fourth_wall: true,
            patch_notes: true,
            group_lore: true,
            perfect_timing: true,
            corporate: true,
            anti_joke: true,
            existential: true,
            achievements: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupSettings {
    pub preset: String,
    pub personality: Personality,
    pub mood: MoodPlan,

    pub replies: bool,
    pub roasts: bool,
    pub stickers: bool,
    pub gifs: bool,
    pub reactions: bool,
    pub videos: bool,
    pub pictures: bool,
    pub jokes: bool,
    pub starters: bool,
    pub memory: bool,
    pub rare: RareEvents,

    /// Percent chance per ordinary message that the bot even considers speaking.
    pub reply_chance: f64,
    pub roast_chance: f64,
    pub sticker_chance: f64,
    pub max_spontaneous_per_day: u32,
    pub spontaneous_cooldown_min: u32,
    pub roast_cooldown_hours: u32,
    pub group_roast_cooldown_min: u32,
    /// Direct replies one member can get in ten minutes before the bot goes quiet on them.
    pub direct_limit: u32,

    pub timezone: String,
    pub quiet_from: String,
    pub quiet_to: String,
    /// Monday first.
    pub active_days: [bool; 7],
    pub weekend: Weekend,
    pub video_hours: [f32; 2],
    pub picture_hours: [f32; 2],
    pub joke_hours: [f32; 2],
    /// Percent chance that a planned slot of this type is kept.
    pub video_weight: u8,
    pub picture_weight: u8,
    pub joke_weight: u8,
    pub min_gap_min: u32,
    pub max_posts_per_day: u32,
    pub starter_after_hours: f32,

    /// Empty means every enabled source.
    pub sources: Vec<i64>,
    pub blocked_categories: Vec<String>,

    pub raw_retention_hours: u32,
    pub temp_context_hours: u32,

    /// Hamming distance (0..=64) under which two pictures count as the same.
    pub image_distance: u32,
    pub video_distance: u32,
    /// Similarity (0..=1) above which two jokes or captions count as the same.
    pub text_similarity: f64,
}

impl Default for GroupSettings {
    fn default() -> Self {
        GroupSettings {
            preset: "Balanced".into(),
            personality: Personality::default(),
            mood: MoodPlan::default(),
            replies: true,
            roasts: true,
            stickers: true,
            gifs: true,
            reactions: true,
            videos: true,
            pictures: true,
            jokes: true,
            starters: true,
            memory: true,
            rare: RareEvents::default(),
            reply_chance: 3.0,
            roast_chance: 2.0,
            sticker_chance: 1.0,
            max_spontaneous_per_day: 8,
            spontaneous_cooldown_min: 15,
            roast_cooldown_hours: 6,
            group_roast_cooldown_min: 60,
            direct_limit: 20,
            timezone: "Europe/Istanbul".into(),
            quiet_from: "01:00".into(),
            quiet_to: "09:00".into(),
            active_days: [true; 7],
            weekend: Weekend::Same,
            video_hours: [6.0, 9.0],
            picture_hours: [4.0, 8.0],
            joke_hours: [8.0, 12.0],
            video_weight: 100,
            picture_weight: 100,
            joke_weight: 100,
            min_gap_min: 75,
            max_posts_per_day: 8,
            starter_after_hours: 6.0,
            sources: vec![],
            blocked_categories: vec![],
            raw_retention_hours: 48,
            temp_context_hours: 96,
            image_distance: 8,
            video_distance: 10,
            text_similarity: 0.8,
        }
    }
}

impl GroupSettings {
    /// Applies a group's stored overrides. Unknown or mistyped fields fall back to the defaults.
    pub fn merged(defaults: &GroupSettings, patch: &Value) -> GroupSettings {
        let mut base = serde_json::to_value(defaults).unwrap_or_default();
        deep_merge(&mut base, patch);
        serde_json::from_value::<GroupSettings>(base).unwrap_or_else(|_| defaults.clone()).clamped()
    }

    /// Bounds every number so no request can switch off a safety limit by sending nonsense.
    pub fn clamped(mut self) -> Self {
        self.personality = self.personality.clamped();
        for c in [&mut self.reply_chance, &mut self.roast_chance, &mut self.sticker_chance] {
            *c = if c.is_finite() { c.clamp(0.0, 100.0) } else { 0.0 };
        }
        self.max_spontaneous_per_day = self.max_spontaneous_per_day.min(200);
        self.direct_limit = self.direct_limit.clamp(1, 60);
        for h in [&mut self.video_hours, &mut self.picture_hours, &mut self.joke_hours] {
            h[0] = if h[0].is_finite() { h[0].clamp(0.5, 168.0) } else { 6.0 };
            h[1] = if h[1].is_finite() { h[1].clamp(h[0], 336.0) } else { h[0] };
        }
        for w in [&mut self.video_weight, &mut self.picture_weight, &mut self.joke_weight] {
            *w = (*w).min(100);
        }
        self.max_posts_per_day = self.max_posts_per_day.min(48);
        self.min_gap_min = self.min_gap_min.min(1440);
        self.starter_after_hours = if self.starter_after_hours.is_finite() { self.starter_after_hours.clamp(1.0, 336.0) } else { 6.0 };
        self.raw_retention_hours = self.raw_retention_hours.clamp(1, 24 * 14);
        self.temp_context_hours = self.temp_context_hours.clamp(1, 24 * 14);
        self.image_distance = self.image_distance.min(64);
        self.video_distance = self.video_distance.min(64);
        self.text_similarity = if self.text_similarity.is_finite() { self.text_similarity.clamp(0.3, 1.0) } else { 0.8 };
        self.rare.chance = if self.rare.chance.is_finite() { self.rare.chance.clamp(0.0, 100.0) } else { 0.0 };
        if self.timezone.parse::<chrono_tz::Tz>().is_err() {
            self.timezone = "Europe/Istanbul".into();
        }
        for t in [&mut self.quiet_from, &mut self.quiet_to] {
            if crate::schedule::minutes(t).is_none() {
                *t = "00:00".into();
            }
        }
        self.mood.slots.retain(|s| crate::schedule::minutes(&s.from).is_some());
        self.mood.slots.sort_by(|a, b| a.from.cmp(&b.from));
        self
    }

    pub fn tz(&self) -> chrono_tz::Tz {
        self.timezone.parse().unwrap_or(chrono_tz::Europe::Istanbul)
    }

    /// The mood for this moment. `seed` keeps daily rotation stable for one group for the whole day.
    pub fn mood_at(&self, seed: i64, now: i64) -> Mood {
        let (day, minute) = crate::schedule::local(self.tz(), now);
        match self.mood.mode {
            MoodMode::Fixed => self.mood.fixed,
            MoodMode::Schedule if !self.mood.slots.is_empty() => {
                let due = self.mood.slots.iter().rev().find(|s| crate::schedule::minutes(&s.from).is_some_and(|m| m <= minute));
                // Before the first slot of the day, yesterday's last one still applies.
                due.or(self.mood.slots.last()).map(|s| s.mood).unwrap_or_default()
            }
            _ => {
                let pool: &[Mood] = if self.mood.pool.is_empty() { &Mood::ALL } else { &self.mood.pool };
                let mixed = (day ^ seed).wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64).unsigned_abs();
                pool[((mixed >> 17) % pool.len() as u64) as usize]
            }
        }
    }
}

pub fn deep_merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                deep_merge(b.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn group_overrides_keep_other_defaults() {
        let d = GroupSettings::default();
        let s = GroupSettings::merged(&d, &json!({"roasts": false, "personality": {"sarcasm": 90}}));
        assert!(!s.roasts);
        assert_eq!(s.personality.sarcasm, 90);
        assert_eq!(s.personality.humor, d.personality.humor);
        assert_eq!(s.reply_chance, 3.0);
    }

    #[test]
    fn nonsense_is_bounded() {
        let d = GroupSettings::default();
        let s = GroupSettings::merged(
            &d,
            &json!({"reply_chance": 9000, "video_hours": [9, 2], "timezone": "Mars/Base", "personality": {"typing_delay": 0}}),
        );
        assert_eq!(s.reply_chance, 100.0);
        assert!(s.video_hours[1] >= s.video_hours[0]);
        assert_eq!(s.timezone, "Europe/Istanbul");
        assert_eq!(s.personality.typing_delay, 2);
        assert_eq!(GroupSettings::merged(&d, &json!({"roasts": "yes please"})), d);
    }

    #[test]
    fn mood_is_stable_within_a_day_and_rotates() {
        let s = GroupSettings::default();
        let t = 1_800_000_000;
        assert_eq!(s.mood_at(7, t), s.mood_at(7, t + 60));
        let seen: std::collections::HashSet<_> = (0..40).map(|d| s.mood_at(7, t + d * crate::DAY)).collect();
        assert!(seen.len() > 6, "rotation should visit many moods, saw {}", seen.len());
    }

    #[test]
    fn scheduled_mood_wraps_past_midnight() {
        let mut s = GroupSettings { timezone: "UTC".into(), ..Default::default() };
        s.mood = MoodPlan {
            mode: MoodMode::Schedule,
            slots: vec![MoodSlot { from: "08:00".into(), mood: Mood::Chill }, MoodSlot { from: "23:00".into(), mood: Mood::Sleepy }],
            ..Default::default()
        };
        let midnight = 1_800_000_000 / crate::DAY * crate::DAY;
        assert_eq!(s.mood_at(1, midnight + 3600), Mood::Sleepy);
        assert_eq!(s.mood_at(1, midnight + 9 * 3600), Mood::Chill);
    }
}
