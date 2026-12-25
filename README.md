<a id="top"></a>

<p align="center">
  <img src="assets/readme-hero.svg" alt="Hakuen Studio — Local Kokoro ONNX Text-to-Speech" width="100%" />
</p>

<p align="center">
  <a href="#fitur">Fitur</a> &nbsp;&middot;&nbsp;
  <a href="#alur-kerja">Alur Kerja</a> &nbsp;&middot;&nbsp;
  <a href="#kecepatan-dan-efisiensi">Performa</a> &nbsp;&middot;&nbsp;
  <a href="#unduh-model">Model</a> &nbsp;&middot;&nbsp;
  <a href="#berkas-runtime">Runtime</a> &nbsp;&middot;&nbsp;
  <a href="#menjalankan-aplikasi">Menjalankan</a> &nbsp;&middot;&nbsp;
  <a href="#build-windows-dari-wsl">Build</a> &nbsp;&middot;&nbsp;
  <a href="#membuat-installer-windows">Installer</a> &nbsp;&middot;&nbsp;
  <a href="#teknologi">Teknologi</a>
</p>

---

Hakuen Studio adalah aplikasi desktop text-to-speech lokal berbasis Rust. Aplikasi memakai model Kokoro dalam format ONNX untuk membuat suara, serta eSpeak NG untuk mengubah teks menjadi fonem.

Pemrosesan berjalan di komputer pengguna. Teks tidak perlu dikirim ke layanan TTS online.

<a id="fitur"></a>

## Fitur

| Area | Ringkasan |
| --- | --- |
| Voice Library | 54 pilihan voice Kokoro dalam 8 kelompok bahasa |
| Prosodi & Tempo | Laju bicara `0,7×` hingga `1,4×`, jeda antar kalimat, dan jeda berbeda per tanda baca |
| Segmentasi | Pemisahan teks per kalimat dan baris baru untuk pemrosesan bertahap |
| Ekspor Audio | WAV mono, 24 kHz, PCM 16-bit |
| Player & Riwayat | Pemutar audio lokal, riwayat hasil, serta pilihan folder dan nama file keluaran |
| Tampilan | Tema, aksen warna, gaya ikon, dan pengaturan editor |
| Diagnostik Engine | Pemeriksaan model, voice embedding, ONNX Runtime, dan eSpeak NG di halaman Engine |

<details>
<summary><strong>Daftar 8 kelompok bahasa dan perilaku tanda baca</strong></summary>

- **Bahasa (54 voice Kokoro):** English (US/UK), Japanese, Mandarin, Spanish, French, Hindi, Italian, dan Portuguese Brasil.
- **Tanda baca:** jeda berbeda diterapkan untuk koma (`,`), titik koma (`;`), titik dua (`:`), titik (`.`), tanda tanya (`?`), dan tanda seru (`!`); tanda baca ikut diteruskan sebagai petunjuk prosodi ke model.

</details>

<a id="alur-kerja"></a>

## Alur Kerja

<p align="center">
  <img src="assets/readme-pipeline.svg" alt="Alur pemrosesan lokal Hakuen Studio" width="100%" />
</p>

<a id="kecepatan-dan-efisiensi"></a>

## Kecepatan dan efisiensi

Hakuen Studio menjalankan inferensi ONNX secara lokal dengan konfigurasi **4 thread intra-op**. Proses render berada di thread terpisah, jadi jendela aplikasi tetap bisa digunakan saat audio dibuat. Environment ONNX dipakai kembali antar-render, sementara sesi model dibuat untuk setiap pekerjaan render.

Waktu render tidak sama pada setiap komputer. Hasilnya dipengaruhi oleh prosesor, ukuran teks, jumlah kalimat, panjang audio, dan waktu yang diperlukan untuk memuat model. Karena belum ada benchmark terukur pada banyak perangkat, proyek ini tidak mengklaim angka seperti "sekian kali lebih cepat" atau selalu lebih cepat daripada layanan lain.

> [!NOTE]
> Pengaturan `0,7×`–`1,4×` mengubah laju bicara hasil audio; itu bukan ukuran kecepatan proses render.

<details open>
<summary><strong>Perbandingan cara kerja</strong></summary>

| Cara kerja | Kelebihan | Hal yang memengaruhi waktu |
| --- | --- | --- |
| Hakuen Studio dengan Kokoro lokal | Teks diproses di komputer dan tidak memerlukan koneksi untuk setiap render. | Performa CPU, pemuatan model, panjang teks, dan jumlah segmen. |
| eSpeak NG langsung | Ringan untuk penggunaan dasar dan fonemisasi. | Menghasilkan suara dengan engine eSpeak, bukan model suara Kokoro. |
| TTS online | Layanan dapat memakai server jarak jauh untuk inferensi. | Koneksi internet, antrean layanan, dan batas penggunaan penyedia. |

</details>

<details>
<summary><strong>Cara mengukur rasio render secara adil</strong></summary>

Gunakan teks, voice, dan pengaturan yang sama di setiap pengujian. Catat waktu render dan durasi audio yang ditampilkan aplikasi:

```text
rasio = waktu_render / durasi_audio
```

Rasio di bawah `1.0` berarti render selesai lebih cepat daripada durasi audionya.

</details>

<a id="unduh-model"></a>

## Unduh Model & Voice

<p align="center">
  <a href="https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.onnx"><img src="assets/dl-kokoro-model.svg" alt="Unduh kokoro-v1.0.onnx" width="49%" /></a>
  <a href="https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/voices-v1.0.bin"><img src="assets/dl-kokoro-voices.svg" alt="Unduh voices-v1.0.bin" width="49%" /></a>
</p>

<p align="center">
  <a href="https://huggingface.co/hexgrad/Kokoro-82M"><img src="assets/dl-hf-repo.svg" alt="Buka hexgrad/Kokoro-82M di Hugging Face" width="99%" /></a>
</p>

<details>
<summary><strong>Tautan teks langsung dan catatan sumber</strong></summary>

| Berkas / Repositori | Sumber | Tautan |
| --- | --- | --- |
| `kokoro-v1.0.onnx` | GitHub Releases (`thewh1teagle/kokoro-onnx`) | https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.onnx |
| `voices-v1.0.bin` | GitHub Releases (`thewh1teagle/kokoro-onnx`) | https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/voices-v1.0.bin |
| Halaman rilis `model-files-v1.0` | GitHub Releases (`thewh1teagle/kokoro-onnx`) | https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0 |
| `hexgrad/Kokoro-82M` | Hugging Face (model PyTorch asal) | https://huggingface.co/hexgrad/Kokoro-82M |
| `onnx-community/Kokoro-82M-v1.0-ONNX` | Hugging Face (format terpisah untuk Transformers.js, bukan `voices-v1.0.bin`) | https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX |

Setelah kedua berkas diunduh, buka halaman **Engine** di Hakuen Studio lalu pilih lokasi `kokoro-v1.0.onnx` dan `voices-v1.0.bin`.

</details>

<a id="berkas-runtime"></a>

## Berkas runtime

<p align="center">
  <img src="assets/readme-runtime.svg" alt="Struktur berkas runtime Hakuen Studio" width="100%" />
</p>

<details>
<summary><strong>Rincian fungsi tiap berkas</strong></summary>

| Berkas / Folder | Lokasi | Peran |
| --- | --- | --- |
| `hakuen-studio.exe` | `<folder-rilis>/` | Executable aplikasi |
| `hakuen_settings.cfg` | `<folder-rilis>/` | Pengaturan lokal di samping executable |
| `onnxruntime.dll` | `<folder-rilis>/` | Library inti ONNX Runtime |
| `onnxruntime_providers_shared.dll` | `<folder-rilis>/` | Shared provider DLL ONNX Runtime |
| `runtime/espeak-ng/espeak-ng.dll` | `<folder-rilis>/` | Runtime fonemisasi Windows |
| `runtime/espeak-ng/espeak-ng-data/` | `<folder-rilis>/` | Data bahasa eSpeak NG |
| `kokoro-v1.0.onnx` | `<lokasi-model>/` | Model Kokoro (tidak disertakan di repository) |
| `voices-v1.0.bin` | `<lokasi-model>/` | Arsip voice embedding (tidak disertakan di repository) |

</details>

- Pilih lokasi model dari halaman **Engine** jika tidak berada di folder kerja aplikasi.
- Secara default, file WAV disimpan ke `Documents/hakuen-studio`. Folder dibuat otomatis saat render pertama. Folder keluaran yang sudah dipilih secara manual tetap digunakan.
- Tema baru memakai aksen biru. Pilihan tema yang sudah tersimpan tetap dipertahankan saat aplikasi diperbarui.

<a id="menjalankan-aplikasi"></a>

## Menjalankan aplikasi

1. Jalankan `hakuen-studio.exe` dari folder rilis yang berisi DLL ONNX dan folder `runtime`.
2. Pastikan `kokoro-v1.0.onnx` dan `voices-v1.0.bin` terdeteksi di halaman **Engine**.
3. Pilih voice, masukkan teks, lalu tekan **Generate Audio**.
4. File WAV tersimpan ke folder keluaran yang dipilih.

<a id="build-windows-dari-wsl"></a>

## Build Windows dari WSL

<details>
<summary><strong>Tampilkan instruksi build (x86_64-pc-windows-gnu)</strong></summary>

Siapkan Rust target Windows GNU dan toolchain MinGW-w64, termasuk `x86_64-w64-mingw32-windres` yang digunakan untuk menanam ikon aplikasi. Setelah itu jalankan:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Executable dibuat di:

```text
target/x86_64-pc-windows-gnu/release/hakuen-studio.exe
```

> [!IMPORTANT]
> Build hanya menghasilkan executable. Salin DLL ONNX dan folder `runtime` ke folder rilis agar fitur render tersedia.

</details>

<a id="membuat-installer-windows"></a>

## Membuat installer Windows

<details>
<summary><strong>Tampilkan instruksi Inno Setup</strong></summary>

Skrip Inno Setup ada di `installer/HakuenStudio.iss`. Setelah Inno Setup terpasang dan build Windows serta runtime tersedia, jalankan dari PowerShell di folder proyek:

```powershell
ISCC.exe installer\HakuenStudio.iss
```

Installer dibuat di `dist/HakuenStudio-Setup-0.1.0-x64.exe`. Installer memasang aplikasi untuk pengguna saat ini, membuat shortcut Start Menu, dan menawarkan shortcut Desktop. Model ONNX dan voice embedding tidak disertakan.

</details>

<a id="teknologi"></a>

## Teknologi

| Komponen | Fungsi |
| --- | --- |
| Rust | Bahasa utama dan runtime aplikasi |
| `eframe` & `egui` | Antarmuka desktop |
| `ort` (ONNX Runtime) | Inferensi model Kokoro ONNX lokal |
| eSpeak NG | Fonemisasi teks |
| `hound` & `rodio` | Penulisan WAV dan pemutaran audio |

---

<p align="right"><a href="#top">Kembali ke atas &uarr;</a></p>
