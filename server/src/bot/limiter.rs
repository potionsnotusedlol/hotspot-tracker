//! The limit of the messages of one chat within a minute (FR-TG-09). The counters live in memory.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Answer to the first message over the limit.
pub const WARNING: &str = "Слишком много сообщений. Подождите минуту.";
const WINDOW: Duration = Duration::from_secs(60);

/// What to do with a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Warn,
    Ignore,
}

#[derive(Clone, Copy)]
struct Window {
    start: Instant,
    count: u32,
}

impl Window {
    fn ended_by(self, now: Instant) -> bool {
        now.duration_since(self.start) >= WINDOW
    }
}

#[derive(Default)]
struct State {
    windows: HashMap<i64, Window>,
    next_cleanup: Option<Instant>,
}

/// The first message over the limit is answered with a warning, the next ones are ignored until
/// the minute of the chat ends.
pub struct ChatRateLimiter {
    limit: u32,
    state: Mutex<State>,
}

impl ChatRateLimiter {
    pub fn new(limit: u32) -> Self {
        Self {
            limit,
            state: Mutex::default(),
        }
    }

    /// Counts a message of a chat.
    pub fn register(&self, chat_id: i64) -> Verdict {
        self.register_at(chat_id, Instant::now())
    }

    /// [`Self::register`] at a given time.
    pub fn register_at(&self, chat_id: i64, now: Instant) -> Verdict {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        // Without this the map keeps every chat that has ever written.
        if state.next_cleanup.is_none_or(|due| now >= due) {
            state.windows.retain(|_, window| !window.ended_by(now));
            state.next_cleanup = Some(now + WINDOW);
        }
        let limit = self.limit;
        let window = state
            .windows
            .entry(chat_id)
            .and_modify(|window| {
                if window.ended_by(now) {
                    *window = Window {
                        start: now,
                        count: 1,
                    };
                } else {
                    // The count stops growing once the chat is ignored.
                    window.count = (window.count + 1).min(limit.saturating_add(2));
                }
            })
            .or_insert(Window {
                start: now,
                count: 1,
            });
        if window.count <= limit {
            Verdict::Allowed
        } else if window.count == limit.saturating_add(1) {
            Verdict::Warn
        } else {
            Verdict::Ignore
        }
    }

    /// Chats with a window in memory.
    pub fn tracked_chats(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .windows
            .len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_once_and_then_ignores_until_the_minute_ends() {
        let limiter = ChatRateLimiter::new(20);
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        for message in 1..=20 {
            assert_eq!(limiter.register_at(1, start), Verdict::Allowed, "{message}");
        }
        assert_eq!(limiter.register_at(1, start), Verdict::Warn);
        assert_eq!(limiter.register_at(1, start), Verdict::Ignore);
        assert_eq!(limiter.register_at(1, at(59)), Verdict::Ignore);
        for message in 1..=20 {
            assert_eq!(
                limiter.register_at(1, at(60)),
                Verdict::Allowed,
                "{message}"
            );
        }
        assert_eq!(limiter.register_at(1, at(60)), Verdict::Warn);
    }

    #[test]
    fn each_chat_has_its_own_count_and_quiet_chats_are_forgotten() {
        let limiter = ChatRateLimiter::new(1);
        let start = Instant::now();
        assert_eq!(limiter.register_at(1, start), Verdict::Allowed);
        assert_eq!(limiter.register_at(1, start), Verdict::Warn);
        assert_eq!(limiter.register_at(2, start), Verdict::Allowed);
        assert_eq!(
            limiter.register_at(3, start + Duration::from_secs(120)),
            Verdict::Allowed
        );
        assert_eq!(limiter.tracked_chats(), 1);
    }
}
