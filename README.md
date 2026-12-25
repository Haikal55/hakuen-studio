# Hakuen Studio

Hakuen Studio adalah aplikasi desktop text-to-speech lokal berbasis Rust. Aplikasi memakai model Kokoro dalam format ONNX untuk membuat suara, serta eSpeak NG untuk mengubah teks menjadi fonem.

Pemrosesan berjalan di komputer pengguna. Teks tidak perlu dikirim ke layanan TTS online.

## Fitur

- 54 pilihan voice Kokoro dalam 8 bahasa: English (US/UK), Japanese, Mandarin, Spanish, French, Hindi, Italian, dan Portuguese Brasil.
- Pengaturan kecepatan suara dari 0,7× hingga 1,4× dan jeda antar kalimat.
- Jeda berbeda untuk koma, titik koma, titik dua, titik, tanda tanya, dan tanda seru; tanda baca ikut diteruskan sebagai petunjuk prosodi ke model.
- Pemisahan teks per kalimat dan baris baru untuk pemrosesan bertahap.
- Ekspor audio WAV mono, 24 kHz, PCM 16-bit.
- Pemutar audio, riwayat hasil, serta pilihan folder dan nama file keluaran.
- Tema, aksen warna, gaya ikon, dan pengaturan editor.
- Pemeriksaan model, voice embedding, ONNX Runtime, dan eSpeak NG di halaman Engine.

## Kecepatan dan efisiensi

Hakuen Studio menjalankan inferensi ONNX secara lokal dengan konfigurasi 4 thread intra-op. Proses render berada di thread terpisah, jadi jendela aplikasi tetap bisa digunakan saat audio dibuat. Environment ONNX dipakai kembali antar-render, sementara sesi model dibuat untuk setiap pekerjaan render.

Waktu render tidak sama pada setiap komputer. Hasilnya dipengaruhi oleh prosesor, ukuran teks, jumlah kalimat, panjang audio, dan waktu yang diperlukan untuk memuat model. Karena belum ada benchmark terukur pada banyak perangkat, proyek ini tidak mengklaim angka seperti “sekian kali lebih cepat” atau selalu lebih cepat daripada layanan lain.

| Cara kerja | Kelebihan | Hal yang memengaruhi waktu |
| --- | --- | --- |
| Hakuen Studio dengan Kokoro lokal | Teks diproses di komputer dan tidak memerlukan koneksi untuk setiap render. | Performa CPU, pemuatan model, panjang teks, dan jumlah segmen. |
| eSpeak NG langsung | Ringan untuk penggunaan dasar dan fonemisasi. | Menghasilkan suara dengan engine eSpeak, bukan model suara Kokoro. |
| TTS online | Layanan dapat memakai server jarak jauh untuk inferensi. | Koneksi internet, antrean layanan, dan batas penggunaan penyedia. |

> Pengaturan 0,7×–1,4× mengubah laju bicara hasil audio; itu bukan ukuran kecepatan proses render.

Untuk membandingkan perangkat secara adil, gunakan teks, voice, dan pengaturan yang sama. Catat waktu render dan durasi audio yang ditampilkan aplikasi. Rasio waktu render terhadap durasi audio di bawah 1 berarti render selesai lebih cepat daripada durasi audionya.

## Berkas runtime

Hakuen Studio membutuhkan berkas berikut untuk membuat audio:

- `kokoro-v1.0.onnx` — model Kokoro.
- `voices-v1.0.bin` — arsip voice embedding.
- `onnxruntime.dll` dan `onnxruntime_providers_shared.dll` — letakkan di folder yang sama dengan executable.
- `runtime/espeak-ng/espeak-ng.dll` dan folder `runtime/espeak-ng/espeak-ng-data` — runtime fonemisasi di Windows.

Model dan voice embedding tidak disertakan dalam repository. Pilih lokasinya dari halaman Engine jika tidak berada di folder kerja aplikasi. Aplikasi menyimpan pengaturan lokal ke `hakuen_settings.cfg` di samping executable.

Secara default, file WAV disimpan ke `Documents/hakuen-studio`. Folder dibuat otomatis saat render pertama. Folder keluaran yang sudah dipilih secara manual tetap digunakan.

Tema baru memakai aksen biru. Pilihan tema yang sudah tersimpan tetap dipertahankan saat aplikasi diperbarui.

## Menjalankan aplikasi

Jalankan `hakuen-studio.exe` dari folder rilis yang berisi DLL ONNX dan folder `runtime`.

Setelah dibuka, pastikan model ONNX dan file voice embedding ditemukan pada halaman Engine. Pilih voice, masukkan teks, lalu tekan **Generate Audio**. File WAV disimpan ke folder keluaran yang dipilih.

## Build Windows dari WSL

Siapkan Rust target Windows GNU dan toolchain MinGW-w64, termasuk `x86_64-w64-mingw32-windres` yang digunakan untuk menanam ikon aplikasi. Setelah itu jalankan:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Executable dibuat di:

```text
target/x86_64-pc-windows-gnu/release/hakuen-studio.exe
```

Build hanya menghasilkan executable. Salin DLL ONNX dan folder `runtime` ke folder rilis agar fitur render tersedia.

## Membuat installer Windows

Skrip Inno Setup ada di `installer/HakuenStudio.iss`. Setelah Inno Setup terpasang dan build Windows serta runtime tersedia, jalankan dari PowerShell di folder proyek:

```powershell
ISCC.exe installer\HakuenStudio.iss
```

Installer dibuat di `dist/HakuenStudio-Setup-0.1.0-x64.exe`. Installer memasang aplikasi untuk pengguna saat ini, membuat shortcut Start Menu, dan menawarkan shortcut Desktop. Model ONNX dan voice embedding tidak disertakan.

## Teknologi

- Rust
- eframe dan egui untuk antarmuka
- ONNX Runtime melalui crate `ort`
- eSpeak NG untuk fonemisasi
- Hound dan Rodio untuk WAV dan pemutaran audio
