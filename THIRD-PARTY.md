# What is inside Alcova

Alcova itself is under the [GNU Affero General Public License, version 3 or later](LICENSE). The released programs also contain:

| | Licence | Source |
|---|---|---|
| ffmpeg-8.1.4 (built with its GPL parts) | GPL-3.0-or-later | https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz |
| x264 | GPL-2.0-or-later | https://code.videolan.org/videolan/x264 |
| dav1d | BSD-2-Clause | https://code.videolan.org/videolan/dav1d |
| zlib | Zlib | https://zlib.net |
| SQLite | Public domain | https://sqlite.org |
| libwebp | BSD-3-Clause | https://chromium.googlesource.com/webm/libwebp |
| Archivo, the font, also in the Android apps | [OFL-1.1](server/web/public/fonts/LICENSES.txt) | https://github.com/Omnibus-Type/Archivo |
| Scalar, the API explorer | MIT | https://github.com/scalar/scalar |
| Svelte | MIT | https://github.com/sveltejs/svelte |
| Rust libraries | MIT, Apache-2.0 and similar | listed in `Cargo.lock` |

`scripts/ffmpeg.sh` has the exact versions and settings, and builds the same again.

The prototype's `src/phash.rs` follows goimagehash (BSD-2-Clause) and nfnt/resize (ISC) closely, as its results have to be identical.
