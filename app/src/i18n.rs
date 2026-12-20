//! UI copy in English and Indonesian, ported from client/ui/i18n.js. `Strings` is declared in
//! ui/strings.slint; a field missing on either side is a compile error. `{name}` slots are filled
//! with `fill`.

use crate::Strings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn from_code(code: &str) -> Lang {
        if code == "id" { Lang::Id } else { Lang::En }
    }

    /// Indonesian when Windows' UI language is Indonesian, like v0.4's navigator.language check.
    pub fn system() -> Lang {
        let mut buf = [0u16; 85];
        // SAFETY: the buffer outlives the call and its length is passed.
        let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        let name = String::from_utf16_lossy(&buf[..n.max(1) as usize - 1]);
        if name.to_lowercase().starts_with("id") { Lang::Id } else { Lang::En }
    }
}

macro_rules! strings {
    ($($field:ident: $en:expr, $id:expr;)*) => {
        pub fn strings(lang: Lang) -> Strings {
            match lang {
                Lang::En => Strings { $($field: $en.into(),)* },
                Lang::Id => Strings { $($field: $id.into(),)* },
            }
        }
    };
}

strings! {
    back: "Go back", "Kembali";
    forward: "Go forward", "Maju";
    home: "Home", "Beranda";
    search_label: "Search YouTube", "Cari di YouTube";
    search_placeholder: "What do you want to play?", "Mau dengar apa?";
    minimize: "Minimize", "Perkecil";
    maximize: "Maximize", "Perbesar";
    restore: "Restore", "Pulihkan";
    close: "Close", "Tutup";
    settings: "Settings", "Pengaturan";
    library: "Your Library", "Koleksi Kamu";
    create_playlist: "Create playlist", "Buat playlist";
    playlist_name: "Playlist name", "Nama playlist";
    create_hint: "Enter to create, Esc to cancel", "Enter untuk membuat, Esc untuk batal";
    recently_played: "Recently played", "Baru diputar";
    stats: "Your stats", "Statistik Kamu";
    downloads: "Downloads", "Unduhan";
    liked_songs: "Liked Songs", "Lagu yang Disukai";
    first_playlist_title: "Create your first playlist", "Buat playlist pertamamu";
    first_playlist_text: "Press + above, name it, then add songs from any list.", "Tekan + di atas, beri nama, lalu tambahkan lagu dari daftar mana pun.";
    playlists_error: "Couldn't load playlists", "Playlist gagal dimuat";
    try_again: "Try again", "Coba lagi";
    expand_library: "Expand Your Library", "Luaskan Koleksi Kamu";
    collapse_library: "Collapse Your Library", "Ciutkan Koleksi Kamu";
    coming_soon: "Coming in a later update", "Hadir di pembaruan berikutnya";
    show_all: "Show all", "Tampilkan semua";
    nothing_played: "Nothing played yet. Search for a song and it will show up here.", "Belum ada yang diputar. Cari lagu, nanti muncul di sini.";
    daily_mixes: "Your daily mixes", "Mix harian kamu";
    made_for_you: "Made for you", "Dibuat untuk kamu";
    recommended_playlists: "Recommended playlists", "Playlist rekomendasi";
    mixes_empty: "Your mixes appear after you play a few songs.", "Mix kamu muncul setelah kamu memutar beberapa lagu.";
    playlists_empty: "No recommended playlists right now. Try again later.", "Belum ada playlist rekomendasi. Coba lagi nanti.";
    home_error: "Couldn't load Home", "Beranda gagal dimuat";
    starting_server: "Starting Ambatune's server", "Menyalakan server Ambatune";
    play: "Play", "Putar";
    pause: "Pause", "Jeda";
    col_title: "Title", "Judul";
    col_channel: "Channel", "Channel";
    col_duration: "Duration", "Durasi";
    loading: "Loading", "Memuat";
    list_error: "Couldn't load these songs", "Lagu gagal dimuat";
    search_failed: "Search failed", "Pencarian gagal";
    save_as_playlist: "Save as playlist", "Simpan sebagai playlist";
    more_options: "More options", "Opsi lainnya";
    add_to_playlist: "Add to playlist", "Tambahkan ke playlist";
    new_playlist: "New playlist", "Playlist baru";
    add_to_queue: "Add to queue", "Tambahkan ke antrean";
    like: "Save to Liked Songs", "Simpan ke Lagu yang Disukai";
    unlike: "Remove from Liked Songs", "Hapus dari Lagu yang Disukai";
    go_to_channel: "Go to channel", "Buka channel";
    open_on_youtube: "Open on YouTube", "Buka di YouTube";
    copy_link: "Copy YouTube link", "Salin link YouTube";
    remove_from_playlist: "Remove from this playlist", "Hapus dari playlist ini";
    already_added_title: "Already added", "Sudah ada";
    add_anyway: "Add anyway", "Tetap tambahkan";
    cancel: "Cancel", "Batal";
    view: "View", "Lihat";
    dismiss: "Dismiss", "Tutup";
    kind_tracks: "Songs", "Lagu";
    kind_channels: "Channels", "Channel";
    kind_playlists: "Playlists", "Playlist";
    kind_channel: "Channel", "Channel";
    recent_searches: "Recent searches", "Pencarian terakhir";
    clear_searches: "Clear recent searches", "Hapus pencarian terakhir";
    search_start_text: "Type a song, artist or channel in the box above and press Enter.", "Ketik judul lagu, artis, atau channel di kolom atas, lalu tekan Enter.";
    pick_song: "Pick a song to start listening.", "Pilih lagu untuk mulai mendengarkan.";
    previous: "Previous", "Sebelumnya";
    next: "Next", "Berikutnya";
    shuffle: "Shuffle", "Acak";
    repeat_off: "Repeat: off", "Ulangi: mati";
    repeat_all: "Repeat: all", "Ulangi: semua";
    repeat_one: "Repeat: one", "Ulangi: satu lagu";
    seek: "Seek", "Posisi lagu";
    volume: "Volume", "Volume";
    mute: "Mute", "Bisukan";
    unmute: "Unmute", "Bunyikan";
    lyrics: "Lyrics", "Lirik";
    queue: "Queue", "Antrean";
    mini_player: "Mini player", "Pemutar mini";
    close_panel: "Close panel", "Tutup panel";
    now_playing: "Now playing", "Sedang diputar";
    next_up: "Next up", "Berikutnya";
    nothing_after: "Nothing after this song.", "Tidak ada lagu setelah ini.";
    queue_restarts: "The queue starts over after this song.", "Antrean diulang dari awal setelah lagu ini.";
    finding_similar: "Finding similar songs…", "Mencari lagu serupa…";
    queue_empty: "The queue is empty. Play a song or a list to fill it.", "Antrean masih kosong. Putar lagu atau daftar lagu untuk mengisinya.";
    empty_recent: "Songs you play will show up here.", "Lagu yang kamu putar akan muncul di sini.";
    remove_from_queue: "Remove from the queue", "Hapus dari antrean";
    lyrics_no_track: "Play a song to see its lyrics here.", "Putar lagu untuk melihat liriknya di sini.";
    loading_lyrics: "Loading lyrics", "Memuat lirik";
    lyrics_error: "Couldn't load lyrics", "Lirik gagal dimuat";
    lyrics_unsynced: "These lyrics aren't synced yet.", "Lirik ini belum tersinkron.";
    lyrics_none: "Lyrics aren't available for this song.", "Lirik lagu ini belum tersedia.";
    instrumental: "Instrumental", "Bagian instrumental";
    appearance: "Appearance", "Tampilan";
    theme: "Theme", "Tema";
    theme_dark: "Dark", "Gelap";
    theme_black: "Black", "Hitam";
    theme_light: "Light", "Terang";
    accent: "Accent color", "Warna aksen";
    green: "Green", "Hijau";
    blue: "Blue", "Biru";
    purple: "Purple", "Ungu";
    pink: "Pink", "Merah muda";
    orange: "Orange", "Oranye";
    red: "Red", "Merah";
    teal: "Teal", "Hijau toska";
    custom_color: "Custom color", "Warna kustom";
    custom_color_hint: "A hex color such as #1ed760, then Enter", "Warna hex seperti #1ed760, lalu Enter";
    accent_adjusted: "This color is hard to see on some backgrounds, so lighter and darker versions are used where needed.", "Warna ini sulit terlihat di beberapa latar, jadi versi lebih terang dan lebih gelap dipakai bila perlu.";
    language: "Language", "Bahasa";
    more_settings: "Playback, sound, layout and the other settings from v0.4 arrive in a later update.", "Pemutaran, suara, tata letak, dan pengaturan lain dari v0.4 hadir di pembaruan berikutnya.";
    side_panel: "Side panel", "Panel samping";
}

/// Strings built in Rust (toasts, list meta, queue headings): `{name}` templates, plurals as functions.
pub struct Text {
    pub lang: Lang,
}

impl Text {
    fn pick(&self, en: &str, id: &str) -> String {
        match self.lang {
            Lang::En => en.to_string(),
            Lang::Id => id.to_string(),
        }
    }

    pub fn songs(&self, n: usize) -> String {
        match self.lang {
            Lang::En if n == 1 => "1 song".into(),
            Lang::En => format!("{n} songs"),
            Lang::Id => format!("{n} lagu"),
        }
    }

    /// "2 hr 8 min" / "45 min" / "30 sec" for a list's total length.
    pub fn length(&self, secs: u64) -> String {
        let (h, m) = (secs / 3600, secs % 3600 / 60);
        match (self.lang, h, m) {
            (Lang::En, 1.., _) => format!("{h} hr {m} min"),
            (Lang::Id, 1.., _) => format!("{h} jam {m} mnt"),
            (Lang::En, 0, 1..) => format!("{m} min"),
            (Lang::Id, 0, 1..) => format!("{m} mnt"),
            (Lang::En, 0, 0) => format!("{secs} sec"),
            (Lang::Id, 0, 0) => format!("{secs} dtk"),
        }
    }

    pub fn playlist_meta(&self, n: usize) -> String {
        format!("Playlist · {}", self.songs(n))
    }

    /// Indonesian splits the day into pagi, siang, sore and malam.
    pub fn greeting(&self, hour: u32) -> String {
        match self.lang {
            Lang::En if hour < 12 => "Good morning".into(),
            Lang::En if hour < 18 => "Good afternoon".into(),
            Lang::En => "Good evening".into(),
            Lang::Id if hour < 11 => "Selamat pagi".into(),
            Lang::Id if hour < 15 => "Selamat siang".into(),
            Lang::Id if hour < 18 => "Selamat sore".into(),
            Lang::Id => "Selamat malam".into(),
        }
    }

    pub fn kind(&self, kind: &str) -> String {
        match kind {
            "Mix" => "Mix".into(),
            "Playlist" | "Liked" => "Playlist".into(),
            "Search" => self.pick("Search results", "Hasil pencarian"),
            "Channel" => "Channel".into(),
            "Recent" => self.pick("History", "Riwayat"),
            "YtPlaylist" => self.pick("YouTube playlist", "Playlist YouTube"),
            "Downloads" => self.pick("Downloads", "Unduhan"),
            _ => String::new(),
        }
    }

    pub fn empty(&self, kind: &str, q: &str) -> String {
        match kind {
            "Search" => self.pick(&format!("No results for \"{q}\". Try different words."), &format!("Tidak ada hasil untuk \"{q}\". Coba kata lain.")),
            "Channel" => self.pick("This channel has no videos to play.", "Channel ini belum punya video untuk diputar."),
            "Playlist" => self.pick(
                "This playlist is empty. Add songs with the More options button on any song.",
                "Playlist ini masih kosong. Tambahkan lagu lewat tombol Opsi lainnya di lagu mana pun.",
            ),
            "Mix" => self.pick("This mix has no songs.", "Mix ini belum berisi lagu."),
            "Recent" => self.pick("Songs you play will show up here.", "Lagu yang kamu putar akan muncul di sini."),
            "Liked" => self.pick(
                "Songs you like show up here. Press the heart on any song to save it.",
                "Lagu yang kamu sukai muncul di sini. Tekan ikon hati di lagu mana pun untuk menyimpannya.",
            ),
            "Downloads" => self.pick(
                "Songs you download play without the internet. Choose Download in any song menu.",
                "Lagu yang kamu unduh bisa diputar tanpa internet. Pilih Unduh di menu lagu mana pun.",
            ),
            "YtPlaylist" => self.pick("This playlist has no songs that can be played.", "Playlist ini tidak punya lagu yang bisa diputar."),
            _ => String::new(),
        }
    }

    pub fn added_to(&self, name: &str) -> String {
        self.pick(&format!("Added to {name}"), &format!("Ditambahkan ke {name}"))
    }
    pub fn added_to_queue(&self) -> String {
        self.pick("Added to queue", "Ditambahkan ke antrean")
    }
    pub fn liked(&self, now: bool) -> String {
        if now {
            self.pick("Saved to Liked Songs", "Disimpan ke Lagu yang Disukai")
        } else {
            self.pick("Removed from Liked Songs", "Dihapus dari Lagu yang Disukai")
        }
    }
    pub fn like_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't update Liked Songs: {msg}"), &format!("Lagu yang Disukai gagal diperbarui: {msg}"))
    }
    pub fn link_copied(&self) -> String {
        self.pick("Link copied", "Link disalin")
    }
    pub fn copy_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't copy the link: {msg}"), &format!("Link gagal disalin: {msg}"))
    }
    pub fn open_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't open the link: {msg}"), &format!("Link gagal dibuka: {msg}"))
    }
    pub fn add_error(&self, name: &str, msg: &str) -> String {
        self.pick(&format!("Couldn't add to {name}: {msg}"), &format!("Gagal menambahkan ke {name}: {msg}"))
    }
    pub fn removed_from(&self, name: &str) -> String {
        self.pick(&format!("Removed from {name}"), &format!("Dihapus dari {name}"))
    }
    pub fn remove_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't remove the song: {msg}"), &format!("Lagu gagal dihapus: {msg}"))
    }
    pub fn create_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't create the playlist: {msg}"), &format!("Playlist gagal dibuat: {msg}"))
    }
    pub fn saved_playlist(&self, name: &str) -> String {
        self.pick(&format!("Saved as {name}"), &format!("Disimpan sebagai {name}"))
    }
    pub fn import_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't import the playlist: {msg}"), &format!("Playlist gagal diimpor: {msg}"))
    }
    pub fn already_added(&self, title: &str, name: &str) -> String {
        self.pick(&format!("\"{title}\" is already in {name}. Add it again?"), &format!("\"{title}\" sudah ada di {name}. Tambahkan lagi?"))
    }
    pub fn play_failed_skip(&self, title: &str) -> String {
        self.pick(&format!("Couldn't play \"{title}\". Skipping to the next song."), &format!("\"{title}\" gagal diputar. Lanjut ke lagu berikutnya."))
    }
    pub fn play_failed_stop(&self, title: &str) -> String {
        self.pick(
            &format!("Couldn't play \"{title}\". Stopped after 3 songs failed in a row; check that the server is running."),
            &format!("\"{title}\" gagal diputar. Pemutaran berhenti setelah 3 lagu berturut-turut gagal; pastikan server berjalan."),
        )
    }
    pub fn radio_error(&self, title: &str, msg: &str) -> String {
        self.pick(&format!("Couldn't load songs like \"{title}\": {msg}"), &format!("Lagu yang mirip \"{title}\" gagal dimuat: {msg}"))
    }
    pub fn no_more_like(&self, title: &str) -> String {
        self.pick(&format!("No more songs like \"{title}\" to play."), &format!("Tidak ada lagi lagu yang mirip \"{title}\"."))
    }
    pub fn home_refresh_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't refresh Home: {msg}"), &format!("Beranda gagal diperbarui: {msg}"))
    }
    pub fn radio_label(&self, title: &str) -> String {
        self.pick(&format!("{title} Radio"), &format!("Radio {title}"))
    }
    pub fn next_in_queue(&self) -> String {
        self.pick("Next in queue", "Berikutnya di antrean")
    }
    pub fn playing_from(&self, from: &str) -> String {
        self.pick(&format!("Playing from: {from}"), &format!("Diputar dari: {from}"))
    }
    pub fn next_from(&self, from: &str) -> String {
        self.pick(&format!("Next from: {from}"), &format!("Berikutnya dari: {from}"))
    }
    pub fn recent_load_error(&self, msg: &str) -> String {
        self.pick(&format!("Couldn't load Recently played: {msg}"), &format!("Baru diputar gagal dimuat: {msg}"))
    }
    pub fn server_unreachable(&self, url: &str) -> String {
        self.pick(
            &format!("Can't reach the server at {url}. Check that it's running."),
            &format!("Server di {url} tidak bisa dihubungi. Pastikan server berjalan."),
        )
    }
    pub fn server_replied(&self, status: u16) -> String {
        self.pick(&format!("The server replied {status}."), &format!("Server membalas {status}."))
    }
    pub fn coming_soon(&self) -> String {
        self.pick("Coming in a later update", "Hadir di pembaruan berikutnya")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals_and_lengths() {
        let en = Text { lang: Lang::En };
        let id = Text { lang: Lang::Id };
        assert_eq!(en.songs(1), "1 song");
        assert_eq!(en.songs(30), "30 songs");
        assert_eq!(id.songs(1), "1 lagu");
        assert_eq!(en.length(7680), "2 hr 8 min");
        assert_eq!(id.length(2700), "45 mnt");
        assert_eq!(en.length(42), "42 sec");
        assert_eq!(id.greeting(12), "Selamat siang");
        assert_eq!(en.greeting(12), "Good afternoon");
    }
}
