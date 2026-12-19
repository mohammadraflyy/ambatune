const API = 'https://api.github.com/repos/mohammadraflyy/ambatune/releases/latest';

// English lives in index.html; this holds Indonesian, plus English for strings JS writes.
const T = {
  en: {
    meta: 'Version {v} · {size} MB',
    metaFailed: "Couldn't load the version info. The button opens the releases page instead.",
  },
  id: {
    skip: 'Lewati ke konten',
    navFeatures: 'Fitur',
    navInstall: 'Cara pasang',
    navFaq: 'Tanya jawab',
    heroLine1: 'Ketik lagu apa saja.',
    heroLine2: 'Dengarkan dari YouTube',
    heroLine3: 'di pemutar musik sungguhan.',
    heroLede: 'Ambatune adalah aplikasi desktop gratis untuk Windows. Lagu dicari di YouTube lalu diputar di pemutar lengkap dengan antrean, playlist, dan lirik yang tersinkron. Tanpa akun, tanpa login.',
    download: 'Unduh untuk Windows',
    metaLoading: 'Mengecek versi terbaru…',
    meta: 'Versi {v} · {size} MB',
    metaFailed: 'Info versi gagal dimuat. Tombolnya akan membuka halaman rilis.',
    req: 'Windows 10 atau 11, 64-bit. Bisa dipasang tanpa hak admin.',
    altHome: 'Beranda Ambatune dengan tema gelap: lagu yang baru diputar, tiga mix dari riwayat dengar, dan bar pemutar di bawah.',
    shotsTitle: 'Tampilannya',
    altLyrics: 'Lirik tersinkron memenuhi layar utama dengan tema terang, baris di bawah kursor bergaris bawah.',
    capLyrics: 'Lirik mengikuti lagu baris demi baris. Klik satu baris untuk lompat ke bagian itu.',
    altLight: 'Beranda yang sama dengan tema terang.',
    capLight: 'Tema Gelap, Hitam, atau Terang.',
    altSettings: 'Pengaturan dalam bahasa Indonesia: bahasa, tema, tujuh warna aksen, crossfade, dan putar otomatis.',
    capSettings: 'Tujuh warna aksen, crossfade, dan putar otomatis di Pengaturan.',
    featuresTitle: 'Isinya',
    fgListen: 'Mendengarkan',
    fSearchT: 'Cari di YouTube',
    fSearchD: 'Ketik judul lagu, nama artis, atau channel, lalu tekan Enter.',
    fLyricsT: 'Lirik tersinkron',
    fLyricsD: 'Baris yang sedang dinyanyikan selalu terlihat selama lagu diputar.',
    fAutoT: 'Putar otomatis dan crossfade',
    fAutoD: 'Kalau antrean habis, lagu yang mirip terus diputar. Crossfade menyambung lagu hingga 12 detik.',
    fResumeT: 'Lanjut dari terakhir kali',
    fResumeD: 'Buka lagi aplikasinya, antrean masih sama dan berhenti di detik yang sama.',
    fgLibrary: 'Koleksimu',
    fHomeT: 'Beranda yang mengenal seleramu',
    fHomeD: 'Lagu yang baru diputar dan mix yang disusun dari lagu yang sering kamu dengar.',
    fListsT: 'Playlist dan Lagu yang Disukai',
    fListsD: 'Buat playlist, atur urutannya, dan simpan lagu dengan tombol hati.',
    fStatsT: 'Statistik dengar',
    fStatsD: 'Lama mendengarkan, lagu dan artis teratas, serta hari beruntun, dari hari ini sampai sepanjang waktu.',
    fgYours: 'Sesuai selera',
    fThemeT: 'Tema dan warna aksen',
    fThemeD: 'Gelap, Hitam, atau Terang, dengan tujuh warna aksen.',
    fLangT: 'Bahasa Inggris dan Indonesia',
    fLangD: 'Ganti bahasa di Pengaturan.',
    fDiscordT: 'Status Discord',
    fDiscordD: 'Profil Discord kamu menampilkan lagu yang sedang diputar. Bisa dimatikan di Pengaturan.',
    fKeysT: 'Pintasan keyboard',
    fKeysD: 'Putar, lewati, sukai lagu, dan buka lirik tanpa mouse.',
    fUpdT: 'Update otomatis',
    fUpdD: 'Ada banner saat versi baru keluar. Ambatune mengunduh, memasang, lalu membuka ulang dirinya.',
    installTitle: 'Cara pasang',
    s1T: 'Unduh installer',
    s1D: 'Pakai tombol di atas. Kamu akan mendapat file bernama <code>Ambatune_&lt;versi&gt;_x64-setup.exe</code>.',
    s2T: 'Lewati SmartScreen',
    s2D: 'Installer-nya belum ditandatangani (code signing), jadi Windows bisa memunculkan "Windows protected your PC". Klik <strong>More info</strong>, lalu <strong>Run anyway</strong>.',
    s3T: 'Jalankan setup',
    s3D: 'Ambatune dipasang hanya untuk akun Windows kamu, jadi tidak minta hak admin. Semua yang dibutuhkan (server lokal, yt-dlp, dan Deno) sudah ada di file yang sama.',
    s4T: 'Buka Ambatune dan cari lagu',
    s4D: 'Ketik judul lagu atau nama artis di kolom pencarian, lalu putar.',
    faqTitle: 'Tanya jawab',
    q1: 'Apakah gratis?',
    a1: 'Ya. Tidak ada versi berbayar, langganan, atau iklan di aplikasinya. Kode sumbernya ada di GitHub.',
    q2: 'Perlu akun YouTube atau Google?',
    a2: 'Tidak. Ambatune tidak meminta kamu login ke apa pun.',
    q3: 'Data saya disimpan di mana?',
    a3: 'Di PC kamu sendiri. Playlist, lagu yang disukai, dan riwayat dengar tersimpan di database dalam <code>%APPDATA%\\app.tunebox.desktop</code>. Tidak ada akun Ambatune atau server cloud.',
    q4: 'Bagaimana cara update-nya?',
    a4: 'Aplikasi mengecek versi baru sesaat setelah dibuka dan setiap 6 jam, lalu memunculkan banner. Update-nya ditandatangani, dipasang di tempat, lalu aplikasi dibuka ulang. Kamu juga bisa mengecek sendiri di Pengaturan, bagian Update.',
    q5: 'Kenapa Windows memperingatkan soal installer-nya?',
    a5: 'SmartScreen memperingatkan program yang tidak ditandatangani dengan sertifikat code signing berbayar. Ambatune proyek hobi dan belum punya sertifikat itu. Klik More info, lalu Run anyway.',
    github: 'Kode sumber di GitHub',
    releases: 'Semua rilis',
    disclaimer: 'Ambatune adalah proyek hobi pribadi. Aplikasi ini tidak resmi dan tidak berafiliasi dengan YouTube, Google, atau Spotify. Memutar musik dari YouTube dengan cara ini melanggar Ketentuan Layanan YouTube; gunakan hanya untuk didengarkan sendiri, dengan risiko ditanggung sendiri.',
  },
};

const english = {};
document.querySelectorAll('[data-i18n]').forEach((el) => { english[el.dataset.i18n] = el.innerHTML; });
document.querySelectorAll('[data-i18n-alt]').forEach((el) => { english[el.dataset.i18nAlt] = el.alt; });

let lang = localStorage.getItem('lang') || (navigator.language.toLowerCase().startsWith('id') ? 'id' : 'en');
let release = null; // { v, size, url } once loaded, false if the request failed

function tx(key, vars = {}) {
  const s = T[lang][key] ?? T.en[key] ?? english[key];
  return s.replace(/\{(\w+)\}/g, (_, k) => vars[k]);
}

function renderMeta() {
  const meta = document.getElementById('download-meta');
  if (release === null) meta.textContent = tx('metaLoading');
  else if (release === false) meta.textContent = tx('metaFailed');
  else meta.textContent = tx('meta', release);
}

function setLang(next) {
  lang = next;
  document.documentElement.lang = lang;
  // Static strings from the two tables above; none come from user input.
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const k = el.dataset.i18n;
    if (k !== 'metaLoading') el.innerHTML = lang === 'en' ? english[k] : T.id[k];
  });
  document.querySelectorAll('[data-i18n-alt]').forEach((el) => {
    const k = el.dataset.i18nAlt;
    el.alt = lang === 'en' ? english[k] : T.id[k];
  });
  document.querySelectorAll('.lang button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.lang === lang)));
  renderMeta();
}

document.querySelectorAll('.lang button').forEach((b) => b.addEventListener('click', () => {
  localStorage.setItem('lang', b.dataset.lang);
  setLang(b.dataset.lang);
}));

setLang(lang);

fetch(API, { headers: { Accept: 'application/vnd.github+json' } })
  .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))))
  .then((data) => {
    const asset = data.assets.find((a) => /_x64-setup\.exe$/.test(a.name));
    if (!asset) throw new Error('no installer asset');
    release = { v: data.tag_name.replace(/^v/, ''), size: Math.round(asset.size / 1048576), url: asset.browser_download_url };
    document.getElementById('download').href = release.url;
  })
  .catch(() => {
    release = false;
  })
  .finally(renderMeta);
