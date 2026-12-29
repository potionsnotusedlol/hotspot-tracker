//! Browser sessions held in memory, so a restart signs everyone out.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::auth::tokens;
use crate::users::Role;

/// A session unused for this long is gone.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Above this number the oldest anonymous session makes room for a new one.
const MAX_SESSIONS: usize = 10_000;

/// The signed-in account of a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebUser {
    pub email: String,
    pub role: Role,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub user: Option<WebUser>,
    /// Has to come back with every request that changes something.
    pub csrf: String,
    /// Shown once on the next page that has a place for it.
    pub message: Option<String>,
    pub error: Option<String>,
    /// The page a guest wanted before being sent to the login form.
    pub saved_path: Option<String>,
    last_seen: Instant,
}

/// Sessions by the hash of the token in the cookie.
pub struct Sessions {
    entries: Mutex<HashMap<String, Session>>,
    capacity: usize,
}

impl Sessions {
    pub fn new() -> Self {
        Self::with_capacity(MAX_SESSIONS)
    }

    fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Mutex::default(),
            capacity,
        }
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        // No code panics while holding the lock, so the data of a poisoned lock is whole.
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a session and returns the token for the cookie with a copy of the session.
    pub fn create(&self, user: Option<WebUser>) -> (String, Session) {
        let token = tokens::generate();
        let session = Session {
            user,
            csrf: tokens::generate(),
            message: None,
            error: None,
            saved_path: None,
            last_seen: Instant::now(),
        };
        let mut entries = self.entries();
        if entries.len() >= self.capacity {
            make_room(&mut entries);
        }
        entries.insert(tokens::hash(&token), session.clone());
        (token, session)
    }

    /// The session of the token, unless it is unknown or idle for too long.
    pub fn get(&self, token: &str) -> Option<Session> {
        let key = tokens::hash(token);
        let mut entries = self.entries();
        let session = entries.get_mut(&key)?;
        if session.last_seen.elapsed() >= IDLE_TIMEOUT {
            entries.remove(&key);
            return None;
        }
        session.last_seen = Instant::now();
        Some(session.clone())
    }

    /// Changes a session that still exists.
    pub fn update(&self, token: &str, change: impl FnOnce(&mut Session)) {
        if let Some(session) = self.entries().get_mut(&tokens::hash(token)) {
            change(session);
        }
    }

    /// Returns the pending message and error and forgets them.
    pub fn take_flash(&self, token: &str) -> (Option<String>, Option<String>) {
        let mut flash = (None, None);
        self.update(token, |session| {
            flash = (session.message.take(), session.error.take());
        });
        flash
    }

    pub fn remove(&self, token: &str) {
        self.entries().remove(&tokens::hash(token));
    }
}

impl Default for Sessions {
    fn default() -> Self {
        Self::new()
    }
}

/// Drops idle sessions and, if there is still no room, the oldest anonymous one.
fn make_room(entries: &mut HashMap<String, Session>) {
    let before = entries.len();
    entries.retain(|_, session| session.last_seen.elapsed() < IDLE_TIMEOUT);
    if entries.len() < before {
        return;
    }
    let oldest = entries
        .iter()
        .min_by_key(|(_, session)| (session.user.is_some(), session.last_seen))
        .map(|(key, _)| key.clone());
    if let Some(key) = oldest {
        entries.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> Option<WebUser> {
        Some(WebUser {
            email: "user@example.com".to_owned(),
            role: Role::User,
        })
    }

    #[test]
    fn a_session_is_found_only_by_its_token() {
        let sessions = Sessions::new();
        let (token, created) = sessions.create(user());
        let (other, _) = sessions.create(None);

        assert_eq!(sessions.get(&token).unwrap().user, created.user);
        assert_eq!(sessions.get(&other).unwrap().user, None);
        assert!(sessions.get("made-up").is_none());
        sessions.remove(&token);
        assert!(sessions.get(&token).is_none());
    }

    #[test]
    fn a_flash_message_is_read_once() {
        let sessions = Sessions::new();
        let (token, _) = sessions.create(None);
        sessions.update(&token, |session| session.message = Some("done".to_owned()));

        assert_eq!(sessions.take_flash(&token), (Some("done".to_owned()), None));
        assert_eq!(sessions.take_flash(&token), (None, None));
    }

    #[test]
    fn anonymous_sessions_give_way_first_when_the_store_is_full() {
        let sessions = Sessions::with_capacity(2);
        let (signed_in, _) = sessions.create(user());
        let (anonymous, _) = sessions.create(None);
        let (newest, _) = sessions.create(None);

        assert!(sessions.get(&signed_in).is_some());
        assert!(sessions.get(&anonymous).is_none());
        assert!(sessions.get(&newest).is_some());
    }
}
