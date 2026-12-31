# Peeky Design

Island ringkas di tepi layar Windows. Arah visualnya terinspirasi aplikasi notch seperti NotchNook. Semua nilai di bawah adalah usulan untuk Peeky, bukan spesifikasi NotchNook.

## Prinsip
1. Menyatu dengan tepi layar, seperti bagian dari perangkat.
2. Isi lebih utama daripada form. Input baru muncul saat diminta.
3. Satu warna aksen, hanya untuk aksi dan status aktif.
4. Gerakan hanya menjawab aksi pengguna atau menandai alarm.

## Warna
| Token | Nilai | Pemakaian |
|---|---|---|
| `--bg` | `#000000` | Badan island |
| `--surface` | `#161618` | Input, blok, baris hover |
| `--surface-active` | `#242427` | Baris atau tab terpilih |
| `--text` | `#F5F5F7` | Teks utama |
| `--text-muted` | `#98989F` | Jam, keterangan, placeholder |
| `--accent` | `#8B7CFF` | Tombol utama, fokus |
| `--on-accent` | `#000000` | Teks di atas aksen |
| `--danger` | `#FF6B6B` | Overdue, hapus |

Tanpa gradien. Glow tipis mengikuti aksen, bisa dimatikan dari submenu tray `Glow` (Off / 3 / 6 / 9 px, default 6). Saat alarm berbunyi: denyut border aksen tipis.

## Tipografi
Font: `"Segoe UI Variable", "Segoe UI", sans-serif`. Angka jam memakai `font-variant-numeric: tabular-nums`.

| Peran | Ukuran / tinggi baris | Berat |
|---|---|---|
| Judul, jam | 16 / 22 | 600 |
| Isi | 13 / 18 | 400 |
| Keterangan | 11 / 14 | 400 |

## Jarak dan bentuk
- Skala jarak: 4, 8, 12, 16, 24 px.
- Radius: kartu 24, blok 12, tombol kecil 8.
- Sudut yang menempel ke tepi layar selalu 0. Contoh posisi atas: `border-radius: 0 0 24px 24px`.
- Tanpa garis pembatas. Pisahkan dengan jarak atau `--surface`.

## Ukuran island
| Keadaan | Ukuran |
|---|---|
| Ringkas, atas/bawah | 200 × 32 px |
| Ringkas, kiri/kanan | 32 × 120 px |
| Terbuka | lebar 420 px, tinggi mengikuti isi, maksimal 360 px |

## Layout kartu terbuka
```
┌──────────────────────────────────────┐
│ [Alarm][To-do][Clip][Notes]   [+][⚙] │
│                                      │
│  Kirim laporan                 17.00 │
│  Bimbingan skripsi      Besok, 09.00 │
│  Beli kabel                          │
└──────────────────────────────────────┘
```
- Padding 16 px, rata kiri.
- Daftar di-scroll, tanpa pager.
- Mode jam diatur lewat ⚙, bukan sebagai tab.

## Komponen
**Tab mode.** Ikon 16 px di area klik 32 × 32. Aktif: latar `--surface-active`. Setiap ikon punya tooltip.

**Baris daftar.** Tinggi 36 px, padding 8 px. Judul di kiri (dipotong dengan elipsis), waktu di kanan dengan `--text-muted`. Overdue: waktu memakai `--danger` dan diberi teks "Lewat".

**Input.** Tinggi 32 px, latar `--surface`. Fokus: outline 2 px `--accent`. Preview waktu muncul di bawahnya, misalnya "Besok, 17.00".

**Tombol.** Utama: latar `--accent`, teks `--on-accent`. Sekunder: latar `--surface`. Hapus: teks `--danger`.

**Alarm berbunyi.** Kartu melebar berisi jam besar, nama alarm, lalu tombol "Done" dan "Snooze 5 min".

**Kosong.** Satu kalimat ajakan, misalnya "Belum ada tugas. Tekan + untuk menambah."

## Gerak
| Aksi | Durasi | Easing |
|---|---|---|
| Buka | 280 ms | `cubic-bezier(0.32, 0.72, 0, 1)` |
| Tutup | 200 ms | sama |
| Hover dan tab | 120 ms | `ease-out` |

Jeda sebelum membuka 200 ms. Isi memudar masuk setelah bentuk mulai melebar. Hormati `prefers-reduced-motion`.

## Aksesibilitas
- Semua aksi bisa dijalankan dengan keyboard, fokus terlihat.
- `Esc` menutup kartu.
- Status tidak disampaikan lewat warna saja.

## Panduan penerapan

Contoh di sini mengasumsikan UI Peeky memakai HTML/CSS (misalnya Electron atau Tauri). Kalau tidak, nilainya tetap dipakai, hanya sintaksnya yang disesuaikan.

### Urutan pengerjaan
1. **Figma.** Buat variables warna dan jarak, lalu desain tiga layar: pil ringkas, kartu To-do, dan alarm berbunyi.
2. **Token.** Masukkan token ke satu file CSS, lalu ganti semua warna dan ukuran yang ditulis langsung.
3. **Bentuk island.** Atur radius untuk posisi atas, bawah, kiri, dan kanan.
4. **Komponen.** Kerjakan tab, baris daftar, input, lalu tombol.
5. **Layout.** Sembunyikan form di balik **+**, ganti pager dengan scroll, pindahkan Clock ke ⚙.
6. **Gerak.** Tambahkan animasi paling akhir.

### Token siap pakai
```css
:root {
  --bg: #000000;
  --surface: #161618;
  --surface-active: #242427;
  --text: #F5F5F7;
  --text-muted: #98989F;
  --accent: #8B7CFF;
  --on-accent: #000000;
  --danger: #FF6B6B;

  --space-1: 4px;
  --space-2: 8px;
  --space-3: 12px;
  --space-4: 16px;
  --space-6: 24px;

  --radius-sm: 8px;
  --radius-md: 12px;
  --radius-lg: 24px;

  --ease: cubic-bezier(0.32, 0.72, 0, 1);
}

[data-edge="top"]    { border-radius: 0 0 var(--radius-lg) var(--radius-lg); }
[data-edge="bottom"] { border-radius: var(--radius-lg) var(--radius-lg) 0 0; }
[data-edge="left"]   { border-radius: 0 var(--radius-lg) var(--radius-lg) 0; }
[data-edge="right"]  { border-radius: var(--radius-lg) 0 0 var(--radius-lg); }
```

### Cek sebelum dianggap selesai
- [ ] Rapi di keempat tepi layar
- [ ] Rapi di skala Windows 100%, 125%, dan 150%
- [ ] Judul panjang terpotong dengan elipsis
- [ ] Daftar kosong dan daftar berisi 20 item sama-sama enak dilihat
- [ ] Bisa dipakai penuh dengan keyboard
- [ ] Kartu tidak menutup saat sedang mengetik
