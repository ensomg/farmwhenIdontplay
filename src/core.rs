use crate::store::{self, AccountEntry, Config, GuardStore, Profile};
use crate::workers::{self, WEvt, Worker, MAX_GAMES, NON_STEAM_ID};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use steam_vent::auth::{DeviceConfirmationHandler, UserProvidedAuthConfirmationHandler};
use steam_vent::connection::UnAuthenticatedConnection;
use steam_vent::{Connection, ConnectionTrait, ServerList};
use steam_vent_proto_steam::steammessages_clientserver::{cmsg_client_games_played::GamePlayed, CMsgClientGamesPlayed};
use steam_vent_proto_steam::steammessages_clientserver_2::{
    CMsgClientPlayingSessionState, CMsgClientRequestFreeLicense, CMsgClientRequestFreeLicenseResponse,
};
use steam_vent_proto_steam::steammessages_clientserver_friends::{CMsgClientAddFriend, CMsgClientAddFriendResponse, CMsgClientChangeStatus, CMsgClientFriendsList};
use steam_vent_proto_steam::steammessages_friendmessages_steamclient::{CFriendMessages_IncomingMessage_Notification, CFriendMessages_SendMessage_Request};
use steam_vent_proto_steam::steammessages_auth_steamclient::{CAuthentication_AccessToken_GenerateForApp_Request, ETokenRenewalType};
use steam_vent_proto_steam::steammessages_player_steamclient::CPlayer_GetOwnedGames_Request;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

pub enum Cmd {
    Ready,
    Login { account: String, password: String, code: String, remember: bool },
    Logout,
    AddAccount,
    Switch(String),
    RemoveAccount(String),
    AccountFarm(String, bool),
    QrStart,
    QrCancel,
    Start(bool),
    Settings(Value),
    Profile { op: String, name: String },
    I18n(String, std::collections::HashMap<String, String>),
    Pin { op: String, old: String, pin: String },
    Unlock(String),
    Backup(String),
    Diag,
    Verify,
    Geom(i32, i32, u32, u32, bool),
    Library,
    ScanCards,
    Inventory,
    FetchFree,
    Activate(Vec<u32>),
    AddFriends(Vec<String>),
}

pub type Emit = Box<dyn Fn(Value) + Send>;


type Sess = Pin<Box<dyn futures_util::Stream<Item = Result<CMsgClientPlayingSessionState, steam_vent::NetworkError>> + Send>>;

struct Core {
    cfg: Config,
    emit: Emit,
    conn: Option<Connection>,
    running: bool,
    blocked: bool,
    focused: bool,
    sched_ok: bool,
    pw: String,
    sent: Vec<u32>,
    sent_active: bool,
    retry_at: Option<tokio::time::Instant>,
    cards: Vec<u32>,
    new_conn: bool,
    connecting: bool,
    token: String,
    token_fail: u32,
    run_started: Option<tokio::time::Instant>,
    qr_task: Option<tokio::task::JoinHandle<()>>,
    friend_task: Option<tokio::task::JoinHandle<()>>,
    reply_task: Option<tokio::task::JoinHandle<()>>,
    qtx: UnboundedSender<(String, String, Connection)>,
    workers: Vec<Worker>,
    wtx: UnboundedSender<WEvt>,
}

impl Core {
    fn log(&self, m: impl Into<String>) {
        let m = m.into();
        crate::diag::log(&m);
        (self.emit)(json!({"t":"log","msg":m}));
    }

    /// Steam window focus only pauses farming when "Always on" is off.
    fn focus_pause(&self) -> bool {
        focus_pauses(self.focused, self.cfg.always)
    }

    /// Log with an English template + params; the UI translates the template and fills the params.
    fn logp(&self, m: &str, p: Value) {
        crate::diag::log(&format!("{m} {p}"));
        (self.emit)(json!({"t":"log","msg":m,"p":p}));
    }

    /// Native-side string in the user's language (falls back to the English text).
    fn tr(&self, s: &str) -> String {
        self.cfg.i18n.get(s).cloned().unwrap_or_else(|| s.to_string())
    }

    fn notify(&self, title: &str, body: &str) {
        if self.cfg.notify_off {
            return;
        }
        let (t, b) = (title.to_string(), body.to_string());
        std::thread::spawn(move || {
            let _ = winrt_notification::Toast::new(winrt_notification::Toast::POWERSHELL_APP_ID)
                .title(&t)
                .text1(&b)
                .show();
        });
    }

    fn state(&self) -> Value {
        let pause = if self.blocked { "blocked" } else if self.focus_pause() { "focus" } else if !self.sched_ok { "schedule" } else { "" };
        let c = &self.cfg;
        json!({"t":"state","loggedIn":self.conn.is_some(),"account":c.account,
            "running":self.running,"pause":pause,"games":c.games,"name":c.custom_name,
            "cards":c.cards_mode,"autoPackages":c.auto_packages,
            "remember":c.remember,"connecting":self.connecting,"always":c.always,"autostart":c.autostart,
            "bootVisible":c.boot_visible,"keepAwake":c.keep_awake,"closeToTray":!c.exit_on_close,
            "resumeLaunch":c.resume_launch,"notify":!c.notify_off,"hotkey":!c.hotkey_off,
            "schedOn":c.sched_on,"schedStart":c.sched_start,"schedEnd":c.sched_end,"stopAfter":c.stop_after,
            "cardsThenHours":c.cards_then_hours,"autoAccept":c.auto_accept,
            "friendLimit":if c.friend_limit == 0 { 30 } else { c.friend_limit },
            "profiles":c.profiles.iter().map(|p| json!({"name":p.name,"games":p.games})).collect::<Vec<_>>(),
            "accounts":c.accounts.iter().map(|a| {
                let status = if a.account == c.account {
                    if self.sent_active { "playing" } else if self.conn.is_some() { "ready" } else if self.connecting { "connecting" } else { "offline" }
                } else {
                    self.workers.iter().find(|w| w.account == a.account).map(|w| w.status()).unwrap_or("offline")
                };
                json!({"account":a.account,"active":a.account==c.account,"farm":a.farm,"status":status,"games":a.games.len()})
            }).collect::<Vec<_>>(),
            "farming":(self.sent_active as usize) + self.workers.iter().filter(|w| w.sent_active).count(),
            "hasPin":!c.pin_hash.is_empty(),"invisible":c.invisible,"promoWatch":c.promo_watch,"autoReply":c.auto_reply,"replyText":c.reply_text,
            "active":self.sent_active,
            "steamid": self.conn.as_ref().map(|conn| u64::from(conn.steam_id()).to_string())})
    }
    fn push(&self) {
        (self.emit)(self.state());
    }

    fn stats(&self) -> Value {
        let (today, _) = crate::focus::now();
        let day = |k: i64| self.cfg.days.get(&k.to_string()).copied().unwrap_or(0);
        let week: u64 = (0..7).map(|i| day(today - i)).sum();
        let days: Vec<u64> = (0..7).rev().map(|i| day(today - i)).collect();
        json!({"t":"stats","games":self.cfg.stats,"today":day(today),"week":week,"days":days,"todayNum":today})
    }

    fn sender(&self) -> Arc<dyn Fn(Value) + Send + Sync> {
        let tx = EMIT_TX.get().unwrap().clone();
        Arc::new(move |v| {
            let _ = tx.send(v);
        })
    }

    fn target_games(&self) -> Vec<u32> {
        let src: &Vec<u32> = if self.cfg.cards_mode && !self.cards.is_empty() { &self.cards } else { &self.cfg.games };
        let cap = if self.cfg.custom_name.is_empty() { MAX_GAMES } else { MAX_GAMES - 1 };
        src.iter().copied().take(cap).collect()
    }

    fn upsert_account(&mut self) {
        if self.token.is_empty() || self.cfg.account.is_empty() {
            return;
        }
        let mut e = AccountEntry {
            farm: true,
            account: self.cfg.account.clone(),
            token_blob: self.cfg.token_blob.clone(),
            games: self.cfg.games.clone(),
            name: self.cfg.custom_name.clone(),
        };
        match self.cfg.accounts.iter_mut().find(|a| a.account == e.account) {
            Some(x) => {
                e.farm = x.farm;
                *x = e;
            }
            None => self.cfg.accounts.push(e),
        }
    }

    fn active_farm(&self) -> bool {
        self.cfg.accounts.iter().find(|a| a.account == self.cfg.account).map(|a| a.farm).unwrap_or(true)
    }

    /// Keeps exactly one background worker per saved account that is not the active one.
    fn sync_workers(&mut self) {
        let active = self.cfg.account.clone();
        let entries = self.cfg.accounts.clone();
        for w in self.workers.iter_mut() {
            if w.account == active || !entries.iter().any(|e| e.account == w.account) {
                w.shutdown();
            }
        }
        self.workers.retain(|w| w.account != active && entries.iter().any(|e| e.account == w.account));
        for e in entries.iter().filter(|e| e.account != active) {
            let token = store::unprotect(&e.token_blob).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
            match self.workers.iter_mut().find(|w| w.account == e.account) {
                Some(w) => {
                    w.games = e.games.clone();
                    w.name = e.name.clone();
                    w.farm = e.farm;
                    if w.token.is_empty() {
                        w.token = token;
                    }
                }
                None => self.workers.push(Worker::new(&e.account, token, e.games.clone(), &e.name, e.farm)),
            }
        }
    }

    /// Once a second: connect due accounts (one per tick, to be gentle with Steam) and sync their play state.
    async fn drive_workers(&mut self) {
        self.sync_workers();
        let allowed = self.running && self.sched_ok && !self.focus_pause();
        let now = tokio::time::Instant::now();
        let (mut started, mut changed) = (false, false);
        for w in self.workers.iter_mut() {
            if !started && w.due(now) {
                w.connecting = true;
                started = true;
                changed = true;
                workers::spawn_login(self.wtx.clone(), w.account.clone(), w.token.clone());
                continue;
            }
            let Some(conn) = w.conn.clone() else { continue };
            let want = w.desired(allowed);
            let playing = !want.is_empty();
            if want == w.sent && playing == w.sent_active {
                continue;
            }
            changed = true;
            if conn.send(workers::games_message(&w.name, &want)).await.is_ok() {
                w.sent = want;
                w.sent_active = playing;
            } else {
                w.shutdown();
                w.sent_active = false;
                w.sent.clear();
                w.retry_at = Some(now + Duration::from_secs(15));
            }
        }
        if changed {
            self.push();
        }
    }

    async fn on_wevt(&mut self, ev: WEvt) {
        let now = tokio::time::Instant::now();
        match ev {
            WEvt::Connected(acct, conn) => {
                let tx = self.wtx.clone();
                if let Some(w) = self.workers.iter_mut().find(|w| w.account == acct) {
                    w.connecting = false;
                    w.fails = 0;
                    w.blocked = false;
                    w.sent.clear();
                    w.sent_active = false;
                    w.listener = Some(workers::spawn_listener(&conn, acct.clone(), tx));
                    workers::persona_online(&conn).await;
                    w.conn = Some(conn);
                    self.logp("Account connected: {account}", json!({"account": acct}));
                }
            }
            WEvt::Failed(acct, e) => {
                if let Some(w) = self.workers.iter_mut().find(|w| w.account == acct) {
                    w.connecting = false;
                    w.fails += 1;
                    w.retry_at = Some(now + Worker::backoff(w.fails));
                }
                self.logp("Account {account} could not connect: {e}", json!({"account": acct, "e": e}));
            }
            WEvt::Blocked(acct, b) => {
                if let Some(w) = self.workers.iter_mut().find(|w| w.account == acct) {
                    w.blocked = b;
                }
            }
            WEvt::Dropped(acct) => {
                let mut lost = false;
                if let Some(w) = self.workers.iter_mut().find(|w| w.account == acct) {
                    if w.conn.is_some() {
                        w.conn = None;
                        w.listener = None;
                        w.sent.clear();
                        w.sent_active = false;
                        w.retry_at = Some(now + Duration::from_secs(15));
                        lost = true;
                    }
                }
                if lost {
                    self.logp("Account {account} disconnected", json!({"account": acct}));
                }
            }
        }
        self.push();
    }

    /// Moves the active account's live session into the background (it keeps farming) before another becomes active.
    fn demote_active(&mut self) {
        let Some(conn) = self.conn.take() else { return };
        if let Some(h) = self.friend_task.take() {
            h.abort();
        }
        if let Some(h) = self.reply_task.take() {
            h.abort();
        }
        let account = self.cfg.account.clone();
        self.upsert_account();
        if account.is_empty() || self.token.is_empty() {
            // a password-only login has no saved token, so it cannot live on as a background session
            self.sent.clear();
            self.sent_active = false;
            return;
        }
        let farm = self.active_farm();
        let mut w = Worker::new(&account, self.token.clone(), self.cfg.games.clone(), &self.cfg.custom_name, farm);
        w.listener = Some(workers::spawn_listener(&conn, account.clone(), self.wtx.clone()));
        w.conn = Some(conn);
        w.sent = std::mem::take(&mut self.sent);
        w.sent_active = self.sent_active;
        w.blocked = self.blocked;
        self.sent_active = false;
        self.blocked = false;
        self.workers.retain(|x| x.account != account);
        self.workers.push(w);
    }

    /// Makes a saved account the one shown in the UI, reusing its live background session when it has one.
    async fn promote(&mut self, name: &str) {
        self.upsert_account();
        let Some(e) = self.cfg.accounts.iter().find(|a| a.account == name).cloned() else { return };
        if e.account == self.cfg.account && self.conn.is_some() {
            return;
        }
        let taken = self.workers.iter().position(|w| w.account == name).map(|i| self.workers.remove(i));
        let live = taken.and_then(|mut w| {
            if let Some(h) = w.listener.take() {
                h.abort();
            }
            w.conn.take().map(|c| (c, std::mem::take(&mut w.sent), w.sent_active, w.blocked))
        });
        self.demote_active();
        self.token = store::unprotect(&e.token_blob).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
        self.cfg.account = e.account;
        self.cfg.token_blob = e.token_blob;
        self.cfg.games = e.games;
        self.cfg.custom_name = e.name;
        self.cfg.pass_blob.clear();
        self.pw.clear();
        self.token_fail = 0;
        self.cards.clear();
        self.blocked = false;
        self.sent.clear();
        self.sent_active = false;
        self.retry_at = None;
        match live {
            Some((c, sent, sent_active, blocked)) => {
                self.conn = Some(c);
                self.sent = sent;
                self.sent_active = sent_active;
                self.blocked = blocked;
                self.new_conn = true;
                self.connecting = false;
                self.cfg.save();
                self.apply(true).await;
                self.persona().await;
                self.spawn_friend_listener();
                self.spawn_reply_listener();
                self.push();
            }
            None => {
                self.cfg.save();
                self.token_login().await;
            }
        }
    }

    /// Clears the active account's games and ends its session (other accounts keep running).
    async fn stop_active_play(&mut self) {
        let was = self.running;
        self.running = false;
        self.apply(false).await;
        self.running = was;
    }

    /// Forgets the active account and promotes another saved one if there is any.
    async fn sign_out_active(&mut self) {
        let a = self.cfg.account.clone();
        self.stop_active_play().await;
        self.conn = None;
        if let Some(h) = self.friend_task.take() {
            h.abort();
        }
        if let Some(h) = self.reply_task.take() {
            h.abort();
        }
        self.cfg.accounts.retain(|x| x.account != a);
        self.pw.clear();
        self.token.clear();
        self.cfg.token_blob.clear();
        self.cfg.pass_blob.clear();
        self.cfg.account.clear();
        self.cfg.games.clear();
        self.cfg.custom_name.clear();
        self.sent.clear();
        self.sent_active = false;
        self.blocked = false;
        self.retry_at = None;
        self.cfg.save();
        if let Some(first) = self.workers.first().map(|w| w.account.clone()) {
            self.promote(&first).await;
        }
        self.push();
    }

    /// Applies a fresh card-drop list: tells about finished games and (optionally) moves them to the hours list.
    fn on_cards(&mut self, new: Vec<u32>) {
        let finished: Vec<u32> = self.cards.iter().copied().filter(|i| !new.contains(i)).collect();
        if !finished.is_empty() {
            self.notify(&self.tr("Card farming"), &self.tr("{n} games finished their cards").replace("{n}", &finished.len().to_string()));
            if self.cfg.cards_then_hours {
                let cap = if self.cfg.custom_name.is_empty() { MAX_GAMES } else { MAX_GAMES - 1 };
                for id in finished {
                    if self.cfg.games.len() < cap && !self.cfg.games.contains(&id) {
                        self.cfg.games.push(id);
                    }
                }
                self.upsert_account();
                self.cfg.save();
            }
        }
        self.cards = new;
    }

    /// Sends the desired play state (all games in ONE message). Only sends on change (or force).
    async fn apply(&mut self, force: bool) {
        let Some(conn) = self.conn.clone() else { return };
        let active = should_play(self.running, self.blocked, self.focused, self.cfg.always, self.sched_ok) && self.active_farm();
        let games = if active { self.target_games() } else { vec![] };
        if !force && active == self.sent_active && games == self.sent {
            return;
        }
        let mut m = CMsgClientGamesPlayed::new();
        if active {
            if !self.cfg.custom_name.is_empty() {
                let mut g = GamePlayed::new();
                g.set_game_id(NON_STEAM_ID);
                g.set_game_extra_info(self.cfg.custom_name.clone());
                m.games_played.push(g);
            }
            for id in &games {
                let mut g = GamePlayed::new();
                g.set_game_id(*id as u64);
                m.games_played.push(g);
            }
        }
        if conn.send(m).await.is_err() {
            self.disconnected("Connection lost");
            return;
        }
        self.sent = games;
        self.sent_active = active;
        self.keep_awake(active);
        self.push();
    }

    /// Prevents the PC from sleeping while idling (flag is per-thread; the core thread is persistent).
    fn keep_awake(&self, active: bool) {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        unsafe {
            SetThreadExecutionState(if active && self.cfg.keep_awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
        }
    }

    fn disconnected(&mut self, why: &str) {
        self.conn = None;
        self.sent_active = false;
        self.sent.clear();
        if let Some(h) = self.friend_task.take() {
            h.abort();
        }
        if let Some(h) = self.reply_task.take() {
            h.abort();
        }
        self.log(why);
        self.notify(&self.tr("Connection lost"), &self.tr("Steam connection dropped, retrying."));
        if !self.pw.is_empty() || !self.token.is_empty() {
            self.retry_at = Some(tokio::time::Instant::now() + Duration::from_secs(15));
        }
        self.push();
    }

    async fn login(&mut self, account: String, password: String, code: String) {
        self.log("Connecting to Steam…");
        self.connecting = true;
        self.push();
        let r: Result<Connection, String> = async {
            let sl = ServerList::discover().await.map_err(|e| e.to_string())?;
            if code.trim().is_empty() {
                Connection::login(&sl, &account, &password, GuardStore, DeviceConfirmationHandler)
                    .await
                    .map_err(|e| e.to_string())
            } else {
                let input = std::io::Cursor::new(format!("{}\n", code.trim()).into_bytes());
                let h = UserProvidedAuthConfirmationHandler::new(input, tokio::io::sink());
                Connection::login(&sl, &account, &password, GuardStore, h).await.map_err(|e| e.to_string())
            }
        }
        .await;
        self.connecting = false;
        match r {
            Ok(c) => {
                if self.cfg.account != account {
                    self.demote_active();
                    self.cfg.games.clear();
                    self.cfg.custom_name.clear();
                }
                self.cfg.account = account;
                self.pw = password;
                self.install(c).await;
            }
            Err(e) => {
                self.logp("Sign-in failed: {e}. If a Guard code is required, enter it and try again.", json!({"e": e}));
                (self.emit)(json!({"t":"loginFailed"}));
                self.push();
            }
        }
    }

    async fn install(&mut self, c: Connection) {
        self.conn = Some(c);
        self.connecting = false;
        self.new_conn = true;
        self.log("Signed in");
        self.cards.clear();
        self.sent.clear();
        self.sent_active = false;
        self.retry_at = None;
        self.token_fail = 0;
        self.upsert_account();
        self.cfg.save();
        self.push();
        self.apply(true).await;
        self.persona().await;
        self.spawn_friend_listener();
        self.spawn_reply_listener();
        if self.sent_active {
            self.spawn_verify();
        }
        if self.cfg.auto_packages {
            self.spawn_free(true, false);
        }
    }

    async fn token_login(&mut self) {
        self.connecting = true;
        self.push();
        let (acct, token) = (self.cfg.account.clone(), self.token.clone());
        let r: Result<Connection, String> = async {
            let sl = ServerList::discover().await.map_err(|e| e.to_string())?;
            Connection::access(&sl, &acct, &token).await.map_err(|e| e.to_string())
        }
        .await;
        self.connecting = false;
        match r {
            Ok(c) => self.install(c).await,
            Err(e) => {
                self.token_fail += 1;
                self.logp("Session refresh failed: {e}", json!({"e": e}));
                if self.token_fail >= 3 {
                    self.token.clear();
                    self.cfg.token_blob.clear();
                    self.cfg.accounts.retain(|a| a.account != acct);
                    self.cfg.save();
                    self.retry_at = None;
                    self.log("Saved session is invalid, sign in with QR again");
                    (self.emit)(json!({"t":"loginFailed"}));
                } else {
                    self.retry_at = Some(tokio::time::Instant::now() + Duration::from_secs(20));
                }
                self.push();
            }
        }
    }

    fn spawn_qr(&mut self) {
        if let Some(h) = self.qr_task.take() {
            h.abort();
        }
        let emit = self.sender();
        let qtx = self.qtx.clone();
        self.qr_task = Some(tokio::spawn(async move {
            let es = |e: &dyn std::fmt::Display| e.to_string();
            let r: Result<(), String> = async {
                let sl = ServerList::discover().await.map_err(|e| es(&e))?;
                let c = UnAuthenticatedConnection::connect(&sl).await.map_err(|e| es(&e))?;
                let b = c.qr_begin().await.map_err(|e| es(&e))?;
                emit(json!({"t":"qr","url":b.challenge_url()}));
                let (cid, rid) = (b.client_id(), b.request_id().to_vec());
                let every = Duration::from_secs_f32(b.interval().max(2.0));
                let started = tokio::time::Instant::now();
                let mut scanned = false;
                loop {
                    tokio::time::sleep(every).await;
                    if started.elapsed() > Duration::from_secs(300) {
                        emit(json!({"t":"qrError","msg":"QR code expired"}));
                        return Ok(());
                    }
                    let p = c.qr_poll(cid, rid.clone()).await.map_err(|e| es(&e))?;
                    if p.has_new_challenge_url() {
                        emit(json!({"t":"qr","url":p.new_challenge_url()}));
                    }
                    if p.had_remote_interaction() && !scanned {
                        scanned = true;
                        emit(json!({"t":"qrScanned"}));
                    }
                    if p.has_refresh_token() {
                        let (acct, tok) = (p.account_name().to_string(), p.refresh_token().to_string());
                        let conn = c.access(&acct, &tok).await.map_err(|e| es(&e))?;
                        let _ = qtx.send((acct, tok, conn));
                        return Ok(());
                    }
                }
            }
            .await;
            if let Err(e) = r {
                emit(json!({"t":"qrError","msg":e}));
            }
        }));
    }

    /// Sets the Steam persona: Online normally, Invisible when "appear offline" is on.
    async fn persona(&self) {
        let Some(conn) = self.conn.clone() else { return };
        let mut m = CMsgClientChangeStatus::new();
        m.set_persona_state(if self.cfg.invisible { 7 } else { 1 });
        let _ = conn.send(m).await;
    }

    /// Asks Steam's public profile whether this account currently shows as in-game.
    fn spawn_verify(&self) {
        let Some(conn) = self.conn.as_ref() else { return };
        let id = u64::from(conn.steam_id());
        if self.cfg.invisible {
            self.log("Verification is unavailable while appearing offline");
            return;
        }
        let emit = self.sender();
        let name = self.cfg.custom_name.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(12)).await;
            let url = format!("https://steamcommunity.com/profiles/{id}/?xml=1");
            if let Ok(Ok(xml)) = tokio::task::spawn_blocking(move || get(&url, None)).await {
                let in_game = xml.contains("<onlineState>in-game</onlineState>");
                let shown = xml
                    .split("<stateMessage>")
                    .nth(1)
                    .and_then(|r| r.split("</stateMessage>").next())
                    .unwrap_or("")
                    .replace("<![CDATA[", "")
                    .replace("]]>", "")
                    .replace("<br/>", " / ");
                let ours = name.is_empty() || shown.contains(&name);
                emit(json!({"t":"verify","ok":in_game && ours}));
                if in_game && ours {
                    emit(json!({"t":"log","msg":"Steam confirms you are in-game ✓"}));
                } else if in_game {
                    emit(json!({"t":"log","msg":"Steam shows “{shown}” instead of your custom name. Another session on this account is probably playing — close it (other PC, phone or farming tool).","p":{"shown":shown}}));
                } else {
                    emit(json!({"t":"log","msg":"Steam does not show you as in-game yet. Is another session playing, or is your profile private?"}));
                }
            }
        });
    }

    fn spawn_reply_listener(&mut self) {
        if let Some(h) = self.reply_task.take() {
            h.abort();
        }
        let (true, Some(conn)) = (self.cfg.auto_reply, self.conn.clone()) else { return };
        let text = if self.cfg.reply_text.trim().is_empty() { "I'm away right now (farming hours), I'll reply later.".to_string() } else { self.cfg.reply_text.clone() };
        let emit = self.sender();
        let mut st = Box::pin(conn.on_notification::<CFriendMessages_IncomingMessage_Notification>());
        self.reply_task = Some(tokio::spawn(async move {
            let mut last: std::collections::HashMap<u64, tokio::time::Instant> = Default::default();
            while let Some(Ok(n)) = st.next().await {
                let id = n.steamid_friend();
                if n.local_echo() || n.chat_entry_type() != 1 || id == 0 {
                    continue;
                }
                if last.get(&id).map(|t| t.elapsed() < Duration::from_secs(3600)).unwrap_or(false) {
                    continue;
                }
                last.insert(id, tokio::time::Instant::now());
                let mut r = CFriendMessages_SendMessage_Request::new();
                r.set_steamid(id);
                r.set_chat_entry_type(1);
                r.set_message(text.clone());
                if conn.service_method(r).await.is_ok() {
                    emit(json!({"t":"log","msg":"Auto-replied to {id}","p":{"id":id}}));
                }
            }
        }));
    }

    fn spawn_friend_listener(&mut self) {
        if let Some(h) = self.friend_task.take() {
            h.abort();
        }
        let (true, Some(conn)) = (self.cfg.auto_accept, self.conn.clone()) else { return };
        let emit = self.sender();
        let mut st = Box::pin(conn.on::<CMsgClientFriendsList>());
        self.friend_task = Some(tokio::spawn(async move {
            while let Some(Ok(list)) = st.next().await {
                for f in list.friends.iter() {
                    let id = f.ulfriendid();
                    // relationship 2 = incoming request; account type nibble 1 = individual user
                    if f.efriendrelationship() == 2 && (id >> 52) & 0xF == 1 {
                        let mut m = CMsgClientAddFriend::new();
                        m.set_steamid_to_add(id);
                        if conn.send(m).await.is_ok() {
                            emit(json!({"t":"log","msg":"Friend request accepted: {id}","p":{"id":id}}));
                        }
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
        }));
    }

    fn spawn_library(&self) {
        let Some(conn) = self.conn.clone() else { return };
        let emit = self.sender();
        tokio::spawn(async move {
            let mut req = CPlayer_GetOwnedGames_Request::new();
            req.set_steamid(conn.steam_id().into());
            req.set_include_appinfo(true);
            req.set_include_played_free_games(true);
            match conn.service_method(req).await {
                Ok(r) => {
                    let mut g: Vec<Value> = r
                        .games
                        .iter()
                        .map(|x| json!({"id":x.appid(),"name":x.name(),"min":x.playtime_forever()}))
                        .collect();
                    g.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
                    emit(json!({"t":"library","games":g}));
                }
                Err(e) => emit(json!({"t":"log","msg":"Could not load library: {e}","p":{"e":e.to_string()}})),
            }
        });
    }

    fn spawn_cards(&self) {
        let Some(conn) = self.conn.clone() else { return };
        let emit = self.sender();
        tokio::spawn(async move {
            let Some(cookie) = web_cookie(&conn).await else {
                emit(json!({"t":"log","msg":"Could not get a web session"}));
                return;
            };
            match tokio::task::spawn_blocking(move || scan_cards(&cookie)).await {
                Ok(Ok(list)) => emit(json!({"t":"cards","list":list.iter().map(|(i,n,d)| json!({"id":i,"name":n,"drops":d})).collect::<Vec<_>>()})),
                Ok(Err(e)) => emit(json!({"t":"log","msg":"Card scan failed: {e}","p":{"e":e}})),
                Err(_) => {}
            }
        });
    }

    fn spawn_inventory(&self) {
        let Some(conn) = self.conn.clone() else { return };
        let emit = self.sender();
        tokio::spawn(async move {
            let id = u64::from(conn.steam_id());
            let Some(cookie) = web_cookie(&conn).await else {
                emit(json!({"t":"log","msg":"Could not get a web session"}));
                return;
            };
            match tokio::task::spawn_blocking(move || scan_inventory(&cookie, id)).await {
                Ok(Ok((total, per))) => emit(json!({"t":"inventory","total":total,"games":per.iter().map(|(i,n)| json!({"id":i,"count":n})).collect::<Vec<_>>()})),
                Ok(Err(e)) => emit(json!({"t":"log","msg":"Could not read inventory: {e}","p":{"e":e}})),
                Err(_) => {}
            }
        });
    }

    fn spawn_free(&self, auto: bool, watch: bool) {
        let emit = self.sender();
        tokio::spawn(async move {
            match tokio::task::spawn_blocking(fetch_free_ids).await {
                Ok(Ok(ids)) => emit(json!({"t":"free","ids":ids,"auto":auto,"watch":watch})),
                Ok(Err(e)) => emit(json!({"t":"log","msg":"Could not fetch the free package list: {e}","p":{"e":e}})),
                Err(_) => {}
            }
        });
    }

    fn spawn_activate(&self, ids: Vec<u32>) {
        let Some(conn) = self.conn.clone() else { return };
        let emit = self.sender();
        tokio::spawn(async move {
            let (mut ok, mut fail) = (0u32, 0u32);
            let mut owned_req = CPlayer_GetOwnedGames_Request::new();
            owned_req.set_steamid(conn.steam_id().into());
            owned_req.set_include_played_free_games(true);
            let owned: std::collections::HashSet<u32> = conn
                .service_method(owned_req)
                .await
                .map(|r| r.games.iter().map(|g| g.appid() as u32).collect())
                .unwrap_or_default();
            for id in ids {
                if owned.contains(&id) {
                    fail += 1; // already in the library: nothing to add
                    continue;
                }
                let mut m = CMsgClientRequestFreeLicense::new();
                m.appids.push(id);
                match conn.job::<_, CMsgClientRequestFreeLicenseResponse>(m).await {
                    Ok(r) if r.eresult() == 1 && (!r.granted_appids.is_empty() || !r.granted_packageids.is_empty()) => ok += 1,
                    _ => fail += 1,
                }
                emit(json!({"t":"log","msg":"Package {id} processed — added {ok}, failed/already owned {fail}","p":{"id":id,"ok":ok,"fail":fail}}));
                tokio::time::sleep(Duration::from_secs(4)).await;
            }
            emit(json!({"t":"done","what":"packages","ok":ok,"fail":fail}));
        });
    }

    fn spawn_friends(&mut self, ids: Vec<String>) {
        let Some(conn) = self.conn.clone() else { return };
        let (today, _) = crate::focus::now();
        if self.cfg.friend_day != today {
            self.cfg.friend_day = today;
            self.cfg.friend_sent = 0;
        }
        let limit = if self.cfg.friend_limit == 0 { 30 } else { self.cfg.friend_limit };
        let room = limit.saturating_sub(self.cfg.friend_sent) as usize;
        if room == 0 {
            self.logp("Daily friend request limit reached ({limit})", json!({"limit": limit}));
            return;
        }
        let ids: Vec<String> = ids.into_iter().take(room).collect();
        self.cfg.friend_sent += ids.len() as u32;
        self.cfg.save();
        let emit = self.sender();
        tokio::spawn(async move {
            for (n, s) in ids.iter().enumerate() {
                match add_friend(&conn, s).await {
                    Ok(_) => emit(json!({"t":"log","msg":"Friend request sent ({n}/{total}): {s}","p":{"n":n + 1,"total":ids.len(),"s":s.trim()}})),
                    Err(e) => emit(json!({"t":"log","msg":"Friend request failed ({n}/{total}): {s} — {e}","p":{"n":n + 1,"total":ids.len(),"s":s.trim(),"e":e}})),
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }

    fn apply_settings(&mut self, v: &Value) {
        let b = |k: &str| v.get(k).and_then(|x| x.as_bool());
        let n = |k: &str| v.get(k).and_then(|x| x.as_u64());
        if let Some(g) = v.get("games").and_then(|x| x.as_array()) {
            self.cfg.games = g.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).take(MAX_GAMES).collect();
        }
        if let Some(s) = v.get("name").and_then(|x| x.as_str()) {
            self.cfg.custom_name = s.trim().chars().take(64).collect();
        }
        if let Some(x) = b("cards") {
            self.cfg.cards_mode = x;
            if x && self.running {
                self.spawn_cards();
            }
        }
        if let Some(x) = b("autoPackages") { self.cfg.auto_packages = x; }
        if let Some(x) = b("always") {
            // master switch: run forever in the background
            self.cfg.always = x;
            self.cfg.autostart = x;
            self.cfg.resume_launch = x;
            self.cfg.keep_awake = x;
            if x {
                self.cfg.exit_on_close = false;
                if self.conn.is_some() && !self.running {
                    self.running = true;
                    self.run_started = Some(tokio::time::Instant::now());
                }
            }
            store::set_autostart(x, self.cfg.boot_visible);
        }
        if let Some(x) = b("autostart") {
            self.cfg.autostart = x;
            store::set_autostart(x, self.cfg.boot_visible);
        }
        if let Some(x) = b("bootVisible") {
            self.cfg.boot_visible = x;
            if self.cfg.autostart {
                store::set_autostart(true, x);
            }
        }
        if let Some(x) = b("keepAwake") { self.cfg.keep_awake = x; }
        if let Some(x) = b("closeToTray") { self.cfg.exit_on_close = !x; }
        if let Some(x) = b("resumeLaunch") { self.cfg.resume_launch = x; }
        if let Some(x) = b("notify") { self.cfg.notify_off = !x; }
        if let Some(x) = b("hotkey") { self.cfg.hotkey_off = !x; }
        if let Some(x) = b("schedOn") { self.cfg.sched_on = x; }
        if let Some(x) = n("schedStart") { self.cfg.sched_start = (x as u16).min(1439); }
        if let Some(x) = n("schedEnd") { self.cfg.sched_end = (x as u16).min(1439); }
        if let Some(x) = n("stopAfter") { self.cfg.stop_after = x.min(24 * 60) as u32; }
        if let Some(x) = b("cardsThenHours") { self.cfg.cards_then_hours = x; }
        if let Some(x) = b("autoAccept") { self.cfg.auto_accept = x; }
        if let Some(x) = b("invisible") { self.cfg.invisible = x; }
        if let Some(x) = b("promoWatch") { self.cfg.promo_watch = x; }
        if let Some(x) = b("autoReply") { self.cfg.auto_reply = x; }
        if let Some(s) = v.get("replyText").and_then(|x| x.as_str()) { self.cfg.reply_text = s.chars().take(200).collect(); }
        if let Some(x) = n("friendLimit") { self.cfg.friend_limit = x.clamp(1, 200) as u32; }
        if v.get("always").is_none() {
            self.cfg.always = self.cfg.autostart && self.cfg.resume_launch && self.cfg.keep_awake && !self.cfg.exit_on_close;
        }
        self.upsert_account();
    }

    async fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Ready => {
                self.push();
                (self.emit)(self.stats());
            }
            Cmd::Login { account, password, code, remember } => {
                self.cfg.remember = remember;
                self.cfg.pass_blob = if remember { store::protect(password.as_bytes()) } else { String::new() };
                self.login(account, password, code).await;
                self.cfg.save();
            }
            Cmd::Logout => self.sign_out_active().await,
            Cmd::AddAccount => {
                // the current account keeps farming in the background; the UI just shows the sign-in screen
                self.upsert_account();
                self.push();
            }
            Cmd::Switch(name) => self.promote(&name).await,
            Cmd::RemoveAccount(name) => {
                if name == self.cfg.account {
                    self.sign_out_active().await;
                } else {
                    self.cfg.accounts.retain(|a| a.account != name);
                    if let Some(i) = self.workers.iter().position(|w| w.account == name) {
                        self.workers[i].shutdown();
                        self.workers.remove(i);
                    }
                    self.cfg.save();
                    self.push();
                }
            }
            Cmd::AccountFarm(name, on) => {
                if let Some(e) = self.cfg.accounts.iter_mut().find(|a| a.account == name) {
                    e.farm = on;
                }
                self.cfg.save();
                self.sync_workers();
                if name == self.cfg.account {
                    self.apply(false).await;
                }
                self.push();
            }
            Cmd::Start(on) => {
                self.running = on;
                self.cfg.auto_resume = on;
                self.run_started = if on { Some(tokio::time::Instant::now()) } else { None };
                self.cfg.save();
                if on && self.cfg.cards_mode {
                    self.spawn_cards();
                }
                self.apply(false).await;
                if on && self.sent_active {
                    self.spawn_verify();
                }
                self.push();
            }
            Cmd::Settings(v) => {
                self.apply_settings(&v);
                self.cfg.save();
                if v.get("autoAccept").is_some() {
                    self.spawn_friend_listener();
                }
                if v.get("invisible").is_some() {
                    self.persona().await;
                }
                if v.get("autoReply").is_some() || v.get("replyText").is_some() {
                    self.spawn_reply_listener();
                }
                self.sched_check();
                self.apply(false).await;
                self.keep_awake(self.sent_active);
                self.push();
            }
            Cmd::Profile { op, name } => {
                let name = name.trim().chars().take(40).collect::<String>();
                match op.as_str() {
                    "save" if !name.is_empty() => {
                        let games = self.cfg.games.clone();
                        match self.cfg.profiles.iter_mut().find(|p| p.name == name) {
                            Some(p) => p.games = games,
                            None => self.cfg.profiles.push(Profile { name, games }),
                        }
                    }
                    "load" => {
                        if let Some(p) = self.cfg.profiles.iter().find(|p| p.name == name) {
                            self.cfg.games = p.games.clone();
                        }
                    }
                    "del" => self.cfg.profiles.retain(|p| p.name != name),
                    _ => {}
                }
                self.upsert_account();
                self.cfg.save();
                self.apply(false).await;
                self.push();
            }
            Cmd::QrStart => self.spawn_qr(),
            Cmd::QrCancel => {
                if let Some(h) = self.qr_task.take() {
                    h.abort();
                }
            }
            Cmd::Pin { op, old, pin: newp } => {
                let has = !self.cfg.pin_hash.is_empty();
                let ok_old = !has || crate::pin::verify(&old, &self.cfg.pin_hash, &self.cfg.pin_salt);
                let (mut ok, mut msg) = (false, "Wrong PIN");
                if ok_old {
                    match op.as_str() {
                        "set" if crate::pin::valid(&newp) => {
                            let (h, s) = crate::pin::make(&newp);
                            self.cfg.pin_hash = h;
                            self.cfg.pin_salt = s;
                            ok = true;
                            msg = "PIN saved";
                        }
                        "remove" => {
                            self.cfg.pin_hash.clear();
                            self.cfg.pin_salt.clear();
                            ok = true;
                            msg = "PIN removed";
                        }
                        _ => msg = "PIN must be 4–8 digits",
                    }
                }
                self.cfg.save();
                self.log(msg);
                (self.emit)(json!({"t":"pinResult","ok":ok,"msg":msg}));
                self.push();
            }
            Cmd::Unlock(pin) => {
                let ok = crate::pin::verify(&pin, &self.cfg.pin_hash, &self.cfg.pin_salt);
                (self.emit)(json!({"t":"unlock","ok":ok}));
            }
            Cmd::Backup(op) => {
                if op == "export" {
                    match crate::backup::export(&self.cfg) {
                        Ok(p) => self.logp("Backup saved to {path}", json!({"path": p.display().to_string()})),
                        Err(e) => self.logp("Backup failed: {e}", json!({"e": e})),
                    }
                } else {
                    match crate::backup::import(&mut self.cfg) {
                        Ok(()) => {
                            self.log("Settings restored from backup");
                            self.cfg.save();
                            self.apply(false).await;
                            self.push();
                        }
                        Err(e) => self.logp("Backup failed: {e}", json!({"e": e})),
                    }
                }
            }
            Cmd::Diag => (self.emit)(json!({"t":"diag","text":crate::diag::bundle()})),
            Cmd::Verify => self.spawn_verify(),
            Cmd::Geom(x, y, w, h, max) => {
                self.cfg.win_x = x;
                self.cfg.win_y = y;
                self.cfg.win_w = w;
                self.cfg.win_h = h;
                self.cfg.win_max = max;
                self.cfg.save();
            }
            Cmd::I18n(lang, map) => {
                self.cfg.lang = lang;
                self.cfg.i18n = map;
                self.cfg.save();
            }
            Cmd::Library => self.spawn_library(),
            Cmd::ScanCards => self.spawn_cards(),
            Cmd::Inventory => self.spawn_inventory(),
            Cmd::FetchFree => self.spawn_free(false, false),
            Cmd::Activate(ids) => self.spawn_activate(ids),
            Cmd::AddFriends(ids) => self.spawn_friends(ids),
        }
    }

    /// Recomputes whether the schedule currently allows idling; returns true if it changed.
    fn sched_check(&mut self) -> bool {
        let (_, mins) = crate::focus::now();
        let (s, e) = (self.cfg.sched_start, self.cfg.sched_end);
        let ok = in_window(self.cfg.sched_on, s, e, mins);
        let changed = ok != self.sched_ok;
        self.sched_ok = ok;
        changed
    }

    /// Once-a-second housekeeping: stats, stop-after timer.
    async fn housekeeping(&mut self, tick: u64) {
        let mut playing: Vec<u32> = if self.sent_active { self.sent.clone() } else { vec![] };
        for w in self.workers.iter().filter(|w| w.sent_active) {
            playing.extend(w.sent.iter().copied());
        }
        if !playing.is_empty() {
            let (today, _) = crate::focus::now();
            for id in &playing {
                *self.cfg.stats.entry(*id).or_insert(0) += 1;
            }
            *self.cfg.days.entry(today.to_string()).or_insert(0) += playing.len() as u64;
        }
        if tick % 30 == 0 {
            if self.sent_active {
                (self.emit)(self.stats());
            }
            if tick % 120 == 0 {
                let (today, _) = crate::focus::now();
                self.cfg.days.retain(|k, _| k.parse::<i64>().map(|d| d > today - 60).unwrap_or(false));
                self.cfg.save();
            }
        }
        if self.running && self.cfg.stop_after > 0 {
            if let Some(t) = self.run_started {
                if t.elapsed() >= Duration::from_secs(self.cfg.stop_after as u64 * 60) {
                    self.running = false;
                    self.run_started = None;
                    self.log("Time limit reached, stopped");
                    self.notify(&self.tr("Stopped"), &self.tr("Time limit reached."));
                    self.apply(false).await;
                    self.push();
                }
            }
        }
    }
}

/// The Steam window being focused pauses farming unless "Always on" is enabled.
fn focus_pauses(focused: bool, always: bool) -> bool {
    focused && !always
}

/// Whether the games should be reported as "playing" right now.
fn should_play(running: bool, blocked: bool, focused: bool, always: bool, sched_ok: bool) -> bool {
    running && !blocked && !focus_pauses(focused, always) && sched_ok
}

/// True when `mins` (minutes since midnight) is allowed by the schedule.
fn in_window(on: bool, s: u16, e: u16, mins: u16) -> bool {
    !on || s == e || if s < e { mins >= s && mins < e } else { mins >= s || mins < e }
}

/// Sends one friend request (SteamID64 or account name) and waits for Steam's answer.
/// Ok(persona name) when Steam accepted the request, Err(reason) otherwise.
async fn add_friend(conn: &Connection, target: &str) -> Result<String, String> {
    let mut m = CMsgClientAddFriend::new();
    match target.trim().parse::<u64>() {
        Ok(id) if id > 76561190000000000 => m.set_steamid_to_add(id),
        _ => m.set_accountname_or_email_to_add(target.trim().to_string()),
    }
    let reply = conn.one::<CMsgClientAddFriendResponse>(); // subscribe before sending so the answer cannot be missed
    conn.send(m).await.map_err(|e| e.to_string())?;
    let r = tokio::time::timeout(Duration::from_secs(10), reply)
        .await
        .map_err(|_| "no answer from Steam".to_string())?
        .map_err(|e| e.to_string())?;
    if r.eresult() == 1 {
        Ok(r.persona_name_added().to_string())
    } else {
        Err(format!("EResult {}", r.eresult()))
    }
}

/// Cookie for steamcommunity.com. The session holds a refresh token; the web needs an access token minted from it.
async fn web_cookie(conn: &Connection) -> Option<String> {
    let id = u64::from(conn.steam_id());
    let mut req = CAuthentication_AccessToken_GenerateForApp_Request::new();
    req.set_refresh_token(conn.access_token()?.to_string());
    req.set_steamid(id);
    req.set_renewal_type(ETokenRenewalType::k_ETokenRenewalType_Allow);
    let r = conn.service_method(req).await.ok()?;
    Some(format!("steamLoginSecure={id}%7C%7C{}", r.access_token()))
}

static EMIT_TX: std::sync::OnceLock<UnboundedSender<Value>> = std::sync::OnceLock::new();

pub fn run(mut rx: UnboundedReceiver<Cmd>, emit: Emit) {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async move {
        let (etx, mut erx) = tokio::sync::mpsc::unbounded_channel::<Value>();
        let _ = EMIT_TX.set(etx);
        let cfg = Config::load();
        if cfg.autostart {
            store::set_autostart(true, cfg.boot_visible); // keep the Run entry pointing at this exe
        }
        let pw = store::unprotect(&cfg.pass_blob).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
        let (qtx, mut qrx) = tokio::sync::mpsc::unbounded_channel::<(String, String, Connection)>();
        let (wtx, mut wrx) = tokio::sync::mpsc::unbounded_channel::<WEvt>();
        let creds = !pw.is_empty() || !token.is_empty();
        let mut core = Core {
            running: (cfg.auto_resume || cfg.resume_launch) && creds,
            run_started: Some(tokio::time::Instant::now()),
            connecting: creds,
            token,
            token_fail: 0,
            qr_task: None,
            friend_task: None,
            reply_task: None,
            qtx,
            workers: vec![],
            wtx,
            cfg,
            emit,
            conn: None,
            blocked: false,
            focused: false,
            sched_ok: true,
            pw,
            sent: vec![],
            sent_active: false,
            retry_at: None,
            cards: vec![],
            new_conn: false,
        };
        core.sched_check();
        if creds {
            core.retry_at = Some(tokio::time::Instant::now());
        }

        let mut tick = tokio::time::interval(Duration::from_secs(1));
        let mut cards_tick = tokio::time::interval(Duration::from_secs(1800));
        let mut promo_tick = tokio::time::interval(Duration::from_secs(3600));
        let mut sess: Option<Sess> = None;
        let mut n: u64 = 0;
        loop {
            tokio::select! {
                Some(cmd) = rx.recv() => { core.handle(cmd).await; }
                Some((acct, tok, conn)) = qrx.recv() => {
                    if core.cfg.account != acct {
                        core.demote_active();
                        let known = core.cfg.accounts.iter().find(|e| e.account == acct).cloned();
                        core.cfg.games = known.as_ref().map(|e| e.games.clone()).unwrap_or_default();
                        core.cfg.custom_name = known.map(|e| e.name).unwrap_or_default();
                    }
                    core.cfg.account = acct;
                    core.token = tok.clone();
                    core.cfg.token_blob = store::protect(tok.as_bytes());
                    core.cfg.pass_blob.clear();
                    core.pw.clear();
                    core.install(conn).await;
                }
                Some(ev) = wrx.recv() => { core.on_wevt(ev).await; }
                Some(v) = erx.recv() => {
                    match v["t"].as_str() {
                        Some("cards") => {
                            let new: Vec<u32> = v["list"].as_array().map(|a| a.iter().filter_map(|x| x["id"].as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
                            core.on_cards(new);
                            (core.emit)(v);
                            core.apply(false).await;
                            core.push();
                        }
                        Some("free") if v["watch"] == true => {
                            let ids: Vec<u32> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
                            let fresh: Vec<u32> = ids.into_iter().filter(|i| !core.cfg.seen_promos.contains(i)).collect();
                            if !fresh.is_empty() {
                                core.cfg.seen_promos.extend(fresh.iter().copied());
                                let len = core.cfg.seen_promos.len();
                                if len > 500 { core.cfg.seen_promos.drain(0..len - 500); }
                                core.cfg.save();
                                core.logp("{n} new free packages found", json!({"n": fresh.len()}));
                                core.notify(&core.tr("Free packages"), &core.tr("{n} new free packages found").replace("{n}", &fresh.len().to_string()));
                                if core.cfg.auto_packages {
                                    core.spawn_activate(fresh.into_iter().take(25).collect());
                                }
                            }
                        }
                        Some("free") if v["auto"] == true => {
                            let ids: Vec<u32> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
                            core.spawn_activate(ids.into_iter().take(25).collect());
                        }
                        Some("done") => {
                            let (ok, fail) = (v["ok"].as_u64().unwrap_or(0), v["fail"].as_u64().unwrap_or(0));
                            core.logp("Package activation finished: {ok} added, {fail} failed/already owned", json!({"ok": ok, "fail": fail}));
                            let msg = core.tr("Package activation finished: {ok} added, {fail} failed/already owned").replace("{ok}", &ok.to_string()).replace("{fail}", &fail.to_string());
                            core.notify(&core.tr("Free packages"), &msg);
                        }
                        _ => (core.emit)(v),
                    }
                }
                _ = tick.tick() => {
                    n += 1;
                    let f = crate::focus::steam_focused();
                    let s = core.sched_check();
                    if f != core.focused || s {
                        core.focused = f;
                        if s {
                            core.notify(&core.tr("Scheduler"), &core.tr(if core.sched_ok { "Working hours started" } else { "Working hours ended, paused" }));
                        }
                        core.apply(false).await;
                        core.push();
                    }
                    core.housekeeping(n).await;
                    core.drive_workers().await;
                    if core.new_conn {
                        core.new_conn = false;
                        sess = core.conn.as_ref().map(|c| Box::pin(c.on::<CMsgClientPlayingSessionState>()) as Sess);
                    }
                    if core.conn.is_none() {
                        sess = None;
                        if let Some(t) = core.retry_at {
                            if tokio::time::Instant::now() >= t {
                                core.retry_at = None;
                                let (a, p) = (core.cfg.account.clone(), core.pw.clone());
                                if !core.token.is_empty() {
                                    core.token_login().await;
                                } else if !a.is_empty() && !p.is_empty() {
                                    core.login(a, p, String::new()).await;
                                } else {
                                    core.connecting = false;
                                    core.push();
                                }
                                if core.conn.is_none() && core.retry_at.is_none() && (!core.pw.is_empty() || !core.token.is_empty()) {
                                    core.retry_at = Some(tokio::time::Instant::now() + Duration::from_secs(60));
                                }
                            }
                        }
                    }
                }
                _ = promo_tick.tick() => {
                    if core.cfg.promo_watch && core.conn.is_some() { core.spawn_free(false, true); }
                }
                _ = cards_tick.tick() => {
                    if core.running && core.cfg.cards_mode { core.spawn_cards(); }
                }
                Some(m) = async { match sess.as_mut() { Some(s) => s.next().await, None => std::future::pending().await } } => {
                    match m {
                        Ok(s) => {
                            core.blocked = s.playing_blocked();
                            core.log(if core.blocked { "Another game is running in Steam, paused" } else { "Game closed, resuming" });
                            core.apply(true).await;
                            core.push();
                        }
                        Err(_) => { sess = None; core.disconnected("Connection lost"); }
                    }
                }
            }
        }
    });
}

// ---- web helpers (blocking; run inside spawn_blocking) ----
fn get(url: &str, cookie: Option<&str>) -> Result<String, String> {
    let mut r = ureq::get(url).header("User-Agent", "Mozilla/5.0").header("Accept-Language", "en");
    if let Some(c) = cookie {
        r = r.header("Cookie", c);
    }
    r.call().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())
}

fn parse_badges(html: &str, out: &mut Vec<(u32, String, u32)>) {
        for row in html.split("<div class=\"badge_row is_link\"").skip(1) {
            let Some(i) = row.find("/gamecards/") else { continue };
            let id: u32 = row[i + 11..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
            let drops = row
                .find(" card drops remaining")
                .and_then(|e| row[..e].rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<u32>().ok()))
                .unwrap_or(0);
            if id != 0 && drops > 0 {
                let name = row
                    .split("badge_title\">")
                    .nth(1)
                    .and_then(|s| s.split('<').next())
                    .unwrap_or("")
                    .replace("&nbsp;", "")
                    .trim()
                    .to_string();
                out.push((id, name, drops));
            }
        }
}

fn scan_cards(cookie: &str) -> Result<Vec<(u32, String, u32)>, String> {
    let mut out = vec![];
    for page in 1..=20 {
        let html = get(&format!("https://steamcommunity.com/my/badges/?l=english&p={page}"), Some(cookie))?;
        if !html.contains("badge_row") {
            return Err("Could not verify the session".into());
        }
        parse_badges(&html, &mut out);
        if !html.contains(&format!("?p={}", page + 1)) && !html.contains(&format!("&p={}", page + 1)) {
            break;
        }
    }
    out.sort_by(|a, b| b.2.cmp(&a.2));
    Ok(out)
}

fn add_inventory_page(v: &Value, per: &mut std::collections::HashMap<u32, u32>) {
    use std::collections::HashMap;
        let is_card: HashMap<String, u32> = v["descriptions"]
            .as_array()
            .map(|d| {
                d.iter()
                    .filter(|x| x["tags"].as_array().map(|t| t.iter().any(|g| g["internal_name"] == "item_class_2")).unwrap_or(false))
                    .filter_map(|x| {
                        let app = x["market_hash_name"].as_str()?.split('-').next()?.parse::<u32>().ok()?;
                        Some((format!("{}_{}", x["classid"].as_str()?, x["instanceid"].as_str().unwrap_or("0")), app))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(a) = v["assets"].as_array() {
            for x in a {
                let key = format!("{}_{}", x["classid"].as_str().unwrap_or(""), x["instanceid"].as_str().unwrap_or("0"));
                if let Some(app) = is_card.get(&key) {
                    *per.entry(*app).or_insert(0) += x["amount"].as_str().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
                }
            }
        }
}

/// Counts trading cards in the Steam inventory (community context 753/6), per game.
fn scan_inventory(cookie: &str, steamid: u64) -> Result<(u32, Vec<(u32, u32)>), String> {
    use std::collections::HashMap;
    let mut per: HashMap<u32, u32> = HashMap::new();
    let mut last = String::new();
    for _ in 0..8 {
        let mut url = format!("https://steamcommunity.com/inventory/{steamid}/753/6?l=english&count=2000");
        if !last.is_empty() {
            url.push_str(&format!("&start_assetid={last}"));
        }
        let v: Value = serde_json::from_str(&get(&url, Some(cookie))?).map_err(|e| e.to_string())?;
        add_inventory_page(&v, &mut per);
        if v["more_items"] == 1 {
            last = v["last_assetid"].as_str().unwrap_or("").to_string();
            if last.is_empty() {
                break;
            }
        } else {
            break;
        }
    }
    let total = per.values().sum();
    let mut list: Vec<(u32, u32)> = per.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1));
    Ok((total, list))
}

fn fetch_free_ids() -> Result<Vec<u32>, String> {
    let body = get(
        "https://store.steampowered.com/search/results/?query&start=0&count=100&specials=1&maxprice=free&json=1&category1=998",
        None,
    )?;
    parse_free(&body)
}

fn parse_free(body: &str) -> Result<Vec<u32>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let mut ids = vec![];
    if let Some(items) = v["items"].as_array() {
        for it in items {
            if let Some(l) = it["logo"].as_str() {
                if let Some(i) = l.find("/apps/") {
                    let n: String = l[i + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(n) = n.parse::<u32>() {
                        ids.push(n);
                    }
                }
            }
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_game_id_is_the_fixed_non_steam_id() {
        assert_eq!(NON_STEAM_ID, 0xD2CF_31CB_0200_0000);
        assert_eq!(NON_STEAM_ID >> 63, 1, "high bit must be set");
        assert_eq!(NON_STEAM_ID & 0xFFFF_FFFF, 0x0200_0000);
    }

    #[test]
    fn steam_focus_pauses_only_when_always_on_is_off() {
        // (running, blocked, focused, always, sched_ok) -> plays?
        assert!(should_play(true, false, false, false, true), "plain farming");
        assert!(!should_play(true, false, true, false, true), "Steam focused pauses when Always on is off");
        assert!(should_play(true, false, true, true, true), "Always on keeps farming while Steam is focused");
        assert!(!should_play(false, false, true, true, true), "never plays when stopped");
        assert!(!should_play(true, true, false, true, true), "a real game running still blocks (Steam allows one session)");
        assert!(!should_play(true, false, false, true, false), "schedule still applies in Always on");
        assert!(!focus_pauses(true, true) && focus_pauses(true, false) && !focus_pauses(false, false));
    }

    #[test]
    fn schedule_window_handles_overnight() {
        assert!(in_window(false, 600, 700, 0)); // disabled = always allowed
        assert!(in_window(true, 600, 600, 5)); // empty range = always allowed
        assert!(in_window(true, 480, 1020, 480) && in_window(true, 480, 1020, 1019));
        assert!(!in_window(true, 480, 1020, 1020) && !in_window(true, 480, 1020, 479));
        // overnight 22:00 -> 06:00
        assert!(in_window(true, 1320, 360, 1400) && in_window(true, 1320, 360, 30));
        assert!(!in_window(true, 1320, 360, 720));
    }

    #[test]
    fn badges_parser_reads_drops_and_skips_finished() {
        let html = r#"<div class="badge_row is_link"><a class="badge_row_overlay" href="https://steamcommunity.com/id/x/gamecards/730/"></a>
            <div class="badge_title">Counter&nbsp;Strike<div class="x"></div></div><span class="progress_info_bold">3 card drops remaining</span></div>
            <div class="badge_row is_link"><a href="https://steamcommunity.com/id/x/gamecards/570/"></a>
            <div class="badge_title">Dota 2</div><span class="progress_info_bold">No card drops remaining</span></div>
            <div class="badge_row is_link"><a href="https://steamcommunity.com/id/x/gamecards/440/"></a>
            <div class="badge_title">TF2</div><span>12 card drops remaining</span></div>"#;
        let mut out = vec![];
        parse_badges(html, &mut out);
        let ids: Vec<(u32, u32)> = out.iter().map(|(i, _, d)| (*i, *d)).collect();
        assert_eq!(ids, vec![(730, 3), (440, 12)]);
        assert_eq!(out[0].1, "CounterStrike");
    }

    #[test]
    fn inventory_parser_counts_only_cards() {
        let v: Value = serde_json::from_str(r#"{
          "assets":[{"classid":"1","instanceid":"0","amount":"1"},{"classid":"1","instanceid":"0","amount":"2"},
                    {"classid":"2","instanceid":"0","amount":"1"},{"classid":"3","instanceid":"0","amount":"1"}],
          "descriptions":[
            {"classid":"1","instanceid":"0","market_hash_name":"730-Card A","tags":[{"internal_name":"item_class_2"}]},
            {"classid":"2","instanceid":"0","market_hash_name":"570-Card B","tags":[{"internal_name":"item_class_2"}]},
            {"classid":"3","instanceid":"0","market_hash_name":"753-Gems","tags":[{"internal_name":"item_class_7"}]}]}"#).unwrap();
        let mut per = std::collections::HashMap::new();
        add_inventory_page(&v, &mut per);
        assert_eq!(per.get(&730), Some(&3));
        assert_eq!(per.get(&570), Some(&1));
        assert_eq!(per.len(), 2);
    }

    #[test]
    fn free_promo_parser_extracts_app_ids() {
        let body = r#"{"items":[{"logo":"https://x/steam/apps/1234/capsule_231x87.jpg?t=1"},{"logo":"https://x/steam/apps/99/c.jpg"},{"name":"no logo"}]}"#;
        assert_eq!(parse_free(body).unwrap(), vec![1234, 99]);
        assert!(parse_free("not json").is_err());
        assert!(parse_free("{}").unwrap().is_empty());
    }

    // ---- live network checks (run with: cargo test -- --ignored --nocapture) ----
    #[test]
    #[ignore]
    fn live_free_promo_endpoint_responds() {
        let ids = fetch_free_ids().expect("store search must return parseable JSON");
        println!("free promotions found: {}", ids.len());
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_qr_challenge_and_poll() {
        let sl = ServerList::discover().await.unwrap();
        let c = UnAuthenticatedConnection::connect(&sl).await.unwrap();
        let b = c.qr_begin().await.unwrap();
        assert!(b.challenge_url().starts_with("https://s.team/q/"));
        let p = c.qr_poll(b.client_id(), b.request_id().to_vec()).await.unwrap();
        assert!(!p.has_refresh_token());
    }

    /// Uses the app's own saved session (the same login the app does on startup) to prove that:
    /// 1) the stored refresh token logs in without a password/QR, and
    /// 2) the custom non-Steam title really shows on the public profile while real games run.
    /// Run with: cargo test live_saved_session -- --ignored --nocapture
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_saved_session_shows_custom_name() {
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved session token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.expect("saved token must log in");
        println!("auto-login OK as {}", u64::from(conn.steam_id()));
        let id = u64::from(conn.steam_id());

        let mut st = CMsgClientChangeStatus::new();
        st.set_persona_state(1);
        conn.send(st).await.unwrap();

        let name = if cfg.custom_name.is_empty() { "farm test".to_string() } else { cfg.custom_name.clone() };
        let mut m = CMsgClientGamesPlayed::new();
        let mut g = GamePlayed::new();
        g.set_game_id(NON_STEAM_ID);
        g.set_game_extra_info(name.clone());
        m.games_played.push(g);
        for app in cfg.games.iter().take(5) {
            let mut g = GamePlayed::new();
            g.set_game_id(*app as u64);
            m.games_played.push(g);
        }
        conn.send(m).await.unwrap();
        tokio::time::sleep(Duration::from_secs(15)).await;

        let xml = tokio::task::spawn_blocking(move || get(&format!("https://steamcommunity.com/profiles/{id}/?xml=1"), None)).await.unwrap().unwrap();
        let grab = |tag: &str| xml.split(&format!("<{tag}>")).nth(1).and_then(|r| r.split(&format!("</{tag}>")).next()).unwrap_or("").to_string();
        println!("onlineState = {}", grab("onlineState"));
        println!("stateMessage = {}", grab("stateMessage"));

        conn.send(CMsgClientGamesPlayed::new()).await.unwrap(); // clear the status again
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(xml.contains("<onlineState>in-game</onlineState>"), "profile must show in-game");
        assert!(xml.contains(&name), "profile must show the custom title '{name}'");
    }

    /// Read-only checks of the web-cookie features with the saved session:
    /// cargo test live_web_features -- --ignored --nocapture
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_web_features() {
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved session token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.unwrap();
        let id = u64::from(conn.steam_id());
        let cookie = web_cookie(&conn).await.expect("web session must be mintable from the saved refresh token");
        let c2 = cookie.clone();
        let cards = tokio::task::spawn_blocking(move || scan_cards(&c2)).await.unwrap();
        println!("scan_cards -> {}", match &cards { Ok(v) => format!("OK, {} games with drops", v.len()), Err(e) => format!("ERR {e}") });
        let inv = tokio::task::spawn_blocking(move || scan_inventory(&cookie, id)).await.unwrap();
        println!("scan_inventory -> {}", match &inv { Ok((t, v)) => format!("OK, {t} cards in {} games", v.len()), Err(e) => format!("ERR {e}") });
        // library over the CM connection
        let mut req = CPlayer_GetOwnedGames_Request::new();
        req.set_steamid(id);
        req.set_include_appinfo(true);
        req.set_include_played_free_games(true);
        let lib = conn.service_method(req).await.map(|r| r.games.len());
        println!("owned games -> {lib:?}");
        // free-license round trip on a game this account already owns (no change to the library)
        let owned = cfg.games.first().copied().unwrap_or(730);
        let mut m = CMsgClientRequestFreeLicense::new();
        m.appids.push(owned);
        let r = conn.job::<_, CMsgClientRequestFreeLicenseResponse>(m).await;
        println!("free license for already-owned app {owned} -> {:?}", r.map(|r| (r.eresult(), r.granted_appids.len(), r.granted_packageids.len())));
        assert!(cards.is_ok(), "card scan must authenticate with the saved session");
    }

    /// Lists which devices/tools have a live login on the account (names + platform only).
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_list_logged_in_devices() {
        use steam_vent_proto_steam::steammessages_auth_steamclient::CAuthentication_RefreshToken_Enumerate_Request;
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.unwrap();
        let r = conn.service_method(CAuthentication_RefreshToken_Enumerate_Request::new()).await;
        match r {
            Ok(r) => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
                for t in &r.refresh_tokens {
                    let age_min = (now - t.last_seen.time() as i64) / 60;
                    println!("device={:<28} platform={:?} logged_in={} last_seen={}min ago country={}", t.token_description(), t.platform_type(), t.logged_in(), age_min, t.last_seen.country());
                }
            }
            Err(e) => println!("enumerate failed: {e}"),
        }
    }

    // ---------------- Core logic tests (no network; settings go to a sandbox APPDATA) ----------------
    use std::sync::{Mutex, OnceLock};

    fn sandbox() {
        static ONCE: OnceLock<()> = OnceLock::new();
        ONCE.get_or_init(|| {
            let tmp = std::env::temp_dir().join(format!("fwidp-unit-{}", std::process::id()));
            let _ = std::fs::create_dir_all(tmp.join("Documents"));
            // SAFETY: set once, before any test touches the config directory.
            unsafe {
                std::env::set_var("APPDATA", &tmp);
                std::env::set_var("USERPROFILE", &tmp);
            }
        });
    }

    fn core_for_test() -> (Core, Arc<Mutex<Vec<Value>>>) {
        sandbox();
        let events = Arc::new(Mutex::new(vec![]));
        let ev = events.clone();
        let (qtx, _qrx) = tokio::sync::mpsc::unbounded_channel();
        let (wtx, _wrx) = tokio::sync::mpsc::unbounded_channel();
        let mut cfg = Config::default();
        cfg.notify_off = true; // never pop real Windows notifications from tests
        let core = Core {
            cfg,
            emit: Box::new(move |v| ev.lock().unwrap().push(v)),
            conn: None,
            running: false,
            blocked: false,
            focused: false,
            sched_ok: true,
            pw: String::new(),
            sent: vec![],
            sent_active: false,
            retry_at: None,
            cards: vec![],
            new_conn: false,
            connecting: false,
            token: String::new(),
            token_fail: 0,
            run_started: None,
            qr_task: None,
            friend_task: None,
            reply_task: None,
            qtx,
            workers: vec![],
            wtx,
        };
        (core, events)
    }

    fn entry(name: &str, farm: bool, games: Vec<u32>) -> AccountEntry {
        AccountEntry { farm, account: name.into(), token_blob: String::new(), games, name: String::new() }
    }

    fn last(events: &Arc<Mutex<Vec<Value>>>, t: &str) -> Option<Value> {
        events.lock().unwrap().iter().rev().find(|v| v["t"] == t).cloned()
    }

    #[test]
    fn each_saved_account_but_the_active_one_gets_a_background_worker() {
        let (mut c, _) = core_for_test();
        c.cfg.accounts = vec![entry("alice", true, vec![1]), entry("bob", false, vec![2, 3]), entry("carol", true, vec![])];
        c.cfg.account = "alice".into();
        c.sync_workers();
        let names: Vec<&str> = c.workers.iter().map(|w| w.account.as_str()).collect();
        assert_eq!(names, vec!["bob", "carol"]);
        assert!(!c.workers[0].farm && c.workers[1].farm, "farm flag is carried over");
        assert_eq!(c.workers[0].games, vec![2, 3]);
        // switching the active account swaps who is a worker
        c.cfg.account = "bob".into();
        c.sync_workers();
        let names: Vec<&str> = c.workers.iter().map(|w| w.account.as_str()).collect();
        assert_eq!(names, vec!["carol", "alice"]);
        // removing an account removes its worker
        c.cfg.accounts.retain(|e| e.account != "carol");
        c.sync_workers();
        assert_eq!(c.workers.len(), 1);
    }

    #[test]
    fn there_is_no_account_limit() {
        let (mut c, _) = core_for_test();
        c.cfg.accounts = (0..250).map(|i| entry(&format!("acc{i}"), true, vec![730])).collect();
        c.cfg.account = "acc0".into();
        c.sync_workers();
        assert_eq!(c.workers.len(), 249);
        let st = c.state();
        assert_eq!(st["accounts"].as_array().unwrap().len(), 250);
        assert_eq!(st["farming"], 0);
    }

    #[test]
    fn account_status_is_reported_per_account() {
        let (mut c, _) = core_for_test();
        c.cfg.accounts = vec![entry("alice", true, vec![1, 2]), entry("bob", false, vec![9])];
        c.cfg.account = "alice".into();
        c.sync_workers();
        let st = c.state();
        let accs = st["accounts"].as_array().unwrap();
        assert_eq!(accs[0]["active"], true);
        assert_eq!(accs[0]["status"], "offline");
        assert_eq!(accs[0]["games"], 2);
        assert_eq!(accs[1]["farm"], false);
        assert_eq!(accs[1]["status"], "offline");
    }

    #[test]
    fn target_games_respects_the_32_and_31_caps_and_cards_priority() {
        let (mut c, _) = core_for_test();
        c.cfg.games = (1..=40).collect();
        assert_eq!(c.target_games().len(), 32);
        c.cfg.custom_name = "Metin 2".into();
        assert_eq!(c.target_games().len(), 31, "the custom title takes one slot");
        c.cfg.cards_mode = true;
        assert_eq!(c.target_games().len(), 31, "no card list yet: fall back to the selection");
        c.cards = vec![7, 8];
        assert_eq!(c.target_games(), vec![7, 8], "card farming mode plays the games with drops left");
    }

    #[test]
    fn finished_card_games_move_to_the_hours_list_when_enabled() {
        let (mut c, _) = core_for_test();
        c.cfg.games = vec![10];
        c.cards = vec![1, 2, 3];
        c.on_cards(vec![2, 3]);
        assert_eq!(c.cfg.games, vec![10], "off by default");
        assert_eq!(c.cards, vec![2, 3]);
        c.cfg.cards_then_hours = true;
        c.on_cards(vec![3]);
        assert_eq!(c.cfg.games, vec![10, 2]);
        // a full list (31 with a custom title) never overflows
        c.cfg.custom_name = "x".into();
        c.cfg.games = (100..131).collect();
        c.on_cards(vec![]);
        assert_eq!(c.cfg.games.len(), 31);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn profiles_settings_and_account_commands_round_trip() {
        let (mut c, events) = core_for_test();
        c.cfg.accounts = vec![entry("alice", true, vec![1]), entry("bob", true, vec![2])];
        c.cfg.account = "alice".into();
        // selection is capped and clamped
        c.handle(Cmd::Settings(json!({"games": (1..=60).collect::<Vec<u32>>(), "friendLimit": 9999, "schedStart": 99999, "stopAfter": 99999}))).await;
        assert_eq!(c.cfg.games.len(), 32);
        assert_eq!(c.cfg.friend_limit, 200);
        assert_eq!(c.cfg.sched_start, 1439);
        assert_eq!(c.cfg.stop_after, 1440);
        // profiles
        c.handle(Cmd::Settings(json!({"games": [5, 6]}))).await;
        c.handle(Cmd::Profile { op: "save".into(), name: "Night".into() }).await;
        c.handle(Cmd::Settings(json!({"games": [9]}))).await;
        c.handle(Cmd::Profile { op: "load".into(), name: "Night".into() }).await;
        assert_eq!(c.cfg.games, vec![5, 6]);
        c.handle(Cmd::Profile { op: "del".into(), name: "Night".into() }).await;
        assert!(c.cfg.profiles.is_empty());
        // per-account farm switch + removing a background account
        c.handle(Cmd::AccountFarm("bob".into(), false)).await;
        assert!(!c.cfg.accounts.iter().find(|a| a.account == "bob").unwrap().farm);
        c.handle(Cmd::RemoveAccount("bob".into())).await;
        assert!(c.cfg.accounts.iter().all(|a| a.account != "bob") && c.workers.is_empty());
        // unknown account switch is a harmless no-op
        c.handle(Cmd::Switch("nobody".into())).await;
        assert_eq!(c.cfg.account, "alice");
        assert!(last(&events, "state").is_some(), "the UI is told about every change");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn pin_flow_and_unlock() {
        let (mut c, events) = core_for_test();
        c.handle(Cmd::Pin { op: "set".into(), old: String::new(), pin: "12".into() }).await;
        assert!(c.cfg.pin_hash.is_empty(), "too short");
        c.handle(Cmd::Pin { op: "set".into(), old: String::new(), pin: "4821".into() }).await;
        assert!(!c.cfg.pin_hash.is_empty());
        c.handle(Cmd::Unlock("0000".into())).await;
        assert_eq!(last(&events, "unlock").unwrap()["ok"], false);
        c.handle(Cmd::Unlock("4821".into())).await;
        assert_eq!(last(&events, "unlock").unwrap()["ok"], true);
        c.handle(Cmd::Pin { op: "remove".into(), old: "1111".into(), pin: String::new() }).await;
        assert!(!c.cfg.pin_hash.is_empty(), "needs the right PIN");
        c.handle(Cmd::Pin { op: "remove".into(), old: "4821".into(), pin: String::new() }).await;
        assert!(c.cfg.pin_hash.is_empty());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn backup_export_import_keeps_secrets_out_and_login_in() {
        let (mut c, _) = core_for_test();
        c.cfg.account = "alice".into();
        c.cfg.token_blob = "SECRET".into();
        c.cfg.games = vec![730, 570];
        c.handle(Cmd::Backup("export".into())).await;
        let path = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap()).join("Documents").join("farmwhenIdontplay-backup.json");
        let text = std::fs::read_to_string(&path).expect("backup written");
        assert!(!text.contains("SECRET"));
        c.cfg.games = vec![1];
        c.handle(Cmd::Backup("import".into())).await;
        assert_eq!(c.cfg.games, vec![730, 570]);
        assert_eq!(c.cfg.token_blob, "SECRET", "login data is never replaced by an import");
        assert_eq!(c.cfg.account, "alice");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn signing_out_the_only_account_returns_to_the_login_screen() {
        let (mut c, events) = core_for_test();
        c.cfg.accounts = vec![entry("alice", true, vec![1])];
        c.cfg.account = "alice".into();
        c.cfg.games = vec![1];
        c.handle(Cmd::Logout).await;
        assert!(c.cfg.account.is_empty() && c.cfg.accounts.is_empty() && c.cfg.games.is_empty());
        let st = last(&events, "state").unwrap();
        assert_eq!(st["loggedIn"], false);
    }

    /// Does farming really register playtime on Steam? Plays ONE free game (default CS2 = 730) for ~4 minutes through the
    /// same message the app sends, then compares Steam's recorded playtime before/after.
    /// Run with: cargo test live_hours -- --ignored --nocapture
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_hours_actually_register() {
        let appid: u32 = std::env::var("FWIDP_TEST_APP").ok().and_then(|v| v.parse().ok()).unwrap_or(730);
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.unwrap();
        let id = conn.steam_id();
        let playtime = |conn: Connection| async move {
            let mut req = CPlayer_GetOwnedGames_Request::new();
            req.set_steamid(id.into());
            req.set_include_appinfo(true);
            req.set_include_played_free_games(true);
            let r = conn.service_method(req).await.unwrap();
            r.games.iter().find(|g| g.appid() as u32 == appid).map(|g| (g.playtime_forever(), g.rtime_last_played())).unwrap_or((-1, 0))
        };
        let before = playtime(conn.clone()).await;
        println!("before: playtime_forever={} min, last_played={}", before.0, before.1);
        let mut ps = Box::pin(conn.on::<CMsgClientPlayingSessionState>());
        conn.send(workers::games_message("", &[appid])).await.unwrap();
        let started = std::time::Instant::now();
        let mut blocked_events = vec![];
        while started.elapsed() < Duration::from_secs(240) {
            if let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_secs(10), ps.next()).await {
                blocked_events.push(m.playing_blocked());
                println!("PlayingSessionState blocked={} after {}s", m.playing_blocked(), started.elapsed().as_secs());
            }
        }
        conn.send(CMsgClientGamesPlayed::new()).await.unwrap(); // always clear the status again
        tokio::time::sleep(Duration::from_secs(25)).await;
        let after = playtime(conn.clone()).await;
        println!("after:  playtime_forever={} min, last_played={}", after.0, after.1);
        println!("session blocked events: {blocked_events:?}");
        assert!(after.0 >= before.0, "playtime must not go down");
        assert!(after.0 > before.0 || after.1 > before.1, "Steam recorded no new playtime / last-played for app {appid}");
    }

    /// Friend-request round trip with a name that cannot exist, so nobody is contacted:
    /// cargo test live_friend_request -- --ignored --nocapture
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_friend_request_reports_steams_answer() {
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.unwrap();
        let r = add_friend(&conn, "fwidp-no-such-account-9f3a1c7e42").await;
        println!("friend request to a non-existent account -> {r:?}");
        assert!(r.is_err(), "Steam must reject a request to an account that does not exist");
    }

    /// What does Steam itself say our persona is? Reads CMsgClientPersonaState entries for our own SteamID.
    #[tokio::test(flavor = "current_thread")]
    #[ignore]
    async fn live_own_persona_state() {
        use steam_vent_proto_steam::steammessages_clientserver_friends::CMsgClientPersonaState;
        let cfg = Config::load();
        let token = store::unprotect(&cfg.token_blob).and_then(|b| String::from_utf8(b).ok()).expect("no saved token");
        let sl = ServerList::discover().await.unwrap();
        let conn = Connection::access(&sl, &cfg.account, &token).await.unwrap();
        let me = u64::from(conn.steam_id());
        let mut st = Box::pin(conn.on::<CMsgClientPersonaState>());
        workers::persona_online(&conn).await;
        conn.send(workers::games_message("Metin 2", &[730])).await.unwrap();
        let t0 = std::time::Instant::now();
        let mut seen_self = 0;
        while t0.elapsed() < Duration::from_secs(40) {
            if let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_secs(5), st.next()).await {
                for f in m.friends.iter().filter(|f| f.friendid() == me) {
                    seen_self += 1;
                    println!("[{:>2}s] self persona_state={} flags={} game_app={} gameid={} game_name='{}' name='{}'",
                        t0.elapsed().as_secs(), f.persona_state(), f.persona_state_flags(), f.game_played_app_id(), f.gameid(), f.game_name(), f.player_name());
                }
            }
        }
        conn.send(CMsgClientGamesPlayed::new()).await.unwrap();
        println!("self entries seen: {seen_self}");
    }
}
