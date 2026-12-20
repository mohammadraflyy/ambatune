//! Stats page, sleep timer and mini player (app.js renderStats, sleep.js, miniplayer.js).

use std::time::{Duration, Instant};

use shared::{Stats, StatsRange, Track};
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit;
use slint::{ComponentHandle, SharedString};

use crate::i18n::Lang;
use crate::images::{SMALL, yt};
use crate::{App, Bar, Cover, StatCard, StatRow, View, fill, vm, with_app};

const RANGES: [StatsRange; 5] = [StatsRange::Day, StatsRange::Week, StatsRange::Month, StatsRange::Year, StatsRange::All];
const SLEEP_FADE: f64 = 10.0;

/// "12 hr 34 min" listening time, as listenTime() in app.js.
fn listen_time(app: &App, secs: f64) -> String {
    app.text.length(secs.round() as u64)
}

/// "2026-12-20" -> "20 Dec", "2026-12" -> "Dec 2026"; `long` spells the month out.
pub fn day_label(key: &str, lang: Lang, long: bool) -> String {
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const ID: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
    let parts: Vec<&str> = key.split('-').collect();
    let month = parts.get(1).and_then(|m| m.parse::<usize>().ok()).unwrap_or(1).clamp(1, 12) - 1;
    let names = if lang == Lang::Id { ID } else { EN };
    let name = if long { names[month].to_string() } else { names[month].chars().take(3).collect() };
    match parts.as_slice() {
        [y, _] => format!("{name} {y}"),
        [_, _, d] => format!("{} {name}", d.trim_start_matches('0')),
        _ => key.to_string(),
    }
}

impl App {
    pub fn open_stats(&mut self, range: usize) {
        self.stats_range = range.min(4);
        self.stats = None;
        self.stats_error.clear();
        if !matches!(self.view(), View::Stats) {
            self.go(View::Stats);
        }
        self.render_stats();
        let Some(api) = self.api.clone() else { return };
        let r = ["day", "week", "month", "year", "all"][self.stats_range];
        std::thread::spawn(move || {
            let res = api.get::<Stats>(&format!("/stats?range={r}"));
            with_app(move |app| {
                match res {
                    Ok(s) if RANGES.get(app.stats_range) == Some(&s.range) => app.stats = Some(s),
                    Ok(_) => return,
                    Err(e) => app.stats_error = app.err_text(&e),
                }
                app.render_stats();
            });
        });
    }

    pub fn render_stats(&mut self) {
        let ui = self.ui();
        let c = self.s.clone();
        ui.set_stats_range(self.stats_range as i32);
        ui.set_stats_error(self.stats_error.clone().into());
        ui.set_stats_loading(self.stats.is_none() && self.stats_error.is_empty());
        let Some(d) = self.stats.clone() else { return };
        ui.set_stats_empty(d.total_seconds <= 0.0);
        ui.set_stats_headline(fill(&c.listened_for, &[("time", &listen_time(self, d.total_seconds))]).into());
        ui.set_stats_sub(self.text.minutes_total((d.total_seconds / 60.0).round() as u64).into());
        let cards = vec![
            StatCard { value: d.tracks_played.to_string().into(), label: c.songs_played.clone() },
            StatCard { value: d.distinct_tracks.to_string().into(), label: c.different_songs.clone() },
            StatCard { value: d.distinct_artists.to_string().into(), label: c.artists.clone() },
            StatCard { value: self.text.days(d.streak_days).into(), label: c.current_streak.clone() },
            StatCard { value: self.text.days(d.longest_streak_days).into(), label: c.longest_streak.clone() },
        ];
        ui.set_stats_cards(vm(cards));
        let monthly = d.by_day.first().is_some_and(|x| x.date.len() == 7);
        ui.set_stats_day_title(if monthly { c.by_month_title.clone() } else { c.by_day_title.clone() });
        let max_day = d.by_day.iter().map(|x| x.seconds).fold(1.0, f64::max);
        // About seven axis labels whatever the range, so they never collide.
        let every = d.by_day.len().div_ceil(7).max(1);
        let lang = self.text.lang;
        let days: Vec<Bar> = d
            .by_day
            .iter()
            .enumerate()
            .map(|(i, x)| Bar {
                v: (x.seconds / max_day) as f32,
                label: if i % every == 0 { day_label(&x.date, lang, false).into() } else { SharedString::new() },
                tip: format!("{}: {}", day_label(&x.date, lang, true), listen_time(self, x.seconds)).into(),
            })
            .collect();
        ui.set_stats_days(vm(days));
        let max_hour = d.by_hour.iter().copied().fold(1.0, f64::max);
        let hours: Vec<Bar> = d
            .by_hour
            .iter()
            .enumerate()
            .map(|(h, v)| Bar {
                v: (v / max_hour) as f32,
                label: if h % 6 == 0 { format!("{h}:00").into() } else { SharedString::new() },
                tip: format!("{h}:00: {}", listen_time(self, *v)).into(),
            })
            .collect();
        ui.set_stats_hours(vm(hours));
        let tracks: Vec<StatRow> = d
            .top_tracks
            .iter()
            .enumerate()
            .map(|(i, x)| StatRow {
                rank: (i + 1).to_string().into(),
                title: x.track.title.clone().into(),
                sub: x.track.channel.clone().into(),
                value: listen_time(self, x.seconds).into(),
                cover: Cover { a: self.images.want(&yt(&x.track.id), SMALL), ..Default::default() },
                id: x.track.id.clone().into(),
            })
            .collect();
        ui.set_stats_tracks(vm(tracks));
        let artists: Vec<StatRow> = d
            .top_artists
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let pic = d.top_tracks.iter().find(|x| x.track.channel_id == a.channel_id).map(|x| x.track.id.clone());
                StatRow {
                    rank: (i + 1).to_string().into(),
                    title: a.name.clone().into(),
                    sub: self.text.plays(a.plays).into(),
                    value: listen_time(self, a.seconds).into(),
                    cover: Cover {
                        round: true,
                        a: pic.map(|id| self.images.want(&yt(&id), SMALL)).unwrap_or_default(),
                        initial: a.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into(),
                        ..Default::default()
                    },
                    id: a.channel_id.clone().into(),
                }
            })
            .collect();
        ui.set_stats_artists(vm(artists));
    }

    pub fn stats_play(&mut self, i: usize) {
        let Some(d) = &self.stats else { return };
        let tracks: Vec<Track> = d.top_tracks.iter().map(|x| x.track.clone()).collect();
        let label = self.s.top_tracks.to_string();
        self.play_list(tracks, i, label, "stats".into());
    }

    pub fn stats_artist(&mut self, i: usize) {
        if let Some(a) = self.stats.as_ref().and_then(|d| d.top_artists.get(i)).cloned() {
            self.open_channel(&a.name, &a.channel_id);
        }
    }

    // ---- sleep timer: pause after N minutes (fading out over the last 10 s) or at the end of the song

    pub fn sleep_menu(&mut self, x: f32, y: f32) {
        use crate::library::Act;
        let s = self.s.clone();
        let ui = self.ui();
        let ic = ui.global::<crate::Icons>();
        let mut items = vec![(crate::MenuEntry { kind: 0, label: s.sleep_timer.clone(), icon: ic.get_moon(), danger: false }, Act::None)];
        for m in [15, 30, 45, 60] {
            items.push((crate::MenuEntry { kind: 0, label: fill(&s.sleep_minutes, &[("n", &m.to_string())]).into(), icon: ic.get_moon(), danger: false }, Act::Sleep(m)));
        }
        items.push((crate::MenuEntry { kind: 0, label: s.sleep_end_of_track.clone(), icon: ic.get_moon(), danger: false }, Act::SleepEnd));
        if self.sleep_until.is_some() || self.sleep_end {
            items.push((crate::MenuEntry { kind: 0, label: s.sleep_off.clone(), icon: ic.get_close(), danger: false }, Act::SleepOff));
        }
        self.show_menu(items, x, y - items_height(6));
    }

    pub fn sleep_minutes(&mut self, minutes: u32) {
        self.sleep_off();
        self.sleep_until = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
        self.sleep_timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), || {
            if let Some(app) = crate::APP.with(|a| a.borrow().clone()) {
                app.borrow_mut().sleep_tick();
            }
        });
        self.sleep_tick();
    }

    pub fn sleep_end_of_track(&mut self) {
        self.sleep_off();
        self.sleep_end = true;
        self.ui().set_sleep_label(self.s.sleep_end_of_track.clone());
    }

    pub fn sleep_off(&mut self) {
        self.sleep_timer.stop();
        self.sleep_until = None;
        self.sleep_end = false;
        self.sleep_scale = 1.0;
        self.apply_volume();
        self.ui().set_sleep_label(SharedString::new());
    }

    fn sleep_tick(&mut self) {
        let Some(until) = self.sleep_until else { return };
        let left = until.saturating_duration_since(Instant::now()).as_secs_f64();
        if left <= 0.0 {
            self.sleep_off();
            if self.playing {
                self.toggle_play();
            }
            return;
        }
        self.sleep_scale = if left < SLEEP_FADE { (left / SLEEP_FADE) as f32 } else { 1.0 };
        self.apply_volume();
        let s = left.round() as u64;
        self.ui().set_sleep_label(format!("{}:{:02}", s / 60, s % 60).into());
    }

    /// Called when a song finishes; true means playback stops here instead of moving on.
    pub fn take_sleep_end(&mut self) -> bool {
        if !self.sleep_end {
            return false;
        }
        self.sleep_off();
        true
    }

    // ---- mini player: the same window shrunk to the player bar and kept on top

    pub fn toggle_mini(&mut self) {
        let ui = self.ui();
        let w = ui.window();
        if let Some(saved) = self.mini_saved.take() {
            ui.set_mini_mode(false);
            w.with_winit_window(|ww| ww.set_window_level(winit::window::WindowLevel::Normal));
            w.set_size(saved.0);
            w.set_position(saved.1);
            if saved.2 {
                w.set_maximized(true);
            }
        } else {
            self.mini_saved = Some((w.size(), w.position(), w.is_maximized()));
            if w.is_maximized() {
                w.set_maximized(false);
            }
            ui.set_mini_mode(true);
            w.set_size(slint::LogicalSize::new(380.0, 150.0));
            w.with_winit_window(|ww| ww.set_window_level(winit::window::WindowLevel::AlwaysOnTop));
        }
        crate::kick_pump(300);
    }
}

fn items_height(n: usize) -> f32 {
    n as f32 * 40.0 + 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_labels() {
        assert_eq!(day_label("2026-12-05", Lang::En, false), "5 Dec");
        assert_eq!(day_label("2026-12", Lang::Id, true), "Desember 2026");
    }
}
