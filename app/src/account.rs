//! Accounts and sync. Each Google account has its own library (profiles.rs); the title bar's
//! account menu and Settings > Account & sync add, switch, sign out and remove them. Sync runs for
//! the open account after sign-in, at startup, every 10 minutes, 30 s after a library or settings
//! change, when switching away and briefly on exit, on a worker thread, one run at a time.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use slint::{Image, SharedString};

use crate::api::Api;
use crate::google::{self, Account, Identity, OAuth, SignInError};
use crate::settings::Settings;
use crate::sync::{self, GoogleDrive, State, SyncError};
use crate::{AcctItem, AcctRow, App, Confirm, SyncInfo, Toast, View, fill, now_ms, profiles, with_app};

const PERIOD: Duration = Duration::from_secs(600);
const DEBOUNCE: Duration = Duration::from_secs(30);

/// Held by every run, so the one made when leaving an account waits for a periodic one.
static RUNNING: Mutex<()> = Mutex::new(());

pub struct SyncUi {
    oauth: Option<Arc<OAuth>>,
    /// The open library's account, while it is signed in.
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
    /// Every account with a library here, and whether it is still signed in.
    accounts: Vec<(Identity, bool)>,
    avatars: HashMap<String, Image>,
    /// The account menu's entries, in the order the UI shows them.
    menu: Vec<MenuAct>,
}

#[derive(Clone)]
enum MenuAct {
    Open(Option<String>),
    Add,
    Settings,
    SignOut(String),
    Separator,
}

impl SyncUi {
    pub fn new(root: &Path, profile: Option<&str>) -> SyncUi {
        let mut s = SyncUi {
            oauth: OAuth::google().map(Arc::new),
            account: None,
            state_path: PathBuf::new(),
            busy: false,
            signing_in: None,
            error: String::new(),
            last_ok: None,
            next_at: Instant::now(),
            failures: 0,
            writes: 0,
            settings_json: String::new(),
            dirty_at: None,
            accounts: Vec::new(),
            avatars: HashMap::new(),
            menu: Vec::new(),
        };
        s.open(root, profile);
        s
    }

    /// Points sync at `profile`'s library; a sign-in in progress carries on.
    fn open(&mut self, root: &Path, profile: Option<&str>) {
        self.state_path = profiles::dir(root, profile).join("sync.json");
        self.account = self.oauth.as_ref().and(profile).and_then(Account::load).map(Arc::new);
        let mut state = State::load(&self.state_path);
        if self.account.is_some() {
            state.clean = false;
            state.save(&self.state_path);
        }
        self.last_ok = state.last_sync;
        self.busy = false;
        self.error.clear();
        self.next_at = Instant::now() + PERIOD;
        self.failures = 0;
        self.writes = crate::api::library_writes();
        self.settings_json.clear();
        self.dirty_at = None;
        self.refresh(root);
    }

    pub fn refresh(&mut self, root: &Path) {
        self.accounts = profiles::list(root)
            .into_iter()
            .map(|id| {
                let on = Account::load(&id.sub).is_some();
                (id, on)
            })
            .collect();
        for (id, _) in &self.accounts {
            if self.avatars.contains_key(&id.sub) {
                continue;
            }
            let Ok(bytes) = std::fs::read(profiles::avatar_path(root, &id.sub)) else { continue };
            if let Ok((px, _)) = crate::thumbs::decode_scaled(&bytes, 96) {
                self.avatars.insert(id.sub.clone(), Image::from_rgba8(px));
            }
        }
    }
}

fn settings_json(values: &BTreeMap<String, Value>) -> String {
    serde_json::to_string(values).unwrap_or_default()
}

/// White initials stay above 4.5:1 on each of these.
const TINTS: [u32; 8] = [0x6a1b9a, 0x1565c0, 0x2e7d32, 0xc62828, 0x4527a0, 0xad1457, 0x00695c, 0x5d4037];

fn tint(sub: &str) -> slint::Color {
    let h = sub.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    slint::Color::from_argb_encoded(0xff00_0000 | TINTS[h as usize % TINTS.len()])
}

/// One run of `sync::run` for the account at `state_path`. `leaving` marks the library clean
/// when it succeeds, which is what lets Settings remove it.
fn run_once(api: &Api, oauth: Arc<OAuth>, account: Arc<Account>, state_path: &Path, local: &BTreeMap<String, Value>, timeout: Duration, leaving: bool) -> Result<sync::Outcome, SyncError> {
    let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let drive = GoogleDrive::new(oauth, account, timeout);
    let mut state = State::load(state_path);
    let res = sync::run(api, &drive, &mut state, local, &state_path.with_file_name("background.jpg"), now_ms());
    if leaving && res.is_ok() {
        state.clean = true;
    }
    state.save(state_path);
    res
}

impl App {
    fn profile(&self) -> Option<&str> {
        self.settings.profile.as_deref()
    }

    fn row(&self, id: Option<&Identity>) -> AcctRow {
        let s = &self.s;
        let sy = &self.sync;
        let active = id.map(|i| i.sub.as_str()) == self.profile();
        let Some(id) = id else {
            return AcctRow {
                name: s.no_account.clone(),
                status: s.no_account_hint.clone(),
                active,
                ..AcctRow::default()
            };
        };
        let signed_in = sy.accounts.iter().any(|(a, on)| a.sub == id.sub && *on);
        let (status, status_kind) = if active && sy.busy {
            (s.syncing.to_string(), 1)
        } else if active && !sy.error.is_empty() {
            (s.sync_failed_short.to_string(), 2)
        } else if !signed_in {
            (s.signed_out_status.to_string(), 0)
        } else {
            let last = if active { sy.last_ok } else { State::load(&profiles::dir(&self.root, Some(&id.sub)).join("sync.json")).last_sync };
            match last {
                Some(at) => (fill(&s.last_synced, &[("when", &self.text.ago(now_ms() - at))]), 3),
                None => (s.sync_never.to_string(), 0),
            }
        };
        let avatar = sy.avatars.get(&id.sub).cloned();
        let shown = if id.name.is_empty() { &id.email } else { &id.name };
        AcctRow {
            sub: id.sub.clone().into(),
            name: shown.clone().into(),
            email: id.email.clone().into(),
            status: status.into(),
            status_kind,
            has_avatar: avatar.is_some(),
            avatar: avatar.unwrap_or_default(),
            initial: shown.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default().into(),
            tint: tint(&id.sub),
            active,
            signed_in,
        }
    }

    fn active_identity(&self) -> Option<Identity> {
        let sub = self.profile()?;
        self.sync.accounts.iter().find(|(a, _)| a.sub == sub).map(|(a, _)| a.clone())
    }

    pub fn render_account(&mut self) {
        let s = &self.s;
        let sy = &self.sync;
        let state = if sy.signing_in.is_some() { 1 } else if sy.account.is_some() { 2 } else { 0 };
        let active = self.row(self.active_identity().as_ref());
        let mut rows = vec![self.row(None)];
        rows.extend(sy.accounts.iter().map(|(id, _)| self.row(Some(id))));
        let ui = self.ui();
        ui.set_sync_info(SyncInfo {
            available: sy.oauth.is_some(),
            state,
            error: sy.error.clone().into(),
            busy: sy.busy,
            accounts: crate::vm(rows),
        });
        ui.set_sync_badge(if sy.account.is_none() { 0 } else if sy.busy { 1 } else if !sy.error.is_empty() { 2 } else { 0 });
        // During a switch the title bar keeps showing the account being opened.
        if self.switching {
            return;
        }
        let label = if active.sub.is_empty() { s.account_label_local.to_string() } else { fill(&s.account_label, &[("email", active.email.as_str())]) };
        ui.set_account_label(label.into());
        ui.set_account(active);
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

    /// The title bar's account menu: other accounts, add one, the library without an account,
    /// settings and signing out.
    pub fn open_account_menu(&mut self) {
        let s = self.s.clone();
        let mut acts = Vec::new();
        let mut items = Vec::new();
        let others: Vec<Identity> = self.sync.accounts.iter().filter(|(a, _)| Some(a.sub.as_str()) != self.profile()).map(|(a, _)| a.clone()).collect();
        for id in &others {
            let row = self.row(Some(id));
            let label = fill(&s.switch_to, &[("name", &row.name)]);
            items.push(AcctItem { kind: 0, row, label: label.into(), ..AcctItem::default() });
            acts.push(MenuAct::Open(Some(id.sub.clone())));
        }
        if self.sync.oauth.is_some() {
            let label = if self.sync.accounts.is_empty() { s.sign_in_google.clone() } else { s.add_account.clone() };
            items.push(AcctItem { kind: 1, label, icon: 1, ..AcctItem::default() });
            acts.push(MenuAct::Add);
        }
        if self.profile().is_some() {
            items.push(AcctItem { kind: 1, label: s.use_without_account.clone(), icon: 2, ..AcctItem::default() });
            acts.push(MenuAct::Open(None));
        }
        items.push(AcctItem { kind: 2, ..AcctItem::default() });
        acts.push(MenuAct::Separator);
        items.push(AcctItem { kind: 1, label: s.account_settings.clone(), icon: 3, ..AcctItem::default() });
        acts.push(MenuAct::Settings);
        if let (Some(id), Some(_)) = (self.active_identity(), &self.sync.account) {
            items.push(AcctItem { kind: 1, label: fill(&s.sign_out_of, &[("email", &id.email)]).into(), icon: 4, ..AcctItem::default() });
            acts.push(MenuAct::SignOut(id.sub));
        }
        self.sync.menu = acts;
        self.render_account();
        let ui = self.ui();
        let h = 8.0 + 84.0 + 9.0 + items.iter().map(|it| [52.0, 40.0, 9.0][it.kind as usize]).sum::<f32>();
        ui.set_account_menu_h(h);
        ui.set_account_items(crate::vm(items));
        ui.invoke_show_account_menu();
        crate::pop_in(&ui, crate::AppWindow::set_pop);
    }

    pub fn account_menu_pick(&mut self, i: usize) {
        match self.sync.menu.get(i).cloned() {
            Some(MenuAct::Open(to)) => {
                self.switch_profile(to, false);
            }
            Some(MenuAct::Add) => self.sign_in(),
            Some(MenuAct::Settings) => self.open_account(),
            Some(MenuAct::SignOut(sub)) => self.ask_sign_out(sub),
            Some(MenuAct::Separator) | None => {}
        }
    }

    /// Settings > Account & sync row buttons: 0 switch, 1 sign in again, 2 sign out, 3 remove.
    pub fn account_action(&mut self, sub: &str, action: i32) {
        let sub = (!sub.is_empty()).then(|| sub.to_string());
        match (action, sub) {
            (0, to) => {
                self.switch_profile(to, false);
            }
            (1, _) => self.sign_in(),
            (2, Some(sub)) => self.ask_sign_out(sub),
            (3, Some(sub)) => self.ask_remove(sub),
            _ => {}
        }
    }

    /// Opens Google's account chooser in the browser. A new account gets its own library; one
    /// already here is switched to.
    pub fn sign_in(&mut self) {
        let Some(oauth) = self.sync.oauth.clone() else { return };
        if self.sync.signing_in.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.sync.signing_in = Some(cancel.clone());
        self.sync.error.clear();
        self.render_account();
        let root = self.root.clone();
        std::thread::spawn(move || {
            let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).build().expect("HTTP client");
            let res = google::sign_in(&oauth, &http, &cancel, crate::win::open_url).map(|(account, id)| {
                let first = profiles::list(&root).is_empty();
                let new = !profiles::exists(&root, &id.sub);
                if let Err(e) = profiles::save_identity(&root, &id) {
                    eprintln!("account.json: {e}");
                }
                profiles::fetch_avatar(&root, &id);
                (account, id, new, first)
            });
            with_app(move |app| {
                app.sync.signing_in = None;
                let s = &app.s;
                match res {
                    Ok((account, id, new, first)) => app.signed_in(account, id, new, first),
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

    fn signed_in(&mut self, account: Account, id: Identity, new: bool, first: bool) {
        self.sync.refresh(&self.root.clone());
        if self.profile() == Some(id.sub.as_str()) {
            self.sync.error.clear();
            self.sync.account = Some(Arc::new(account));
            self.run_sync();
        } else if new && first && self.profile().is_none() && profiles::has_library(&self.root) {
            // Asked once, for the first account: the library made before signing in goes with it.
            let s = self.s.clone();
            let title = fill(&s.adopt_title, &[("email", &id.email)]);
            self.confirm_dialog(&title, &s.adopt_text, &s.adopt_ok, false, Confirm::Adopt(id.sub));
            self.ui().set_confirm_cancel(s.adopt_fresh.clone());
        } else {
            self.switch_profile(Some(id.sub), false);
        }
    }

    pub fn cancel_sign_in(&mut self) {
        if let Some(c) = &self.sync.signing_in {
            c.store(true, Ordering::Relaxed);
        }
    }

    pub fn ask_sign_out(&mut self, sub: String) {
        let s = self.s.clone();
        let email = self.sync.accounts.iter().find(|(a, _)| a.sub == sub).map(|(a, _)| a.email.clone()).unwrap_or_default();
        let title = fill(&s.sign_out_title, &[("email", &email)]);
        self.confirm_dialog(&title, &s.sign_out_text, &s.sign_out, false, Confirm::SignOut(sub));
    }

    /// Revokes the account's sign-in and forgets its token; its library stays. The open account is
    /// left first (syncing it one last time) for the library without one.
    pub fn sign_out(&mut self, sub: String) {
        let Some(oauth) = self.sync.oauth.clone() else { return };
        let active = self.profile() == Some(sub.as_str());
        if active && self.switch_profile(None, false) {
            self.after_switch = Some(Confirm::SignOut(sub));
            return;
        }
        let account = if active { self.sync.account.take() } else { Account::load(&sub).map(Arc::new) };
        if let Some(account) = account {
            std::thread::spawn(move || {
                let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build().expect("HTTP client");
                google::sign_out(&oauth, &http, &account);
                with_app(|app| {
                    app.sync.refresh(&app.root.clone());
                    app.render_account();
                });
            });
        }
        self.render_account();
    }

    pub fn ask_remove(&mut self, sub: String) {
        let s = self.s.clone();
        let Some(id) = self.sync.accounts.iter().find(|(a, _)| a.sub == sub).map(|(a, _)| a.clone()) else { return };
        if self.profile() != Some(sub.as_str()) && !self.removable(&sub) {
            self.toast(fill(&s.remove_unsynced, &[("email", &id.email)]), true, Toast::None);
            return;
        }
        let title = fill(&s.remove_title, &[("email", &id.email)]);
        self.confirm_dialog(&title, &s.remove_text, &s.remove_account, true, Confirm::Remove(sub));
    }

    fn removable(&self, sub: &str) -> bool {
        State::load(&profiles::dir(&self.root, Some(sub)).join("sync.json")).clean
    }

    /// The open account is left first, which syncs it one last time.
    pub fn remove_profile(&mut self, sub: String) {
        if self.profile() == Some(sub.as_str()) {
            if self.switch_profile(None, false) {
                self.after_switch = Some(Confirm::Remove(sub));
            }
            return;
        }
        let s = self.s.clone();
        let email = self.sync.accounts.iter().find(|(a, _)| a.sub == sub).map(|(a, _)| a.email.clone()).unwrap_or_default();
        if !self.removable(&sub) {
            self.toast(fill(&s.remove_unsynced, &[("email", &email)]), true, Toast::None);
            return;
        }
        if let (Some(oauth), Some(account)) = (self.sync.oauth.clone(), Account::load(&sub)) {
            std::thread::spawn(move || google::sign_out(&oauth, &reqwest::blocking::Client::new(), &account));
        }
        match profiles::remove(&self.root, &sub) {
            Ok(()) => self.toast(fill(&s.removed, &[("email", &email)]), false, Toast::None),
            Err(e) => self.toast(fill(&s.remove_failed, &[("email", &email), ("msg", &e.to_string())]), true, Toast::None),
        }
        self.sync.avatars.remove(&sub);
        self.sync.refresh(&self.root.clone());
        self.render_account();
    }

    /// Opens another library: playback stops (its resume point saved), the account being left
    /// syncs one last time, the server restarts on the other library's folder, and everything on
    /// screen reloads from it. `adopt` first moves the library without an account into `to`.
    ///
    /// The server restarts rather than switching databases: every cache it keeps (streams, home
    /// sections, daily mixes, downloads, imports) belongs to one library, and a new server starts
    /// with none of them. Replies still on their way from the old one are dropped (`with_app`).
    /// False when the switch can't start.
    pub fn switch_profile(&mut self, to: Option<String>, adopt: bool) -> bool {
        if self.switching || self.leaving || (to.as_deref() == self.profile() && !adopt) {
            return false;
        }
        if self.settings.server.is_some() {
            let msg = self.s.accounts_need_server.to_string();
            self.toast(msg, true, Toast::None);
            return false;
        }
        let Some(server) = self.server.take() else { return false };
        self.switching = true;
        // The click shows at once: the old account's last sync and the server restart take seconds.
        let target = to.as_deref().and_then(|sub| self.sync.accounts.iter().find(|(a, _)| a.sub == sub).map(|(a, _)| a.clone()));
        let row = self.row(target.as_ref());
        let ui = self.ui();
        ui.set_account_label(fill(&self.s.switching_to, &[("name", &row.name)]).into());
        ui.set_account(row);
        ui.set_account_switching(true);
        let listen = self.take_listen();
        self.save_session();
        let old_api = self.api.take();
        crate::api::next_generation();
        self.stop_library();
        let leave = match (&old_api, self.sync.oauth.clone(), self.sync.account.clone()) {
            (Some(api), Some(oauth), Some(account)) => Some((api.clone(), oauth, account, self.sync.state_path.clone(), sync::synced_settings(&self.settings))),
            _ => None,
        };
        let old = self.settings.profile.clone();
        let root = self.root.clone();
        let tools = crate::tools_dir();
        // The account being left syncs after the other one opens, on its own server. Moving its
        // library in, or signing out of or removing it, needs that sync and that server done first.
        let behind = !adopt && self.after_switch.is_none();
        self.leaving = behind;
        std::thread::spawn(move || {
            if let (Some(api), Some(body)) = (&old_api, listen) {
                api.post::<_, Value>("/listens", &body).ok();
            }
            let last_sync = move || leave.and_then(|(api, oauth, account, path, local)| run_once(&api, oauth, account, &path, &local, Duration::from_secs(4), true).ok()).map(|o| o.settings);
            let (remote, later) = if behind {
                (None, Some((last_sync, server)))
            } else {
                let remote = last_sync();
                server.stop();
                (remote, None)
            };
            let adopted = match (&to, adopt) {
                (Some(sub), true) => Some(profiles::adopt_root_library(&root, sub, false).map_err(|e| e.to_string())),
                _ => None,
            };
            let res = crate::backend::start(&profiles::dir(&root, to.as_deref()), &tools, to.is_none());
            // Not `with_app`: this thread used the old server, whose replies it would drop.
            let left = old.clone();
            slint::invoke_from_event_loop(move || {
                crate::app_rc().borrow_mut().profile_opened(old, to, remote, adopted, res);
            })
            .ok();
            if let Some((last_sync, server)) = later {
                let remote = last_sync();
                server.stop();
                slint::invoke_from_event_loop(move || {
                    let app = crate::app_rc();
                    let mut app = app.borrow_mut();
                    app.leaving = false;
                    app.save_remote_settings(left, remote);
                })
                .ok();
            }
        });
        true
    }

    /// Settings another device changed for the account just left; otherwise its next run would
    /// take the old values for changes made here.
    fn save_remote_settings(&self, old: Option<String>, remote: Option<BTreeMap<String, Value>>) {
        if let Some(values) = remote.filter(|v| !v.is_empty()) {
            let s = profiles::load_settings(&self.root, old.as_deref());
            profiles::save_settings(&self.root, old.as_deref(), &sync::with_synced(&s, &values));
        }
    }

    fn profile_opened(&mut self, old: Option<String>, to: Option<String>, remote: Option<BTreeMap<String, Value>>, adopted: Option<Result<(), String>>, res: Result<crate::backend::Server, String>) {
        self.switching = false;
        self.ui().set_account_switching(false);
        self.save_remote_settings(old, remote);
        if let Some(Err(e)) = &adopted {
            let msg = fill(&self.s.adopt_failed, &[("msg", e)]);
            self.toast(msg, true, Toast::None);
        }
        self.enter_profile(to, matches!(adopted, Some(Ok(()))));
        self.start_audio();
        self.apply_fx();
        match res {
            Ok(server) => {
                self.bundled_server = Some(server.url.clone());
                self.api = Some(Api::new(server.url.clone()));
                self.server = Some(server);
                self.load_hidden();
                self.load_downloads();
                self.load_playlists();
                self.load_likes();
                self.restore_session();
                self.run_sync();
            }
            Err(e) => self.home_error = e,
        }
        self.enter();
        let msg = match self.active_identity() {
            Some(id) => fill(&self.s.switched_to, &[("email", &id.email)]),
            None => self.s.switched_local.to_string(),
        };
        self.toast(msg, false, Toast::None);
        match self.after_switch.take() {
            Some(Confirm::SignOut(sub)) => self.sign_out(sub),
            Some(Confirm::Remove(sub)) => self.remove_profile(sub),
            _ => {}
        }
    }

    /// Makes `to` the open library: its settings (a new one starts from this one's look, or from
    /// all of it when it was just moved in), its sign-in and sync state.
    pub fn enter_profile(&mut self, to: Option<String>, adopted: bool) {
        let root = self.root.clone();
        if let Some(sub) = to.as_deref()
            && !profiles::dir(&root, Some(sub)).join("settings.json").exists()
        {
            let seed = if adopted { self.settings.clone() } else { Settings { session: None, search_history: Vec::new(), ..self.settings.clone() } };
            profiles::save_settings(&root, Some(sub), &seed);
        }
        if adopted {
            let mut local = profiles::load_settings(&root, None);
            local.session = None;
            local.search_history.clear();
            profiles::save_settings(&root, None, &local);
        }
        let lang = self.settings.lang.clone();
        self.settings = profiles::load_settings(&root, to.as_deref());
        self.settings.profile = to;
        self.save_settings();
        self.sync.open(&root, self.settings.profile.as_deref());
        let ui = self.ui();
        ui.set_history(crate::vm(self.settings.search_history.iter().map(SharedString::from).collect()));
        self.apply_look();
        self.apply_fx();
        if self.settings.lang != lang {
            self.apply_lang();
        }
        self.render_settings();
        self.render_account();
    }

    /// One sync run in the background, unless one is running or nobody is signed in.
    pub fn run_sync(&mut self) {
        let (Some(api), Some(oauth), Some(account)) = (self.api.clone(), self.sync.oauth.clone(), self.sync.account.clone()) else { return };
        if self.sync.busy || self.switching {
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
            let res = run_once(&api, oauth, account, &path, &local, Duration::from_secs(60), false);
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
                if out.background {
                    self.apply_background();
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
                    self.sync.refresh(&self.root.clone());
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
        self.sync_os();
        if self.settings.lang != lang {
            self.apply_lang();
        }
        self.render_view();
        self.render_settings();
    }

    /// Every few seconds: starts a run when one is due and keeps "Synced · 2 min ago" current.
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
        if self.switching {
            return;
        }
        let local = sync::synced_settings(&self.settings);
        let path = self.sync.state_path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tx.send(run_once(&api, oauth, account, &path, &local, Duration::from_secs(4), true)).ok();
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
