# RustCode

<img src="assets/icon.png" width="128" alt="Ikon RustCode">

RustCode ialah editor kod desktop yang ringkas, bergaya VS Code, ditulis dalam Rust dengan [egui](https://github.com/emilk/egui). Ia projek berasingan, bukan produk Microsoft dan bukan salinan kod VS Code.

## Screenshot

*Diambil daripada binaan Linux; paparan Windows mungkin berbeza sedikit.*

![Editor dengan Explorer dan kod Rust](docs/editor.png)

![Panel Terminal](docs/terminal.png)

## Ciri-ciri

- **Explorer:** buka folder, cipta fail baharu, ikon ikut jenis fail dan Outline.
- **Editor:** tab, nombor baris, minimap, warna kod (HTML, CSS, JavaScript, JSON, Markdown dan bahasa lain).
- **Carian:** Find/Replace dalam fail, carian dalam semua fail, pergi ke fail atau baris.
- **Terminal:** PowerShell di Windows.
- **Source Control:** lihat perubahan, commit dan graph Git.
- **Command Palette** dan menu File, Edit, Selection, View, Go, Run, Terminal, Help.

## Belum disokong

Extension VS Code, debugger, chat AI (panel hanya rupa), autocomplete, semakan ralat, dan program terminal yang meminta input.

## Keperluan

- Windows 64-bit dengan sokongan OpenGL
- [Rust](https://rustup.rs) untuk membina daripada kod sumber
- Git (untuk Source Control), Python atau Node.js (untuk menjalankan fail berkaitan)

## Cara bina

    git clone https://github.com/zulhelmemdanishashraf7-max/RustCode.git
    cd RustCode
    cargo build --release

Hasilnya: `target\release\rustcode.exe`

Buka terus sesuatu folder atau fail:

    cargo run --release -- C:\laluan\folder

## Cara guna

1. Buka RustCode, kemudian **File > Open Folder**.
2. Klik fail dalam Explorer untuk membukanya.
3. Tekan `Ctrl+S` untuk simpan.
4. Tekan `F5` untuk jalankan fail (HTML dibuka dalam browser; fail Rust guna `cargo run`).

## Shortcut

| Shortcut | Fungsi |
|---|---|
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` | Fail baharu / buka / simpan |
| `Ctrl+W` | Tutup tab |
| `Ctrl+P` | Pergi ke fail |
| `Ctrl+Shift+P` | Command Palette |
| `Ctrl+F` / `Ctrl+H` | Find / Replace |
| `Ctrl+Shift+F` | Cari dalam semua fail |
| `Ctrl+G` | Pergi ke baris |
| `Ctrl+B` / `Ctrl+J` | Sidebar / Terminal |
| `Ctrl+Alt+B` | Panel Chat |
| `Ctrl+/` / `Shift+Alt+A` | Komen baris / komen blok |
| `Ctrl+Shift+B` | `cargo build` |

## Nota penting

- **Commit All** memasukkan semua perubahan, termasuk fail baharu. Semak senarai dahulu supaya password atau API key tidak ter-commit.
- Editor hanya membuka fail teks berformat UTF-8.
- `.exe` tidak ditandatangani, jadi Windows SmartScreen mungkin memberi amaran.

## Struktur projek

    src/main.rs   kod aplikasi
    assets/       ikon
    build.rs      memasukkan ikon ke dalam .exe
    Cargo.toml    dependency
