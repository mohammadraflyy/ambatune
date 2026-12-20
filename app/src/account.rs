//! Settings > Account & sync: Google sign-in and when sync runs (after sign-in, at startup, every
//! 10 minutes, 30 s after a library or settings change, and briefly on exit). Each run happens on
//! a worker thread; one at a time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::google::{self, Account, OAuth, SignInError};
use crate::sync::{self, GoogleDrive, State, SyncError};
use crate::{App, Confirm, SyncInfo, View, fill, now_ms, with_app};

const PERIOD: Duration = Duration::from_secs(600);
const DEBOUNCE: Duration = Duration::from_secs(30);

pub struct SyncUi {
    oauth: Option<Arc<OAuth>>,
    account: Option<Arc<Account>>,
    state_path: PathBuf,
    busy: bool,
    /// Set while the browser sign-in is open; storing true cancels it.
    signing_in: Option<Arc<AtomicBool>>,
    /// Plain-language problem with the last run or sign-in.
    error: String,
    last_ok: Option<i64>,
    next_at: Instant,
    failures: u32,
    /// `api::library_writes()` and the synced settings as of the last check.
    writes: u64,
    settings_json: String,
    /// The latest unsynced change; a run follows DEBOUNCE after it.
    dirty_at: Option<Instant>,
}

impl SyncUi {
    pub fn new(data_dir: &Path) -> SyncUi {
        let state_path = data_dir.join("sync.json");
        let oauth = OAuth::google().map(Arc::new);
        SyncUi {
            account: oauth.as_ref().and_then(|_| Account::load()).map(Arc::new),
            oauth,
            last_ok: State::load(&state_path).last_sync,
            state_path,
            busy: false,
            signing_in: None,
            error: String::new(),
            next_at: Instant::now() + PERIOD,
            failures: 0,
            writes: crate::api::library_writes(),
            settings_json: String::new(),
            dirty_at: None,
        }
    }
}

fn settings_json(values: &BTreeMap<String, Value>) -> String {
    serde_json::to_string(values).unwrap_or_default()
}

impl App {
    pub fn render_account(&mut self) {
        let s = &self.s;
        let sy = &self.sync;
        let (state, email) = match (&sy.account, &sy.signing_in) {
            (Some(a), _) => (2, a.email.clone()),
            (None, Some(_)) => (1, String::new()),
            (None, None) => (0, String::new()),
        };
        let status = if sy.busy {
            s.syncing.to_string()
        } else if let Some(at) = sy.last_ok {
            fill(&s.last_synced, &[("when", &self.text.ago(now_ms() - at))])
        } else {
            s.sync_never.to_string()
        };
        let ui = self.ui();
        ui.set_sync_info(SyncInfo {
            available: sy.oauth.is_some(),
            state,
            email: fill(&s.signed_in_as, &[("email", &email)]).into(),
            status: status.into(),
            error: sy.error.clone().into(),
            busy: sy.busy,
        });
        ui.set_sync_badge(if sy.account.is_none() { 0 } else if sy.busy { 1 } else if !sy.error.is_empty() { 2 } else { 0 });
    }

    pub fn open_account(&mut self) {
        self.settings.settings_section = 9;
        self.save_settings();
        if matches!(self.view(), View::Settings) {
            self.ui().set_settings_page(9);
        } else {
            self.go(View::Settings);
        }
    }

    pub fn sign_in(&mut self) {
        let Some(oauth) = self.sync.oauth.clone() else { return };
        if self.sync.signing_in.is_some() || self.sync.account.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.sync.signing_in = Some(cancel.clone());
        self.sync.error.clear();
        self.render_account();
        std::thread::spawn(move || {
            let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).build().expect("HTTP client");
            let res = google::sign_in(&oauth, &http, &cancel, crate::win::open_url);
            with_app(move |app| {
                app.sync.signing_in = None;
                let s = &app.s;
                match res {
                    Ok(account) => {
                        app.sync.account = Some(Arc::new(account));
                        app.run_sync();
                    }
                    Err(SignInError::Cancelled) => {}
                    Err(e) => {
                        app.sync.error = match e {
                            SignInError::Denied => s.sign_in_denied.to_string(),
                            SignInError::TimedOut => s.sign_in_timeout.to_string(),
                            SignInError::NoDriveAccess => s.sign_in_no_drive.to_string(),
                            SignInError::Offline => s.sign_in_offline.to_string(),
                            SignInError::Google(msg) => fill(&s.sign_in_failed, &[("msg", &msg)]),
                            SignInError::Cancelled => unreachable!(),
                        }
                    }
                }
                app.render_account();
            });
        });
    }

    pub fn cancel_sign_in(&mut self) {
        if let Some(c) = &self.sync.signing_in {
            c.store(true, Ordering::Relaxed);
        }
    }

    pub fn ask_sign_out(&mut self) {
        let s = self.s.clone();
        self.confirm_dialog(&s.sign_out_title, &s.sign_out_text, &s.sign_out, false, Confirm::SignOut);
    }

    pub fn sign_out(&mut self) {
        let (Some(oauth), Some(account)) = (self.sync.oauth.clone(), self.sync.account.take()) else { return };
        self.sync.error.clear();
        self.sync.last_ok = None;
        let path = self.sync.state_path.clone();
        std::thread::spawn(move || {
            let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build().expect("HTTP client");
            google::sign_out(&oauth, &http, &account);
            let mut state = State::load(&path);
            state.forget_account();
            state.save(&path);
        });
        self.render_account();
    }

    /// One sync run in the background, unless one is running or nobody is signed in.
    pub fn run_sync(&mut self) {
        let (Some(api), Some(oauth), Some(account)) = (self.api.clone(), self.sync.oauth.clone(), self.sync.account.clone()) else { return };
        if self.sync.busy {
            return;
        }
        self.sync.busy = true;
        self.sync.dirty_at = None;
        self.sync.writes = crate::api::library_writes();
        let local = sync::synced_settings(&self.settings);
        self.sync.settings_json = settings_json(&local);
        let path = self.sync.state_path.clone();
        self.render_account();
        std::thread::spawn(move || {
            let drive = GoogleDrive::new(oauth, account, Duration::from_secs(60));
            let mut state = State::load(&path);
            let res = sync::run(&api, &drive, &mut state, &local, now_ms());
            state.save(&path);
            with_app(move |app| app.sync_done(res, local));
        });
    }

    fn sync_done(&mut self, res: Result<sync::Outcome, SyncError>, sent: BTreeMap<String, Value>) {
        self.sync.busy = false;
        let s = &self.s;
        match res {
            Ok(out) => {
                self.sync.error.clear();
                self.sync.last_ok = Some(now_ms());
                self.sync.failures = 0;
                self.sync.next_at = Instant::now() + PERIOD;
                // A setting changed here during the run stays; the next run sends it.
                let current = sync::synced_settings(&self.settings);
                let apply: BTreeMap<String, Value> = out.settings.into_iter().filter(|(k, _)| current.get(k) == sent.get(k)).collect();
                if !apply.is_empty() {
                    self.apply_synced(&apply);
                }
                if out.library_changed || out.events_added > 0 {
                    self.reload_server_data();
                }
            }
            Err(e) => {
                self.sync.error = match &e {
                    SyncError::Offline => s.sync_err_offline.to_string(),
                    SyncError::SignedOut => s.sync_err_signed_out.to_string(),
                    SyncError::RateLimited => s.sync_err_busy.to_string(),
                    SyncError::Failed(msg) => fill(&s.sync_err_failed, &[("msg", msg)]),
                };
                eprintln!("sync: {e:?}");
                if matches!(e, SyncError::SignedOut) {
                    // The saved sign-in is dead; keeping it would fail every 10 minutes.
                    if let (Some(oauth), Some(account)) = (self.sync.oauth.clone(), self.sync.account.take()) {
                        std::thread::spawn(move || google::sign_out(&oauth, &reqwest::blocking::Client::new(), &account));
                    }
                }
                self.sync.failures += 1;
                let backoff = Duration::from_secs(60) * 2u32.pow(self.sync.failures.min(4) - 1);
                self.sync.next_at = Instant::now() + backoff.min(PERIOD);
            }
        }
        self.render_account();
    }

    /// Settings another device changed, applied like a change on the Settings page.
    fn apply_synced(&mut self, values: &BTreeMap<String, Value>) {
        let lang = self.settings.lang.clone();
        self.settings = sync::with_synced(&self.settings, values);
        self.sync.settings_json = settings_json(&sync::synced_settings(&self.settings));
        self.save_settings();
        if let Some(e) = &self.engine {
            e.set_crossfade(self.settings.crossfade);
        }
        self.apply_fx();
        self.apply_look();
        if self.settings.lang != lang {
            self.apply_lang();
        }
        self.render_view();
        self.render_settings();
    }

    /// Every few seconds: starts a run when one is due and keeps "Last synced" current.
    pub fn sync_tick(&mut self) {
        if self.sync.account.is_none() || self.sync.busy {
            return;
        }
        let writes = crate::api::library_writes();
        let json = settings_json(&sync::synced_settings(&self.settings));
        if writes != self.sync.writes || json != self.sync.settings_json {
            self.sync.writes = writes;
            self.sync.settings_json = json;
            self.sync.dirty_at = Some(Instant::now());
        }
        let now = Instant::now();
        if now >= self.sync.next_at || self.sync.dirty_at.is_some_and(|t| now >= t + DEBOUNCE) {
            self.run_sync();
        } else if matches!(self.view(), View::Settings) {
            self.render_account();
        }
    }

    /// On quit: one last run with short timeouts, abandoned after a few seconds.
    pub fn sync_on_exit(&mut self) {
        let (Some(api), Some(oauth), Some(account)) = (self.api.clone(), self.sync.oauth.clone(), self.sync.account.clone()) else { return };
        if self.sync.busy {
            return;
        }
        let local = sync::synced_settings(&self.settings);
        let path = self.sync.state_path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let drive = GoogleDrive::new(oauth, account, Duration::from_secs(4));
            let mut state = State::load(&path);
            let res = sync::run(&api, &drive, &mut state, &local, now_ms());
            state.save(&path);
            tx.send(res).ok();
        });
        // Settings from another device would otherwise look like a local change next launch.
        if let Ok(Ok(out)) = rx.recv_timeout(Duration::from_secs(6))
            && !out.settings.is_empty()
        {
            self.settings = sync::with_synced(&self.settings, &out.settings);
            self.save_settings();
        }
    }
}
