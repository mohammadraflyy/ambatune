const API = 'https://api.github.com/repos/mohammadraflyy/ambatune/releases/latest';

// English lives in index.html; this holds Indonesian, plus English for strings JS writes.
const T = {
  en: {
    meta: 'Version {v} · {size} MB',
    metaFailed: "Couldn't load the version info. The button opens the releases page instead.",
  },
  id: {
    skip: 'Lewati ke konten',
    navNews: 'Berita',
    navFeatures: 'Fitur',
    navInstall: 'Cara pasang',
    navFaq: 'Tanya jawab',
    heroLine1: 'Ketik lagu apa saja.',
    heroLine2: 'Dengarkan dari YouTube',
    heroLine3: 'di pemutar musik sungguhan.',
    heroLede: 'Ambatune adalah aplikasi desktop gratis untuk Windows. Lagu dicari di YouTube lalu diputar di pemutar lengkap dengan antrean, playlist, dan lirik yang tersinkron. Tidak perlu akun.',
    newTag: 'Baru di 2.9',
    newLine: 'Pilih genre yang kamu suka, dan pengaturanmu ikut ke semua perangkat.',
    newsTitle: 'Berita',
    newsMore: 'Tampilkan berita lama',
    postRelease: 'Rilis di GitHub',
    p210Date: '31 Desember 2026',
    p210T: 'Ambatune untuk Linux, versi beta',
    p210a: 'Ambatune sekarang tersedia untuk Linux x86_64 dan ARM64, sebagai AppImage atau Flatpak.',
    p210b: 'Ini beta pertama dan belum pernah dites di desktop sungguhan. Kalau ada yang rusak, laporkan dari Pengaturan.',
    p210c: 'Kalau tidak ada system tray, misalnya di GNOME bawaan, tombol tutup mengecilkan jendela, bukan menyembunyikannya.',
    p210d: 'Di Windows tidak ada yang berubah: 2.9.1 tetap versi terbaru.',
    p210Get: 'Cara pasang di Linux',
    p291Date: '29 Desember 2026',
    p291T: 'Tambahkan ke playlist berfungsi lagi',
    p291a: 'Tambahkan ke playlist di menu lagu menutup menu tanpa menyimpan apa pun. Sekarang lagunya masuk, atau dibuatkan playlist baru berisi lagu itu.',
    p291b: 'Pesan seperti "Ditambahkan ke antrean" tergambar di bawah tepi jendela. Sekarang muncul di atas pemutar.',
    p291c: 'Pencarian, Beranda, dan halaman artis menjalankan banyak proses yt-dlp sekaligus. Sekarang pemuatan di latar belakang berjalan satu per satu, jadi lebih ringan untuk PC-mu; saat Beranda pertama dibuka, playlist-nya muncul satu per satu.',
    p29Date: '21 Desember 2026',
    p29T: 'Genre pilihanmu di Beranda',
    p29a: 'Beri tahu Ambatune genre yang kamu suka, sampai 8 dari 16, dan Beranda menampilkan satu playlist untuk tiap genre di Genre pilihanmu. Ambatune menanyakannya sekali saat Beranda pertama dibuka; ubah pilihanmu nanti dari bagian itu atau di Pengaturan, Tata letak.',
    p29b: 'Genre pilihanmu tersimpan di akunmu dan ikut ke perangkatmu yang lain.',
    p29c: 'Gambar latar yang kamu pilih sekarang juga ikut tersinkron, bersama pengaturan gerakan, lanjutkan dari terakhir diputar, tutup ke tray, Discord, dan riwayat pencarian. Ukuran jendela, volume, dan alamat server tetap per perangkat.',
    p29d: 'Saat ukuran unduhan update tidak diketahui, jendela update menampilkan bilah bergerak, bukan bilah kosong.',
    p282Date: '21 Desember 2026',
    p282T: 'File log dan pemutaran yang lebih stabil',
    p282a: 'Ambatune sekarang menyimpan log, ambatune.log, di folder datanya. Saat kamu melaporkan bug dari Pengaturan, laporannya menyebutkan lokasi file itu.',
    p282b: 'Saat jendela tersembunyi atau sibuk, perpindahan ke lagu berikutnya bisa terlewat, sehingga pemutar tetap menampilkan lagu yang sudah selesai. Sekarang pemutar selalu mengikuti.',
    p282c: 'Lagu yang kamu mundurkan lalu putar ulang bisa terhitung lebih panjang dari durasinya, dan riwayat dengar itu dibuang. Sekarang terhitung sebagai satu kali dengar penuh, jadi tetap memengaruhi radiomu.',
    p282d: 'Masuk dengan Google membaca balasan browser sampai lengkap, jadi kode masuk tidak lagi terlewat saat balasannya datang terpisah.',
    p281Date: '21 Desember 2026',
    p281T: 'Link artis, progres update, dan perbaikan pemutaran',
    p281a: 'Impor playlist sekarang juga menerima link artis Spotify. Sepuluh lagu teratas artis itu di Spotify ditambahkan sebagai playlist baru.',
    p281b: 'Menekan Unduh & perbarui di Pengaturan sekarang membuka jendela update dengan progres unduhan, bukan langsung memulai ulang aplikasi tanpa pemberitahuan.',
    p281c: 'Setelah antrean diubah atau lagu lain diputar, akhir sebuah lagu bisa memutar lagu yang berbeda dari yang ditampilkan, dengan waktu melewati panjang lagunya. Pemutar sekarang selalu menampilkan lagu yang sedang diputar.',
    p28Date: '21 Desember 2026',
    p28T: 'Radio belajar dari lagu yang kamu lewati',
    p28Lede: 'Radio, autoplay, dan Daily Mix sekarang memperhitungkan reaksimu, memakai riwayat yang sudah ada di perangkatmu.',
    p28a: 'Lagu yang kamu dengar sampai habis, sukai, atau simpan di playlist menambah nilai lagu itu dan artisnya. Lagu yang kamu lewati dalam 30 detik pertama mengurangi keduanya; melewati di bagian akhir hanya mengurangi sedikit.',
    p28b: 'Lewati lagu yang sama di awal dua kali, dan radio berhenti menyarankannya. Lewati di awal tiga lagu dari satu artis, dan artis itu juga tidak ikut. Putar atau sukai lagi untuk mengembalikannya.',
    p28c: 'Bagian radio yang berasal dari lagu favoritmu sekarang memakai reaksi ini, bukan jumlah putar yang ikut menghitung lagu yang kamu lewati.',
    p28d: 'Radio lagu lebih konsisten mengikuti artis lagunya, juga saat channel artis itu baru dikenal Ambatune.',
    p27Date: '21 Desember 2026',
    p27T: 'Radio artis',
    p27Lede: 'Tombol putar di halaman artis sekarang memulai radio yang dibangun dari artis itu, dan radio lagu juga lebih berpegang pada artis lagunya.',
    p27a: 'Radio artis mengambil lagu dari album-album artis di YouTube, bergantian antar album, jadi yang terdengar bukan hanya rilisan terbaru. Artis yang mirip mulai masuk setelah dua lagu pertama.',
    p27b: 'Setiap radio sekarang mencampur tiga sumber: sekitar 60% dari artis utama, 25% dari artis yang mirip, dan 15% dari lagu yang sering kamu putar. Lagu yang kamu putar dalam tiga jam terakhir tidak ikut.',
    p27c: 'Saat autoplay melanjutkan radio artis, artis itu tetap jadi yang utama, tidak bergeser ke artis lagu terakhir. Lagu yang kamu tambahkan sendiri ke antrean tetap di tempatnya.',
    p27d: 'Kalau sebuah video sudah tidak tersedia, Ambatune mencari upload resmi lain dari lagu yang sama dan memutarnya, bukan melewatinya.',
    p27e: 'Trailer, wawancara, dan video tur dari channel artis tidak lagi diputar sebagai lagu.',
    p26Date: '21 Desember 2026',
    p26T: 'Upload artisnya sendiri didahulukan',
    p26Lede: 'Di YouTube ada banyak salinan dari lagu yang sama. Sekarang Ambatune mengecek asal setiap upload sebelum memutar atau menyarankannya.',
    p26a: 'Setiap lagu mendapat skor dari channel, judul, dan durasinya. Cover, remix, nightcore, versi slowed dan sped up, reupload lirik, dan kompilasi panjang mendapat skor rendah, kecuali berasal dari channel artisnya sendiri.',
    p26b: 'Radio, autoplay, serta saran di Daily Mix dan Beranda melewati upload yang skornya rendah, dan mendahulukan lagu dari channel terverifikasi dibanding yang belum pasti.',
    p26c: 'Pencarian tetap menampilkan semua hasil, tapi upload artisnya sendiri ada di atas dan setiap lagu hanya muncul sekali. Kalau kamu mencari "cover" atau "lyrics", kata itu tidak lagi menurunkan skor hasilnya.',
    p26d: 'Ambatune mempelajari channel milik artis dari upload mereka sendiri: channel terverifikasi yang namanya sama dengan artisnya, channel Topic, dan channel VEVO.',
    p26e: 'Menu ⋯ sebuah lagu bisa menandai channel-nya resmi atau tidak resmi. Pakai untuk label rekaman: upload mereka memang rilis asli, tapi Ambatune tidak bisa memastikannya sendiri, jadi dianggap belum pasti.',
    p252Date: '21 Desember 2026',
    p252T: 'Kontrol putar tetap di tengah',
    p252D: 'Bilah pemutar sekarang terdiri dari tiga bagian dengan ukuran tetap: lagu di kiri, kontrol putar di tengah, dan tombol tambahan di kanan. Judul lagu yang panjang tidak lagi menggeser tombol putar dari tengah, dan tiap bagian tetap di dalam tempatnya sendiri. Di jendela yang sempit, bilah menyembunyikan tombol Baru diputar dan hitung mundur timer tidur; Baru diputar tetap ada di sidebar.',
    p251Date: '21 Desember 2026',
    p251T: 'Latar pilihanmu sekarang memenuhi seluruh jendela',
    p251D: 'Kalau kamu memasang latar warna, gradien, atau gambar di Pengaturan, title bar di bagian atas jendela sekarang ikut menampilkannya, bukan lagi strip polos.',
    p25Date: '21 Desember 2026',
    p25T: 'Lebih cepat terbuka, dan ganti akun langsung merespons',
    p25Lede: 'Update ini soal menunggu lebih sebentar. Beranda tampil lebih cepat, dan tombol akun langsung bereaksi begitu diklik.',
    p25a: 'Aplikasi tidak lagi menunggu yt-dlp sebelum mulai memuat. Menanyakan versi ke yt-dlp makan sekitar 2 detik setiap kali jalan, jadi pengecekan itu sekarang berjalan di belakang.',
    p25b: 'Beranda dibuka dari salinan yang disimpan terakhir kali. Di PC pengembang, Beranda setelah aplikasi dibuka ulang turun dari 6,6 detik ke di bawah 0,01 detik. Salinan yang lebih dari satu jam diperbarui di belakang.',
    p25c: 'Saat pertama kali dibuka, Beranda menampilkan yang sudah siap dalam sekitar 3 detik, lalu sisanya menyusul.',
    p25d: 'Saat ganti akun, title bar langsung menampilkan akun yang kamu pilih beserta spinner. Akun yang kamu tinggalkan menyelesaikan sinkronisasi terakhirnya di belakang.',
    p25e: 'Di Pengaturan, garis pemisah tidak lagi menempel ke teks keterangan atau tombol di atasnya.',
    p25f: 'yt-dlp mengecek update-nya sendiri 30 detik setelah aplikasi dibuka, jadi Beranda tidak ikut melambat.',
    p24Date: '20 Desember 2026',
    p24T: 'Satu koleksi per akun Google',
    p24D: 'Setiap akun Google yang kamu pakai untuk masuk punya koleksinya sendiri: playlist, lagu yang disukai, dan riwayat. Pindah antarakun lewat tombol akun di title bar. Koleksi tanpa akun tetap ada di PC ini seperti biasa.',
    p23Date: '20 Desember 2026',
    p23T: 'Sinkronkan koleksimu lewat Google Drive',
    p23D: 'Masuk dengan Google, lalu playlist, lagu yang disukai, item yang disembunyikan, dan riwayat dengarmu tersinkron antar-PC lewat Google Drive milikmu sendiri. Pengaturan punya halaman baru, Akun & sinkronisasi. Masuk dengan Google tidak wajib.',
    p22Date: '20 Desember 2026',
    p22T: 'Satu proses, bukan dua',
    p22D: 'Server musiknya sekarang berjalan di dalam aplikasi, bukan sebagai program terpisah. Di halaman lirik, ada tombol untuk menyinkronkan lirik lagi setelah kamu menggulirnya sendiri.',
    p21Date: '20 Desember 2026',
    p21T: 'Installer yang lebih ringan',
    p21D: 'Installer tidak lagi membawa yt-dlp dan deno. Ambatune mengunduh keduanya saat pertama kali dibuka.',
    download: 'Unduh untuk Windows',
    metaLoading: 'Mengecek versi terbaru…',
    meta: 'Versi {v} · {size} MB',
    metaFailed: 'Info versi gagal dimuat. Tombolnya akan membuka halaman rilis.',
    req: 'Windows 10 atau 11, 64-bit. Bisa dipasang tanpa hak admin.',
    linuxReq: 'Pakai Linux? <a href="#linux">Coba versi beta</a>, dalam bentuk AppImage atau Flatpak.',
    altSearch: 'Ambatune 2.5 dengan latar gradien biru yang sampai ke belakang title bar, menampilkan hasil pencarian radiohead: kata kuncinya sebagai judul besar, 20 lagu, tab lagu, channel, dan playlist, lalu daftar lagunya.',
    newTitle: 'Yang baru di 2.0',
    nNativeT: 'Aplikasi native, tanpa web view',
    nNativeD: 'Ambatune ditulis ulang dengan Rust dan toolkit Slint. Aplikasinya tidak lagi berjalan di dalam Microsoft Edge WebView2, jadi cukup satu proses, bukan tujuh, dan jendelanya muncul jauh di bawah satu detik.',
    nAudioT: 'Mesin audio sendiri',
    nAudioD: 'Lagu bersambung tanpa jeda. Crossfade mencampur dua lagu sampel demi sampel, dan Penyempurna Suara berjalan langsung di mesinnya. Stream-nya tetap Opus sekitar 140 kbps.',
    nSettingsT: 'Pengaturan, satu halaman per kategori',
    nSettingsD: 'Cari di semua pengaturan, reset satu bagian atau semuanya, dan pilih warna aksen sendiri, font, ukuran teks, serta kerapatan. Animasi mengikuti pengaturan Windows, atau bisa kamu nyalakan dan matikan sendiri.',
    nKeepT: 'Koleksimu ikut pindah',
    nKeepD: 'Update dari 0.4 tetap menyimpan playlist, lagu yang disukai, riwayat, dan unduhanmu, dan pengaturanmu ikut terbawa.',
    memCaption: 'Memori di halaman Beranda',
    memMeasure: 'Ukuran',
    memWs: 'Working set',
    memPrivate: 'Memori privat',
    memNote: 'Saat disembunyikan di tray, 2.0 turun ke sekitar 10 MB. Angkanya dibulatkan, diukur di PC pengembang saat aplikasi diam di Beranda. Di PC kamu bisa berbeda.',
    shotsTitle: 'Tampilannya',
    altLyrics: 'Lirik tersinkron lagu No Surprises dari Radiohead memenuhi layar utama, baris yang sedang dinyanyikan berwarna putih dan baris di sekitarnya lebih redup.',
    capLyrics: 'Lirik mengikuti lagu baris demi baris. Klik satu baris untuk lompat ke bagian itu.',
    altStats: 'Halaman Statistik untuk minggu ini: lama mendengarkan, jumlah lagu, artis, hari beruntun, serta grafik batang waktu dengar per hari dan per jam.',
    capStats: 'Statistik dengarmu, dari hari ini sampai sepanjang waktu.',
    altSettings: 'Halaman Tampilan di Pengaturan: daftar kategori di kiri, lalu tema, tujuh warna aksen, warna kustom, latar gradien dengan dua warna dan sudutnya, peredupan latar, dan opasitas panel di kanan.',
    capSettings: 'Pengaturan punya satu halaman per kategori, plus kolom pencarian.',
    featuresTitle: 'Isinya',
    fgListen: 'Mendengarkan',
    fSearchT: 'Cari di YouTube',
    fSearchD: 'Cari lagu, channel, atau playlist, masing-masing di tab sendiri. Pencarian terakhir tinggal diklik lagi.',
    fLyricsT: 'Lirik tersinkron',
    fLyricsD: 'Baris yang sedang dinyanyikan selalu terlihat selama lagu diputar.',
    fAutoT: 'Putar otomatis dan crossfade',
    fAutoD: 'Kalau antrean habis, lagu yang mirip terus diputar. Crossfade menyambung lagu hingga 12 detik.',
    fResumeT: 'Lanjut dari terakhir kali',
    fResumeD: 'Buka lagi aplikasinya, antrean masih sama dan berhenti di detik yang sama.',
    fHideT: 'Sembunyikan lagu dan channel',
    fHideD: 'Jauhkan satu lagu, atau semua lagu dari satu channel, dari putar otomatis.',
    fgSound: 'Suara',
    fQualityT: 'Audio Opus, sekitar 140 kbps',
    fQualityD: 'Stream terbaik yang disediakan YouTube. Pilih Hemat data di Pengaturan kalau koneksimu lambat.',
    fFxT: 'Penyempurna Suara',
    fFxD: 'Preset, equalizer 6 band, efek spasial, penguat bass, perata volume, dan crossfeed headphone.',
    fSleepT: 'Timer tidur',
    fSleepD: 'Musik berhenti setelah sekian menit, atau di akhir lagu yang sedang diputar.',
    fgLibrary: 'Koleksimu',
    fHomeT: 'Beranda yang mengenal seleramu',
    fHomeD: 'Lagu yang baru diputar dan Mix harian yang disusun dari lagu yang sering kamu dengar.',
    fLikedT: 'Lagu yang Disukai',
    fLikedD: 'Tekan tombol hati di lagu mana pun untuk menyimpannya ke satu daftar.',
    fListsT: 'Playlist',
    fListsD: 'Seret lagu untuk mengatur urutannya, lalu beri tiap playlist gambar sampul dan deskripsi.',
    fOfflineT: 'Unduh untuk didengar offline',
    fOfflineD: 'Unduh lagu supaya bisa diputar tanpa internet, atau biarkan Lagu yang Disukai terunduh sendiri.',
    fStatsT: 'Statistik dengar',
    fStatsD: 'Lama mendengarkan, lagu dan artis teratas, serta hari beruntun, dari hari ini sampai sepanjang waktu.',
    fgImport: 'Bawa playlist kamu',
    fImpLinkT: 'Impor dari link',
    fImpLinkD: 'Tempel link playlist publik dari Spotify, Apple Music, Deezer, YouTube, atau YouTube Music. Setiap lagu dicocokkan di YouTube.',
    fImpTextT: 'Impor dari teks atau CSV',
    fImpTextD: 'Tempel daftar lagu, satu per baris, atau pilih file CSV atau TXT.',
    fFileT: 'File playlist',
    fFileD: 'Ekspor playlist ke sebuah file, lalu impor di PC lain.',
    fgDesktop: 'Di desktop',
    fMiniT: 'Pemutar mini',
    fMiniD: 'Perkecil Ambatune jadi jendela kecil yang tidak mengganggu.',
    fTrayT: 'System tray',
    fTrayD: 'Saat jendela ditutup, musik bisa tetap jalan dari tray, dan di sana Ambatune hanya memakai sekitar 10 MB memori.',
    fgYours: 'Sesuai selera',
    fThemeT: 'Tema dan warna aksen',
    fThemeD: 'Gelap, Hitam, atau Terang, dengan tujuh warna aksen atau warna pilihanmu sendiri.',
    fLookT: 'Sampai ke detailnya',
    fLookD: 'Font, ukuran teks, kerapatan, sudut, posisi sidebar, dan urutan bagian Beranda, masing-masing di halaman Pengaturannya sendiri.',
    fLangT: 'Bahasa Inggris dan Indonesia',
    fLangD: 'Ganti bahasa di Pengaturan.',
    fDiscordT: 'Status Discord',
    fDiscordD: 'Profil Discord kamu menampilkan lagu yang sedang diputar, dengan lencana Ambatune di sampulnya. Bisa dimatikan di Pengaturan.',
    fKeysT: 'Pintasan keyboard',
    fKeysD: '<kbd>Space</kbd> untuk putar dan jeda, <kbd>Ctrl</kbd>+panah untuk pindah lagu, <kbd>L</kbd> membuka lirik, dan <kbd>Ctrl</kbd>+<kbd>K</kbd> langsung ke pencarian.',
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
    linuxT: 'Di Linux (beta)',
    linuxLinks: 'AppImage: <a href="https://github.com/mohammadraflyy/ambatune/releases/download/v2.10.0-beta.1/Ambatune_2.10.0-beta.1_x86_64.AppImage">x86_64</a> atau <a href="https://github.com/mohammadraflyy/ambatune/releases/download/v2.10.0-beta.1/Ambatune_2.10.0-beta.1_aarch64.AppImage">ARM64</a>. Flatpak: <a href="https://github.com/mohammadraflyy/ambatune/releases/download/v2.10.0-beta.1/Ambatune_2.10.0-beta.1_x86_64.flatpak">x86_64</a> atau <a href="https://github.com/mohammadraflyy/ambatune/releases/download/v2.10.0-beta.1/Ambatune_2.10.0-beta.1_aarch64.flatpak">ARM64</a>.',
    linuxApp: 'AppImage: jadikan file-nya bisa dijalankan dengan <code>chmod +x</code>, lalu buka. Butuh distro keluaran 2022 atau lebih baru (Ubuntu 22.04, Debian 12, Fedora 36), dan bisa update sendiri.',
    linuxFlat: 'Flatpak: jalankan <code>flatpak install --user ./Ambatune_*.flatpak</code>. Aplikasi memberi tahu kalau ada versi baru; pasang dengan cara yang sama.',
    linuxKey: 'Sinkronisasi Google butuh keyring seperti GNOME Keyring atau KWallet. Fitur lain jalan tanpa itu.',
    faqTitle: 'Tanya jawab',
    q7: 'Saya masih pakai 0.4. Bagaimana cara dapat 2.0?',
    a7: 'Terima banner update di aplikasi. Ambatune mengunduh 2.0, memasangnya, lalu membuka ulang dirinya. Playlist, lagu yang disukai, riwayat, dan unduhanmu tetap ada, dan pengaturanmu ikut terbawa. Kalau mau kembali, pasang 0.4.1 dari <a href="https://github.com/mohammadraflyy/ambatune/releases/tag/v0.4.1">halaman rilis</a>.',
    q1: 'Apakah gratis?',
    a1: 'Ya. Tidak ada versi berbayar, langganan, atau iklan di aplikasinya. Kode sumbernya ada di GitHub.',
    q2: 'Perlu akun YouTube atau Google?',
    a2: 'Tidak. Masuk dengan Google tidak wajib. Lakukan hanya kalau kamu ingin koleksimu tersinkron antar-PC lewat Google Drive milikmu sendiri.',
    q6: 'Bisakah playlist Spotify saya dipindahkan?',
    a6: 'Bisa. Pilih Impor playlist lalu tempel link playlist-nya, atau ekspor playlist ke file CSV dan pilih file itu. Lewat link, mungkin hanya sekitar 100 lagu pertama yang terbaca, jadi pakai ekspor CSV untuk playlist yang panjang.',
    q3: 'Data saya disimpan di mana?',
    a3: 'Di PC kamu sendiri. Playlist, lagu yang disukai, riwayat dengar, unduhan, dan pengaturan tersimpan di <code>%APPDATA%\\app.tunebox.desktop</code>, folder yang sama dengan 0.4. Tidak ada akun Ambatune atau server cloud. Kalau kamu masuk dengan Google, salinan koleksimu juga disimpan di Google Drive milikmu sendiri.',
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

// News starts with the two latest posts; the button adds five at a time. Without JS all of them show.
const posts = [...document.querySelectorAll('.post')];
const more = document.getElementById('news-more');
let shown = 0;

function showPosts(n) {
  shown = Math.min(n, posts.length);
  posts.forEach((p, i) => { p.hidden = i >= shown; });
  more.hidden = shown === posts.length;
}

// A link to an older post opens the list down to it.
function openLinkedPost() {
  const i = posts.findIndex((p) => `#${p.id}` === location.hash);
  if (i < shown) return;
  showPosts(i + 1);
  posts[i].scrollIntoView();
}

more.addEventListener('click', () => {
  const first = posts[shown];
  showPosts(shown + 5);
  // Keyboard and screen reader users continue at the first new post, not at a button that moved or left.
  first.tabIndex = -1;
  first.focus({ preventScroll: true });
});
showPosts(2);
openLinkedPost();
window.addEventListener('hashchange', openLinkedPost);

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
