//! UI copy in English and Indonesian, ported from client/ui/i18n.js. build.rs turns the field list
//! below into the Slint `L` global and `apply`, which copies a `Strings` into it. `{name}` slots are
//! filled with `fill`.

use slint::SharedString;

include!(concat!(env!("OUT_DIR"), "/strings_apply.rs"));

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
    #[cfg(windows)]
    pub fn system() -> Lang {
        let mut buf = [0u16; 85];
        // SAFETY: the buffer outlives the call and its length is passed.
        let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        let name = String::from_utf16_lossy(&buf[..n.max(1) as usize - 1]);
        if name.to_lowercase().starts_with("id") { Lang::Id } else { Lang::En }
    }

    #[cfg(target_os = "linux")]
    pub fn system() -> Lang {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty());
        Lang::from_locale(&locale.unwrap_or_default())
    }

    /// From a POSIX locale name, like "id_ID.UTF-8".
    #[cfg(target_os = "linux")]
    fn from_locale(name: &str) -> Lang {
        Lang::from_code(name.split(['_', '.', '@']).next().unwrap_or_default())
    }
}

macro_rules! strings {
    ($($field:ident: $en:expr, $id:expr;)*) => {
        #[derive(Clone, Default)]
        pub struct Strings {
            $(pub $field: SharedString,)*
        }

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
    show_all: "Show all", "Tampilkan semua";
    nothing_played: "Nothing played yet. Search for a song and it will show up here.", "Belum ada yang diputar. Cari lagu, nanti muncul di sini.";
    daily_mixes: "Your daily mixes", "Mix harian kamu";
    made_for_you: "Made for you", "Dibuat untuk kamu";
    recommended_playlists: "Recommended playlists", "Playlist rekomendasi";
    mixes_empty: "Your mixes appear after you play a few songs.", "Mix kamu muncul setelah kamu memutar beberapa lagu.";
    playlists_empty: "No recommended playlists right now. Try again later.", "Belum ada playlist rekomendasi. Coba lagi nanti.";
    your_genres: "Your genres", "Genre pilihanmu";
    genres_empty: "Pick the genres you like and Home adds a playlist for each.", "Pilih genre yang kamu suka, lalu Beranda menambahkan playlist untuk tiap genre.";
    choose_genres: "Choose genres", "Pilih genre";
    genres_title: "What do you like to listen to?", "Kamu suka dengar apa?";
    genres_hint: "Pick up to 8. You can change them later in Settings.", "Pilih sampai 8. Kamu bisa mengubahnya nanti di Pengaturan.";
    genres_none: "None picked", "Belum ada yang dipilih";
    home_error: "Couldn't load Home", "Beranda gagal dimuat";
    setup_title: "Getting Ambatune ready…", "Menyiapkan Ambatune…";
    setup_body: "Downloading the YouTube tools Ambatune plays with. This only happens once.", "Mengunduh alat YouTube yang dipakai Ambatune untuk memutar. Ini hanya sekali.";
    setup_offline: "You're offline. Connect to the internet, then try again.", "Kamu sedang offline. Sambungkan ke internet, lalu coba lagi.";
    setup_failed: "The download didn't finish: {msg}", "Unduhan tidak selesai: {msg}";
    play: "Play", "Putar";
    pause: "Pause", "Jeda";
    col_title: "Title", "Judul";
    col_channel: "Channel", "Channel";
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
    lyrics_error: "Couldn't load lyrics", "Lirik gagal dimuat";
    lyrics_unsynced: "These lyrics aren't synced yet.", "Lirik ini belum tersinkron.";
    lyrics_none: "Lyrics aren't available for this song.", "Lirik lagu ini belum tersedia.";
    instrumental: "Instrumental", "Bagian instrumental";
    lyrics_sync: "Sync lyrics", "Sinkronkan lirik";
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
    reset_all: "Reset all settings", "Atur ulang semua";
    reset_section: "Reset this section", "Atur ulang bagian ini";
    settings_search: "Search settings", "Cari pengaturan";
    reset_title: "Reset settings?", "Atur ulang pengaturan?";
    reset: "Reset", "Atur ulang";
    reset_section_confirm: "Put every setting in {section} back to its default?", "Kembalikan semua pengaturan di {section} ke bawaan?";
    reset_all_confirm: "Put every setting back to its default? Your playlists, likes and downloads stay.", "Kembalikan semua pengaturan ke bawaan? Playlist, lagu yang disukai, dan unduhan tetap ada.";
    reset_done: "Settings reset", "Pengaturan diatur ulang";
    background: "Background", "Latar belakang";
    bg_none: "None", "Tidak ada";
    bg_solid: "Solid color", "Warna polos";
    bg_gradient: "Gradient", "Gradasi";
    bg_image: "Image", "Gambar";
    bg_cover: "Current song's cover", "Sampul lagu yang diputar";
    bg_color1: "Color", "Warna";
    bg_color2: "Second color", "Warna kedua";
    bg_angle: "Gradient angle", "Sudut gradasi";
    bg_image_file: "Image", "Gambar";
    choose_image: "Choose image", "Pilih gambar";
    bg_blur: "Blur", "Blur";
    bg_dim: "Dim background", "Gelapkan latar";
    panel_opacity: "Panel opacity", "Kepekatan panel";
    contrast_clamped: "Panels stay a bit more solid than chosen so text remains readable.", "Panel dibuat sedikit lebih pekat dari pilihanmu agar teks tetap terbaca.";
    corner_radius: "Corners", "Sudut";
    radius_sharp: "Sharp", "Tajam";
    radius_normal: "Normal", "Normal";
    radius_round: "Round", "Bulat";
    text_size: "Text and interface size", "Ukuran teks dan tampilan";
    font: "Font", "Font";
    font_system: "System font", "Font sistem";
    density: "Density", "Kerapatan";
    density_compact: "Compact", "Rapat";
    density_comfortable: "Comfortable", "Nyaman";
    density_spacious: "Spacious", "Lega";
    animations: "Animations", "Animasi";
    motion_system: "Follow system", "Ikuti sistem";
    motion_on: "Always on", "Selalu nyala";
    motion_off: "Off", "Mati";
    motion_hint: "Windows has animations turned off; choose Always on for smooth lyrics.", "Animasi Windows sedang mati; pilih Selalu nyala agar lirik bergulir mulus.";
    layout_section: "Layout", "Tata letak";
    sidebar_side: "Your Library side", "Posisi Koleksi Kamu";
    side_left: "Left", "Kiri";
    side_right: "Right", "Kanan";
    sidebar_width: "Your Library width", "Lebar Koleksi Kamu";
    bar_style: "Player bar", "Bilah pemutar";
    bar_standard: "Standard", "Standar";
    bar_compact: "Compact", "Ringkas";
    right_panel: "Side panel on start", "Panel samping saat dibuka";
    panel_closed: "Closed", "Tertutup";
    home_sections: "Home sections", "Bagian Beranda";
    move_up: "Move {name} up", "Pindahkan {name} ke atas";
    move_down: "Move {name} down", "Pindahkan {name} ke bawah";
    card_size: "Card size", "Ukuran kartu";
    size_small: "Small", "Kecil";
    size_medium: "Medium", "Sedang";
    size_large: "Large", "Besar";
    show_quality: "Show audio quality under the song title", "Tampilkan kualitas audio di bawah judul lagu";
    show_lyrics_button: "Show the lyrics button", "Tampilkan tombol lirik";
    playback: "Playback", "Pemutaran";
    audio_quality: "Audio quality", "Kualitas audio";
    quality_high: "High (Opus, about 140 kbps)", "Tinggi (Opus, sekitar 140 kbps)";
    quality_saver: "Data saver (about 70 kbps)", "Hemat data (sekitar 70 kbps)";
    crossfade: "Crossfade", "Crossfade";
    crossfade_hint: "Overlap the end of a song with the start of the next.", "Sambungkan akhir lagu dengan awal lagu berikutnya.";
    autoplay: "Autoplay", "Putar otomatis";
    autoplay_hint: "When the queue runs out, keep playing songs similar to the last one.", "Saat antrean habis, lanjut putar lagu yang mirip dengan lagu terakhir.";
    resume: "Resume where I left off", "Lanjutkan dari terakhir diputar";
    resume_hint: "Reopen with the same queue, paused at the same spot.", "Buka lagi dengan antrean yang sama, dijeda di posisi terakhir.";
    sound_enhancer: "Sound Enhancer", "Penyempurna Suara";
    fx_preset: "Preset", "Preset";
    fx_off: "Off", "Mati";
    fx_clarity: "Clarity", "Jernih";
    fx_preset_bass: "Bass", "Bass";
    fx_vocal: "Vocal", "Vokal";
    fx_preset_spatial: "Spatial", "Spasial";
    fx_night: "Night (quiet, even volume)", "Malam (pelan, volume rata)";
    fx_custom: "Custom", "Kustom";
    fx_spatial: "Spatial (wider stereo)", "Spasial (stereo lebih lebar)";
    fx_spatial_amount: "Spatial amount", "Kekuatan spasial";
    fx_bass: "Bass boost", "Penguat bass";
    fx_bass_amount: "Bass boost amount", "Kekuatan bass";
    fx_normalize: "Normalize volume", "Ratakan volume";
    fx_crossfeed: "Headphone crossfeed", "Crossfeed headphone";
    fx_hint: "Changes apply right away. With everything off, songs play untouched.", "Perubahan langsung berlaku. Kalau semua mati, lagu diputar apa adanya.";
    fx_band: "Equalizer {band}", "Equalizer {band}";
    fx_state_on: "Sound Enhancer: on", "Penyempurna Suara: nyala";
    fx_state_off: "Sound Enhancer: off", "Penyempurna Suara: mati";
    library_section: "Library and downloads", "Koleksi dan unduhan";
    auto_download: "Download Liked Songs automatically", "Unduh Lagu yang Disukai otomatis";
    hidden_title: "Hidden songs and channels", "Lagu dan channel tersembunyi";
    hidden_empty: "Nothing hidden. Use Hide this song in a song menu to keep it out of autoplay.", "Belum ada yang disembunyikan. Pakai Sembunyikan lagu ini di menu lagu agar tidak masuk putar otomatis.";
    unhide: "Unhide", "Tampilkan lagi";
    hidden_channel_label: "Channel: {label}", "Channel: {label}";
    window_section: "Window", "Jendela";
    close_to_tray: "Close button keeps Ambatune running in the tray", "Tombol tutup tetap menjalankan Ambatune di tray";
    close_to_tray_hint: "Music keeps playing after you close the window; quit from the tray icon.", "Musik tetap diputar setelah jendela ditutup; keluar lewat ikon tray.";
    discord_show: "Show what you're listening to", "Tampilkan lagu yang sedang kamu dengar";
    discord_status: "Discord: {state}", "Discord: {state}";
    discord_connected: "connected", "terhubung";
    discord_waiting: "waiting for a song", "menunggu lagu";
    discord_off: "Discord: off", "Discord: mati";
    language_section: "Language and region", "Bahasa dan wilayah";
    updates_section: "Updates", "Pembaruan";
    about: "About", "Tentang";
    server_address: "Server address", "Alamat server";
    server_hint: "The Ambatune server on this computer. It must be a localhost or 127.0.0.1 address, for example http://127.0.0.1:7878.", "Server Ambatune di komputer ini. Harus alamat localhost atau 127.0.0.1, misalnya http://127.0.0.1:7878.";
    server_error: "Enter a local address such as http://127.0.0.1:7878.", "Masukkan alamat lokal, misalnya http://127.0.0.1:7878.";
    about_version: "Ambatune {version}", "Ambatune {version}";
    send_feedback: "Send feedback or report a bug", "Kirim masukan atau laporkan bug";
    hide_song: "Hide this song", "Sembunyikan lagu ini";
    hide_channel: "Don't play from {channel}", "Jangan putar dari {channel}";
    download: "Download", "Unduh";
    remove_download: "Remove download", "Hapus unduhan";
    hidden_song: "Hidden: {label}", "Disembunyikan: {label}";
    hidden_channel: "Won't play from {label}", "Tidak akan memutar dari {label}";
    hide_error: "Couldn't update hidden songs: {msg}", "Lagu tersembunyi gagal diperbarui: {msg}";
    mark_official: "Mark as official channel", "Tandai channel resmi";
    mark_unofficial: "Mark as unofficial channel", "Tandai channel tidak resmi";
    marked_official: "{channel} now counts as the artist's own source", "{channel} sekarang dianggap sumber resmi artis";
    marked_unofficial: "Songs from {channel} won't be recommended", "Lagu dari {channel} tidak akan direkomendasikan";
    mark_error: "Couldn't mark the channel: {msg}", "Channel gagal ditandai: {msg}";
    download_queued: "Downloading {title}", "Mengunduh {title}";
    download_removed: "Removed the download of {title}", "Unduhan {title} dihapus";
    download_error: "Couldn't update the download: {msg}", "Unduhan gagal diperbarui: {msg}";
    dl_queued: "Waiting to download", "Menunggu diunduh";
    dl_downloading: "Downloading", "Mengunduh";
    dl_done: "Downloaded", "Sudah diunduh";
    dl_error: "Download failed", "Gagal diunduh";
    dl_status: "Status", "Status";
    downloads_size: "{size} on this computer", "{size} di komputer ini";
    rename: "Rename", "Ganti nama";
    edit_details: "Edit details", "Edit detail";
    export_playlist: "Export playlist", "Ekspor playlist";
    copy_as_text: "Copy as text", "Salin sebagai teks";
    delete: "Delete", "Hapus";
    delete_title: "Delete playlist?", "Hapus playlist?";
    delete_text: "\"{name}\" and its {songs} will be removed from your library.", "\"{name}\" beserta {songs} di dalamnya akan dihapus dari koleksimu.";
    deleted: "Deleted {name}", "{name} dihapus";
    delete_error: "Couldn't delete the playlist: {msg}", "Playlist gagal dihapus: {msg}";
    rename_error: "Couldn't rename the playlist: {msg}", "Nama playlist gagal diganti: {msg}";
    new_name_for: "New name for {name}", "Nama baru untuk {name}";
    playlist_options: "Options for {name}", "Opsi untuk {name}";
    choose_cover: "Choose image", "Pilih gambar";
    remove_cover: "Remove image", "Hapus gambar";
    description: "Description (optional)", "Deskripsi (opsional)";
    save: "Save", "Simpan";
    cover_invalid: "Use a PNG, JPEG or WebP image up to 2 MB.", "Pakai gambar PNG, JPEG, atau WebP maksimal 2 MB.";
    copied: "Copied", "Disalin";
    reorder_error: "Couldn't move the song: {msg}", "Lagu gagal dipindahkan: {msg}";
    import_playlist: "Import playlist", "Impor playlist";
    import_playlist_file: "Import playlist file", "Impor file playlist";
    playlist_file_invalid: "This file isn't an Ambatune playlist export.", "File ini bukan ekspor playlist Ambatune.";
    import_failed: "Import failed: {msg}", "Impor gagal: {msg}";
    import_from_link: "From a link", "Dari link";
    import_from_text: "From text or file", "Dari teks atau file";
    playlist_link: "YouTube playlist link", "Link playlist YouTube";
    import_link_hint: "Spotify, Apple Music, Deezer, YouTube or YouTube Music playlist links work. The playlist has to be public.", "Bisa pakai link playlist Spotify, Apple Music, Deezer, YouTube, atau YouTube Music. Playlist-nya harus publik.";
    import_lines_label: "Songs, one per line", "Lagu, satu per baris";
    import_lines_placeholder: "Tulus - Hati-Hati di Jalan", "Tulus - Hati-Hati di Jalan";
    import_choose_file: "Choose CSV or TXT file", "Pilih file CSV atau TXT";
    import_name_label: "Playlist name (optional)", "Nama playlist (opsional)";
    import_btn: "Import", "Impor";
    import_detected: "{service} playlist", "Playlist {service}";
    import_unknown_link: "This link isn't from a supported service.", "Link ini bukan dari layanan yang didukung.";
    import_reading: "Reading the playlist…", "Membaca playlist…";
    import_matching: "Matching songs… {done} / {total}", "Mencocokkan lagu… {done} / {total}";
    import_done: "Added {matched} of {total} songs to {name}.", "{matched} dari {total} lagu ditambahkan ke {name}.";
    import_truncated: "Only the first {n} songs could be read from this link. A CSV export gets the full list.", "Hanya {n} lagu pertama yang bisa dibaca dari link ini. Pakai ekspor CSV untuk daftar lengkapnya.";
    copy_list: "Copy list", "Salin daftar";
    import_need_link: "Paste a playlist link first.", "Tempel link playlist dulu.";
    import_need_text: "Add some songs or choose a file first.", "Tambahkan lagu atau pilih file dulu.";
    import_use_text: "Paste the songs as text or use a CSV export instead.", "Tempel lagunya sebagai teks atau pakai ekspor CSV.";
    import_failed_generic: "The import stopped without a reason.", "Impor berhenti tanpa alasan.";
    range_day: "Today", "Hari ini";
    range_week: "This week", "Minggu ini";
    range_month: "This month", "Bulan ini";
    range_year: "This year", "Tahun ini";
    range_all: "All time", "Sepanjang waktu";
    listened_for: "You listened for {time}", "Kamu mendengarkan selama {time}";
    songs_played: "Songs played", "Lagu diputar";
    different_songs: "Different songs", "Lagu berbeda";
    artists: "Artists", "Artis";
    current_streak: "Current streak", "Beruntun saat ini";
    longest_streak: "Longest streak", "Beruntun terlama";
    stats_error: "Couldn't load your stats", "Statistik gagal dimuat";
    stats_empty: "Nothing to show yet. Listen to a few songs and your stats will appear here.", "Belum ada data. Dengarkan beberapa lagu, nanti statistikmu muncul di sini.";
    by_day_title: "Listening time per day", "Waktu dengar per hari";
    by_month_title: "Listening time per month", "Waktu dengar per bulan";
    by_hour_title: "When you listen", "Kapan kamu mendengarkan";
    top_tracks: "Top songs", "Lagu teratas";
    top_artists: "Top artists", "Artis teratas";
    sleep_timer: "Sleep timer", "Timer tidur";
    sleep_minutes: "{n} minutes", "{n} menit";
    sleep_end_of_track: "End of this song", "Akhir lagu ini";
    sleep_off: "Turn off timer", "Matikan timer";
    sleep_on_label: "Sleep timer: {left}", "Timer tidur: {left}";
    mini_enter: "Mini player", "Pemutar mini";
    mini_exit: "Back to full window", "Kembali ke jendela penuh";
    updates_check: "Check for updates", "Periksa pembaruan";
    updates_auto: "Check for updates automatically", "Periksa pembaruan otomatis";
    update_now: "Update now", "Perbarui sekarang";
    later: "Later", "Nanti";
    update_title: "Update to Ambatune {version}", "Perbarui ke Ambatune {version}";
    no_notes: "No release notes.", "Tidak ada catatan rilis.";
    updates_checking: "Checking…", "Memeriksa…";
    updates_latest: "You have the latest version.", "Kamu sudah memakai versi terbaru.";
    updates_available: "Ambatune {version} is available", "Ambatune {version} tersedia";
    updates_install: "Download & update", "Unduh & perbarui";
    updates_downloading: "Downloading…", "Mengunduh…";
    updates_installing: "Installing, Ambatune will restart…", "Memasang, Ambatune akan dimulai ulang…";
    updates_failed: "Update failed: {msg}", "Pembaruan gagal: {msg}";
    updates_check_failed: "Could not check for updates: {msg}", "Gagal memeriksa pembaruan: {msg}";
    updates_bad_signature: "The update's signature did not match, so it was not installed.", "Tanda tangan pembaruan tidak cocok, jadi tidak dipasang.";
    dialog_missing: "Couldn't open a file dialog. Install xdg-desktop-portal or zenity.", "Dialog file tidak bisa dibuka. Pasang xdg-desktop-portal atau zenity.";
    bg_image_error: "Couldn't use that image: {msg}", "Gambar itu tidak bisa dipakai: {msg}";
    account_section: "Account & sync", "Akun & sinkronisasi";
    sync_unavailable: "Google sync isn't available in this build of Ambatune.", "Sinkronisasi Google tidak tersedia di versi Ambatune ini.";
    sync_intro: "Sign in to keep your playlists, liked songs, hidden songs, history and settings the same on every PC you use.", "Masuk agar playlist, lagu yang disukai, lagu tersembunyi, riwayat, dan pengaturanmu sama di setiap PC yang kamu pakai.";
    sync_privacy: "Your data is stored in a hidden folder in your own Google Drive. Ambatune can't see your other files.", "Datamu disimpan di folder tersembunyi di Google Drive milikmu sendiri. Ambatune tidak bisa melihat file lainmu.";
    sync_local_note: "Downloaded songs and this PC's own settings, like volume, window and tray, stay on this PC.", "Lagu yang diunduh dan pengaturan khusus PC ini, seperti volume, jendela, dan tray, tetap di PC ini.";
    sign_in_google: "Sign in with Google", "Masuk dengan Google";
    sign_in_waiting: "Finish signing in in your browser.", "Selesaikan proses masuk di browser.";
    sign_in_waiting_hint: "If Google says the app isn't verified, choose Advanced, then Go to Ambatune.", "Jika Google bilang aplikasi belum diverifikasi, pilih Lanjutan, lalu Buka Ambatune.";
    sync_now: "Sync now", "Sinkronkan sekarang";
    syncing: "Syncing…", "Menyinkronkan…";
    sync_never: "Not synced yet", "Belum disinkronkan";
    last_synced: "Synced · {when}", "Disinkronkan · {when}";
    sign_out: "Sign out", "Keluar";
    sign_out_title: "Sign out of {email}?", "Keluar dari {email}?";
    sign_out_text: "This PC stops syncing this account. Its library stays on this PC, and the copy in your Google Drive stays for your other PCs.", "PC ini berhenti menyinkronkan akun ini. Koleksinya tetap di PC ini, dan salinan di Google Drive tetap ada untuk PC lainmu.";
    sync_err_offline: "Can't reach Google. Ambatune tries again when you're back online.", "Tidak bisa terhubung ke Google. Ambatune mencoba lagi saat kamu online.";
    sync_err_signed_out: "Google signed this PC out. Sign in again to keep syncing.", "Google mengeluarkan PC ini. Masuk lagi untuk lanjut sinkronisasi.";
    sync_err_busy: "Google Drive is busy right now. Ambatune tries again in a few minutes.", "Google Drive sedang sibuk. Ambatune mencoba lagi beberapa menit lagi.";
    sync_err_failed: "Sync didn't finish: {msg}", "Sinkronisasi tidak selesai: {msg}";
    sign_in_denied: "Google didn't allow the sign-in. If it said access is blocked, the app's owner has to add your Google account as a test user first.", "Google tidak mengizinkan proses masuk. Jika tertulis akses diblokir, pemilik aplikasi perlu menambahkan akun Google-mu sebagai pengguna uji dulu.";
    sign_in_timeout: "Sign-in timed out. Try again when you're ready.", "Waktu masuk habis. Coba lagi kalau sudah siap.";
    sign_in_no_drive: "Ambatune needs access to its own Drive folder to sync. Sign in again and leave that box ticked.", "Ambatune perlu akses ke folder Drive-nya sendiri untuk sinkronisasi. Masuk lagi dan biarkan kotak itu tercentang.";
    sign_in_offline: "Can't reach Google. Check your connection and try again.", "Tidak bisa terhubung ke Google. Periksa koneksimu lalu coba lagi.";
    sign_in_failed: "Sign-in didn't work: {msg}", "Gagal masuk: {msg}";
    account_label: "Account: {email}", "Akun: {email}";
    account_label_local: "Account: not signed in", "Akun: belum masuk";
    account_menu: "Account menu", "Menu akun";
    no_account: "No account", "Tanpa akun";
    no_account_hint: "Library on this PC only", "Koleksi hanya di PC ini";
    sync_failed_short: "Sync failed", "Sinkronisasi gagal";
    signed_out_status: "Signed out", "Sudah keluar";
    add_account: "Add another account", "Tambah akun lain";
    use_without_account: "Use without an account", "Pakai tanpa akun";
    account_settings: "Account & sync settings", "Pengaturan akun & sinkronisasi";
    sign_out_of: "Sign out of {email}", "Keluar dari {email}";
    accounts_heading: "Accounts on this PC", "Akun di PC ini";
    in_use: "In use", "Sedang dipakai";
    switch_account: "Switch", "Pindah";
    switch_to: "Switch to {name}", "Pindah ke {name}";
    switching_to: "Switching to {name}…", "Pindah ke {name}…";
    sign_in_again: "Sign in again", "Masuk lagi";
    remove_account: "Remove", "Hapus";
    remove_title: "Remove {email} from this PC?", "Hapus {email} dari PC ini?";
    remove_text: "Its playlists, liked songs, history and downloaded songs are deleted from this PC. The copy in your Google Drive stays, and signing in again brings it back.", "Playlist, lagu yang disukai, riwayat, dan lagu yang diunduh di akun ini dihapus dari PC ini. Salinan di Google Drive tetap ada, dan masuk lagi akan mengembalikannya.";
    remove_unsynced: "{email} has changes that aren't in Google Drive yet. Open it, let it sync, then remove it.", "{email} punya perubahan yang belum ada di Google Drive. Buka akunnya, tunggu sinkronisasi selesai, lalu hapus.";
    removed: "{email} removed from this PC", "{email} dihapus dari PC ini";
    remove_failed: "Couldn't remove {email}: {msg}", "Gagal menghapus {email}: {msg}";
    adopt_title: "Use your current library with {email}?", "Pakai koleksimu sekarang dengan {email}?";
    adopt_text: "Your playlists, liked songs, history and downloads move to this account and sync to your Google Drive. Start fresh keeps them on this PC, under Use without an account.", "Playlist, lagu yang disukai, riwayat, dan unduhanmu pindah ke akun ini dan disinkronkan ke Google Drive. Mulai baru menyimpannya di PC ini, di Pakai tanpa akun.";
    adopt_ok: "Use current library", "Pakai koleksi ini";
    adopt_fresh: "Start fresh", "Mulai baru";
    adopt_failed: "Your library stayed on this PC without an account: {msg}", "Koleksimu tetap di PC ini tanpa akun: {msg}";
    switched_to: "Now using {email}", "Sekarang memakai {email}";
    switched_local: "Now using Ambatune without an account", "Sekarang memakai Ambatune tanpa akun";
    accounts_need_server: "Switching accounts needs Ambatune's own server. Clear the server address in Settings > About first.", "Ganti akun butuh server bawaan Ambatune. Kosongkan alamat server di Pengaturan > Tentang dulu.";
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

    /// "just now", "5 min ago", "3 h ago", "2 days ago".
    pub fn ago(&self, ms: i64) -> String {
        let min = ms.max(0) / 60_000;
        match (self.lang, min) {
            (Lang::En, 0) => "just now".into(),
            (Lang::Id, 0) => "baru saja".into(),
            (Lang::En, 1..60) => format!("{min} min ago"),
            (Lang::Id, 1..60) => format!("{min} mnt lalu"),
            (Lang::En, 60..1440) => format!("{} h ago", min / 60),
            (Lang::Id, 60..1440) => format!("{} jam lalu", min / 60),
            (Lang::En, _) if min < 2880 => "1 day ago".into(),
            (Lang::En, _) => format!("{} days ago", min / 1440),
            (Lang::Id, _) => format!("{} hari lalu", min / 1440),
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
    pub fn playlist_file_imported(&self, name: &str, n: usize) -> String {
        match self.lang {
            Lang::En => format!("Imported {name} with {}", self.songs(n)),
            Lang::Id => format!("{name} diimpor dengan {n} lagu"),
        }
    }
    pub fn import_unmatched(&self, n: usize) -> String {
        match self.lang {
            Lang::En if n == 1 => "Couldn't find 1 song".into(),
            Lang::En => format!("Couldn't find {n} songs"),
            Lang::Id => format!("{n} lagu tidak ditemukan"),
        }
    }
    pub fn minutes_total(&self, n: u64) -> String {
        match self.lang {
            Lang::En if n == 1 => "1 minute in total".into(),
            Lang::En => format!("{n} minutes in total"),
            Lang::Id => format!("Total {n} menit"),
        }
    }
    pub fn days(&self, n: u32) -> String {
        match self.lang {
            Lang::En if n == 1 => "1 day".into(),
            Lang::En => format!("{n} days"),
            Lang::Id => format!("{n} hari"),
        }
    }
    pub fn plays(&self, n: u32) -> String {
        match self.lang {
            Lang::En if n == 1 => "1 play".into(),
            Lang::En => format!("{n} plays"),
            Lang::Id => format!("{n} kali diputar"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_language_from_the_locale() {
        for (name, lang) in [("id_ID.UTF-8", Lang::Id), ("id", Lang::Id), ("en_US.UTF-8", Lang::En), ("C", Lang::En), ("", Lang::En)] {
            assert_eq!(Lang::from_locale(name), lang, "{name:?}");
        }
    }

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
