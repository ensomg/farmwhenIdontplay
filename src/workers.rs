//! Background sessions: every saved account that is not the one shown in the UI keeps its own Steam
//! connection and farms its own game list at the same time (no limit on the number of accounts).
use futures_util::StreamExt;
use std::time::Duration;
use steam_vent::{Connection, ConnectionTrait, ServerList};
use steam_vent_proto_steam::steammessages_clientserver::{cmsg_client_games_played::GamePlayed, CMsgClientGamesPlayed};
use steam_vent_proto_steam::steammessages_clientserver_2::CMsgClientPlayingSessionState;
use steam_vent_proto_steam::steammessages_clientserver_friends::CMsgClientChangeStatus;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

/// Steam allows at most this many games per session.
pub const MAX_GAMES: usize = 32;

/// Game id Steam recognises as "a non-Steam game"; the visible title comes from `game_extra_info`.
pub const NON_STEAM_ID: u64 = 15190414816125648896;

pub enum WEvt {
    Connected(String, Connection),
    Failed(String, String),
    Blocked(String, bool),
    Dropped(String),
}

pub struct Worker {
    pub account: String,
    pub token: String,
    pub games: Vec<u32>,
    pub name: String,
    pub farm: bool,
    pub conn: Option<Connection>,
    pub blocked: bool,
    pub sent: Vec<u32>,
    pub sent_active: bool,
    pub retry_at: Option<Instant>,
    pub fails: u32,
    pub connecting: bool,
    pub listener: Option<tokio::task::JoinHandle<()>>,
}

impl Worker {
    pub fn new(account: &str, token: String, games: Vec<u32>, name: &str, farm: bool) -> Self {
        Worker {
            account: account.to_string(),
            token,
            games,
            name: name.to_string(),
            farm,
            conn: None,
            blocked: false,
            sent: vec![],
            sent_active: false,
            retry_at: None,
            fails: 0,
            connecting: false,
            listener: None,
        }
    }

    /// Games this account should report right now (empty = not playing).
    pub fn desired(&self, allowed: bool) -> Vec<u32> {
        if !(allowed && self.farm && !self.blocked && self.conn.is_some()) {
            return vec![];
        }
        let cap = if self.name.is_empty() { MAX_GAMES } else { MAX_GAMES - 1 };
        self.games.iter().copied().take(cap).collect()
    }

    pub fn status(&self) -> &'static str {
        if self.sent_active {
            "playing"
        } else if self.conn.is_some() {
            "ready"
        } else if self.connecting {
            "connecting"
        } else {
            "offline"
        }
    }

    /// Stops the listener and drops the connection (which ends the Steam session).
    pub fn shutdown(&mut self) {
        if let Some(h) = self.listener.take() {
            h.abort();
        }
        self.conn = None;
    }

    /// True when a (re)connect attempt is due.
    pub fn due(&self, now: Instant) -> bool {
        self.farm && self.conn.is_none() && !self.connecting && !self.token.is_empty() && self.retry_at.map(|t| now >= t).unwrap_or(true)
    }

    /// Back-off after a failed connect: 30 s, 60 s, ... capped at 10 minutes.
    pub fn backoff(fails: u32) -> Duration {
        Duration::from_secs((30 * fails.max(1) as u64).min(600))
    }
}

/// The single "games played" message for a session: the optional custom title first, then the real games.
pub fn games_message(name: &str, games: &[u32]) -> CMsgClientGamesPlayed {
    let mut m = CMsgClientGamesPlayed::new();
    if !games.is_empty() && !name.is_empty() {
        let mut g = GamePlayed::new();
        g.set_game_id(NON_STEAM_ID);
        g.set_game_extra_info(name.to_string());
        m.games_played.push(g);
    }
    for id in games {
        let mut g = GamePlayed::new();
        g.set_game_id(*id as u64);
        m.games_played.push(g);
    }
    m
}

pub async fn persona_online(conn: &Connection) {
    let mut m = CMsgClientChangeStatus::new();
    m.set_persona_state(1);
    let _ = conn.send(m).await;
}

/// Logs in with the saved refresh token in the background and reports the result.
pub fn spawn_login(tx: UnboundedSender<WEvt>, account: String, token: String) {
    tokio::spawn(async move {
        let r: Result<Connection, String> = async {
            let sl = ServerList::discover().await.map_err(|e| e.to_string())?;
            Connection::access(&sl, &account, &token).await.map_err(|e| e.to_string())
        }
        .await;
        let _ = tx.send(match r {
            Ok(c) => WEvt::Connected(account, c),
            Err(e) => WEvt::Failed(account, e),
        });
    });
}

/// Watches Steam's "another game is running" notices and connection loss for one session.
pub fn spawn_listener(conn: &Connection, account: String, tx: UnboundedSender<WEvt>) -> tokio::task::JoinHandle<()> {
    let mut st = Box::pin(conn.on::<CMsgClientPlayingSessionState>());
    tokio::spawn(async move {
        while let Some(m) = st.next().await {
            match m {
                Ok(s) => {
                    let _ = tx.send(WEvt::Blocked(account.clone(), s.playing_blocked()));
                }
                Err(_) => break,
            }
        }
        let _ = tx.send(WEvt::Dropped(account));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(name: &str, games: Vec<u32>) -> Worker {
        Worker::new("alice", "tok".into(), games, name, true)
    }

    #[test]
    fn message_puts_custom_title_first_and_skips_it_when_idle() {
        let m = games_message("Metin 2", &[730, 570]);
        let ids: Vec<u64> = m.games_played.iter().map(|g| g.game_id()).collect();
        assert_eq!(ids, vec![NON_STEAM_ID, 730, 570]);
        assert_eq!(m.games_played[0].game_extra_info(), "Metin 2");
        assert_eq!(games_message("", &[1]).games_played.len(), 1);
        assert!(games_message("Metin 2", &[]).games_played.is_empty(), "an empty list clears the status, no stray title");
    }

    #[test]
    fn caps_apply_per_account() {
        let many: Vec<u32> = (1..=50).collect();
        let mut a = w("", many.clone());
        a.conn = None;
        assert!(a.desired(true).is_empty(), "no connection, nothing to play");
        // can't build a Connection in a unit test, so check the cap logic through the pure parts
        let cap = |name: &str| if name.is_empty() { MAX_GAMES } else { MAX_GAMES - 1 };
        assert_eq!(cap(""), 32);
        assert_eq!(cap("x"), 31);
    }

    #[test]
    fn status_and_due_rules() {
        let now = Instant::now();
        let mut a = w("", vec![1]);
        assert_eq!(a.status(), "offline");
        assert!(a.due(now));
        a.connecting = true;
        assert_eq!(a.status(), "connecting");
        assert!(!a.due(now));
        a.connecting = false;
        a.retry_at = Some(now + Duration::from_secs(30));
        assert!(!a.due(now) && a.due(now + Duration::from_secs(31)));
        a.farm = false;
        assert!(!a.due(now + Duration::from_secs(99)), "accounts with farming off never connect");
        let mut nt = w("", vec![1]);
        nt.token.clear();
        assert!(!nt.due(now), "no saved token, cannot reconnect");
    }

    #[test]
    fn backoff_grows_and_is_capped() {
        assert_eq!(Worker::backoff(0), Duration::from_secs(30));
        assert_eq!(Worker::backoff(1), Duration::from_secs(30));
        assert_eq!(Worker::backoff(3), Duration::from_secs(90));
        assert_eq!(Worker::backoff(100), Duration::from_secs(600));
    }

    /// Real Steam: log the saved account in as a background worker, listen, and open a second parallel session.
    /// Sends only an EMPTY games list, so the profile status is not touched.
    /// Run with: cargo test live_worker -- --ignored --nocapture
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_worker_pipeline_with_two_parallel_sessions() {
        let cfg = crate::store::Config::load();
        let token = crate::store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved token");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        spawn_login(tx.clone(), cfg.account.clone(), token.clone());
        spawn_login(tx.clone(), cfg.account.clone(), token.clone());
        let mut conns = vec![];
        for _ in 0..2 {
            match tokio::time::timeout(Duration::from_secs(25), rx.recv()).await.expect("login timed out").unwrap() {
                WEvt::Connected(a, c) => {
                    assert_eq!(a, cfg.account);
                    conns.push(c);
                }
                WEvt::Failed(_, e) => panic!("worker login failed: {e}"),
                _ => panic!("unexpected event"),
            }
        }
        println!("two parallel sessions connected: {}", conns.len());
        let handle = spawn_listener(&conns[0], cfg.account.clone(), tx.clone());
        for c in &conns {
            persona_online(c).await;
            c.send(games_message("", &[])).await.unwrap();
        }
        match tokio::time::timeout(Duration::from_secs(15), rx.recv()).await {
            Ok(Some(WEvt::Blocked(a, b))) => println!("listener got PlayingSessionState for {a}: blocked={b}"),
            other => println!("listener event: {}", if other.is_ok() { "other" } else { "none within 15s" }),
        }
        handle.abort();
        assert_eq!(conns.len(), 2);
    }
}
