# RENCANA — slime-rpg (remake Slime Origin Remastered buat Starling)

Proyek: `/root/slime-rpg` di Zennith. Mod id: `slime_rpg`. Target: Starling 0.9.1 (Sunrise build `94256510`).

## 1. Mod aslinya

- **Slime Origin Remastered** (Modrinth, slug `slimeorigin`) — MIT, Fabric, MC 1.19–1.20.1, 38.811 download.
- Remaster dari Slime Origin (totalelipse) buat mod Origins. Di Java butuh FabricAPI + Pehkui + Origins.
- Ras: **Slimecician**. Powers (8):
  1. Lompat lebih tinggi (Improved Jump Height)
  2. Luncur ke udara (Launch yourself into the air)
  3. Tanpa fall damage (No Fall Damage)
  4. Summon Slime
  5. Mengecil jadi setengah ukuran (+ setengah max health) **ganti mati**
  6. Mantul di semua blok seperti slime block
  7. Terbakar di biome panas (suhu ≥ 1.0)
  8. Kecepatan gerak berkurang
- Lisensi **MIT**: boleh di-remake dan asetnya boleh dipakai, dengan syarat cantumkan copyright/atribusi ke pembuat asli (Slime Origin oleh totalelipse + Slime Origin Remastered).
- Aturan proyek ini: **jangan download jar mod aslinya, jangan decompile, jangan salin kode Java-nya.** Rewrite Rust dari nol berdasarkan deskripsi fitur di atas.

## 2. Yang sudah beres (Fase 0)

- Toolchain Zennith: Rust 1.100.1, `cargo-sunrise-mod` commit `94256510` (native-contract 2).
- Scaffold content mod: `/root/slime-rpg`, mod id `slime_rpg`.
- `cargo sunrise-mod check` PASS ("the package rules hold").
- `cargo sunrise-mod build` PASS → `target/sunrise-mod/slime_rpg.smod` (2.352 byte; masih berisi contoh Glowing Amethyst dari template).
- SDK terverifikasi: **754 hooks** di `sunrise-mod-vocab`; hook yang dibutuhkan sudah dicek ada (lihat §3).

## 3. Pemetaan fitur → API Sunrise (terverifikasi dari SDK 9425651)

| Fitur asli | Hook / API Sunrise | Status |
|---|---|---|
| Pilih ras saat join | `player_logged_in` (server, sekali per join) | Bisa — hook ada, TAPI hanya untuk network players (lihat §8 bug single-player). Fallback: `player_tick_post` + `entity_tick_post` (bootstrap saat pertama kali pemain terlihat di tick server) — diperbaiki di v0.1.1 |
| Ukuran lebih kecil | `entity_size` v2 (collect; ubah width/height/eye height, fire tiap tick buat player) | Bisa — diimplementasi Fase 2 (×0.5, ×0.25 saat mengecil) |
| Max health setengah (saat mengecil) | Attribute modifier (`item_attribute_modifier` / atribut `minecraft:scale` & max health) | Bisa — `living_add_attribute_modifier` permanen di `minecraft:max_health` (Fase 2 & 4) |
| Tanpa fall damage | `living_fall` (cancel; ubah distance & damage multiplier) | Bisa — diimplementasi Fase 3 (`Flow::Cancel`) |
| Lompat lebih tinggi | `living_jump_power` (`living_jump` sendiri listen-only, velocity read-only) | Bisa via `living_jump_power` ×1.5 (Fase 3) |
| Luncur ke udara | `player_velocity` / jump power | Bisa — `player_velocity` ternyata listen-only; diimplementasi sebagai double-jump lewat `entity_set_velocity` di `entity_tick_post` (Fase 4) |
| Gerak lebih lambat | `movement_input` / `entity_move` / `player_move` | Bisa — `living_speed` ×0.8 (Fase 5) |
| Mantul di semua blok | `bounce_restitution` — **block-scoped** (nempel ke state blok, bukan ke player) | Bisa — pendekatan tick: lacak vy + on_ground di `entity_tick_post`, pantul 55% (maks 1.2) saat mendarat dari jatuh kencang (Fase 5) |
| Mengecil ganti mati | `living_death` (server, **cancellable**: cancel + heal biar tetap hidup) | Bisa — diimplementasi Fase 4 (cancel + heal 5 + modifier `slime_rpg:shrunk`) |
| Terbakar di biome panas | `entity_tick_pre`/`entity_tick_post` + baca suhu biome | Bisa — `level_biome_at` + `level_biome_properties`, suhu ≥1.0 → terbakar 40 tick (Fase 5) |
| Summon slime | Spawn entity via host API | Bisa — `LevelRef::spawn_mob` + NBT Size 1, dipicu `/slime summon` (Fase 5) |

## 8. Tes di Starling 0.9.1 (bagian user, belum dites)

Mod ini baru lolos `check`/`build` + unit test di server — belum pernah jalan di game. Yang perlu dites di HP:

1. Copy `slime_rpg.smod` ke `sunrise-mods/`, aktifkan `mod.slime_rpg:true` di `sunrise-mods.txt`, Compile native di Options > Mods.
2. Join world: sapaan "Kamu adalah Slime" muncul; pemain terlihat setengah ukuran (cek dari sudut pandang orang ketiga / teman).
3. Max HP jadi 10 hati (bukan 20).
4. Lompat lebih tinggi dari biasa; lompat kedua di udara meluncurkan ke atas.
5. Jatuh dari tinggi: tidak kena damage; mendarat dari jatuh kencang memantul.
6. `/slime` dan `/slime summon` (slime kecil muncul, cooldown 30 detik).
7. Masuk biome panas (gurun): pemain terbakar.
8. Mati saat HP habis: mengecil (ukuran seperempat, 5 HP) dan tetap hidup; mati lagi saat sudah mengecil = mati beneran; join ulang = kembali ke bentuk Slime biasa.
9. Craft Slime Core dari 4 slime ball; cek creative tab "Slime" + ikon mod di Mods screen.

Catatan desain: bentuk mengecil bertahan sampai join ulang (belum ada cara tumbuh kembali di dalam game). `living_is_jumping` (deteksi lompat kedua) dan ukuran di sisi client perlu verifikasi visual di HP — kalau double-jump tidak terpicu, kemungkinan deteksi input lompat di server tidak terbaca.

## 8b. BUG: ras tidak nempel di single-player (laporan user 2026-12-09, diperbaiki di v0.1.1)

Bukti tes Starling 0.9.1 di HP: (1) TIDAK ada sapaan saat join, (2) native SUDAH di-compile, (3) mod SUDAH aktif, (4) health bar masih 10 hati (harusnya 5).

Root cause (terverifikasi dari SDK, bukan tebakan): `player_logged_in` hanya fire untuk **network players** — catatan SDK (`sunrise-mod-vocab/src/hooks/notes.rs`): login/logout "come in pairs for network players". Local player di single-player tidak pernah melewati login jaringan, jadi hook itu tidak pernah fire buat dia; marker ras tidak pernah dipasang dan semua efek mati. `entity_tick_post` juga tidak bisa jadi penyelamat sendirian: kode lama nge-skip entity yang belum terdaftar sebagai Slime.

Perbaikan (v0.1.1):
- `player_tick_post` (server): tiap tick, pemain yang belum terdaftar di-bootstrap — pasang marker max-health permanen, reset mengecil, daftarkan, kirim sapaan. Hook ini fire tiap tick untuk tiap pemain di server, termasuk local player di integrated server, dengan state pemain acting. Idempotent: sekali terdaftar, tick berikutnya dilewati, jadi sapaan tidak spam.
- `entity_tick_post` (server): bootstrap yang sama buat entity pemain yang belum terdaftar — jaring pengaman kedua.
- `entity_size`: hasil cek marker yang negatif sekarang kedaluwarsa setelah 5 detik lalu dicek ulang. Sebelumnya hasil negatif di-cache selamanya per sesi — kalau client sempat mengecek sebelum sinkronisasi atribut dari server sampai, ukuran pemain selamanya tidak mengecil di sisi client.
- `player_logged_in` tetap dipakai buat multiplayer/server (network players).

Verifikasi baru di HP (v0.1.1): join world → sapaan "Selamat datang, <nama>! Kamu adalah Slime (Slimecician)." muncul di chat; health bar jadi 5 hati; pemain terlihat setengah ukuran (orang ketiga). Kalau sapaan muncul tapi HP tetap 10 hati, berarti `tell` jalan tapi modifier gagal — laporkan. Kalau sapaan tidak muncul sama sekali, berarti kedua hook tick juga tidak melihat local player — laporkan.

## 4. Fase implementasi

- **Fase 1 — Native.** Convert scaffold content → native: tambah tabel `[native]` (`game = "26.3"`, `sunrise = "94256510..."`), `Cargo.toml`, `src/lib.rs` dari template native; hapus contoh Glowing Amethyst. Pilih ras: saat join, mod mencatat player sebagai Slime (chat/command), simpan pilihan per player, sapa player. Build + install di Starling, tes jalan.
- **Fase 2 — Ukuran.** `entity_size` → setengah ukuran saat ras Slime aktif (termasuk eye height). Max health setengah (mekanisme atribut — verifikasi dulu).
- **Fase 3 — Kemampuan dasar (v1).** `living_fall` (tanpa fall damage) + `living_jump_power` (lompat lebih tinggi). Fase 1–3 = **scope v1**.
- **Fase 4 — Mengecil ganti mati.** `living_death` cancel + heal + set state mengecil. Luncur ke udara (cek `player_velocity`).
- **Fase 5 — Sisa.** Bounce (verifikasi §3), biome panas (verifikasi), summon slime (verifikasi spawn API), gerak lambat.
- **Fase 6 — Polish.** Konten (misal item Slime Core), `lang`, ikon mod, README + file LICENSE MIT + atribusi pembuat asli, tes di Starling 0.9.1 (copy `.smod` ke `sunrise-mods/`, aktifkan di `sunrise-mods.txt`, Compile native di dalam game).

## 5. Scope v1 (yang dikerjakan dulu)

Pilih ras Slime saat join + ukuran player lebih kecil + kemampuan dasar slime (tanpa fall damage, lompat lebih tinggi). Sisanya fase berikutnya.

## 6. Catatan penting

- Mod native di-pin ke build Sunrise `94256510` (sama dengan Starling 0.9.1). Kalau Starling update, pin ulang (`cargo sunrise-mod pin`) + build ulang.
- File `.smod` native di-compile Starling di HP pas install (Compile di Options > Mods).
- Bot di Zennith sedang dimatikan (wabot, akane, free-pi, opencode, bittime-scalp) — jangan dinyalakan; restart menunggu perintah user.
- Jangan download file game Mojang; `cargo sunrise-mod run` butuh resources game (sunrise-prepare + Java 25+).

## 7. Progress autopilot (2026-12-09)

- **Fase 1 — SELESAI.** Convert ke native (`[native]` game 26.3 + sunrise 94256510, `Cargo.toml`, `src/lib.rs`), contoh Glowing Amethyst dihapus, hook `player_logged_in` (daftar pemain sebagai Slime + sapa) + `player_logged_out` (cleanup). `cargo test` 2/2, `check` PASS, `build` PASS → `slime_rpg.smod` 7.082 byte. Warning: `is_slime` belum dipakai (dipakai mulai Fase 2).
- **Fase 2 — SELESAI.** Ukuran + max health: `entity_size` (Slime ×0.5, mengecil ×0.25, semua komponen termasuk tinggi mata), modifier permanen `slime_rpg:slime` di `minecraft:max_health` (AddMultipliedTotal −0.5 → max HP 10, tersimpan bersama pemain, jadi penanda ras yang dibaca client juga — client tidak melihat `player_logged_in`, jadi `entity_size` cek marker lewat `Host` sekali per entity, hasilnya di-cache). `cargo test` 4/4, `check` PASS, `build` PASS → `slime_rpg.smod` 9.189 byte.
- **Fase 3 — SELESAI (v1 lengkap).** Kemampuan dasar: `living_fall` (pemain Slime tidak kena fall damage — `Flow::Cancel`) + `living_jump_power` (power lompat ×1.5). `cargo test` 5/5, `check` PASS, `build` PASS → `slime_rpg.smod` 10.028 byte.
- **Fase 4 — SELESAI.** Mengecil ganti mati + luncur: `living_death` (Slime yang belum mengecil tidak mati — batalkan kematian, heal ke 5, modifier permanen `slime_rpg:shrunk` di max health → max HP 5, ukuran jadi ×0.25; kalau sudah mengecil, mati beneran; join ulang mengembalikan bentuk Slime biasa) + `entity_tick_post` (lompat kedua di udara meluncurkan pemain ke atas vy=1.0, sekali sampai menyentuh tanah — hook `player_velocity` ternyata listen-only, jadi luncuran dilakukan lewat `entity_set_velocity` di tick hook). `cargo test` 6/6, `check` PASS, `build` PASS → `slime_rpg.smod` 12.009 byte.
- **Fase 5 — SELESAI (8 power lengkap).** Sisa power: `living_speed` (gerak 20% lebih lambat) + mantul di `entity_tick_post` (mendarat setelah jatuh kencang vy<−0.8 → pantul ke atas 55% kecepatan jatuh, maks 1.2 — `bounce_restitution` ternyata block-scoped, jadi pantulan diimplementasi lewat pelacakan kecepatan/tanah per tick + `entity_set_velocity`) + biome panas di `entity_tick_post` (cek tiap 20 tick: `level_biome_at` + `level_biome_properties`, suhu ≥1.0 → terbakar 40 tick) + summon slime (`/slime summon` via `player_command`, cooldown 30 detik, `LevelRef::spawn_mob` + NBT Size 1 — spawn API terkonfirmasi ada; `/slime` info juga tersedia). `cargo test` 10/10, `check` PASS, `build` PASS → `slime_rpg.smod` 15.284 byte.
- **Fase 6 — SELESAI.** Polish: item Slime Core (`data/slime_rpg/sunrise/item/slime_core.json`, template `minecraft:slime_ball`, rarity uncommon; model + lang + resep 4 slime ball + creative tab "Slime"), ikon mod `icon.png` (256×256, digambar programatik), README.md, LICENSE MIT, atribusi di README + `credits` manifest, manifest dilengkapi `license`/`license_url`/`homepage`. `cargo test` 10/10, `check` PASS, `build` PASS → `slime_rpg.smod` 21.493 byte.
- **v0.1.1 — FIX single-player (2026-12-09).** Laporan user: tidak ada sapaan saat join, HP tetap 10 hati, padahal mod aktif + native sudah di-compile. Root cause: `player_logged_in` hanya untuk network players (catatan SDK), jadi local player di single-player tidak pernah dapat ras. Perbaikan: bootstrap ras lewat `player_tick_post` (server) + `entity_tick_post` sebagai jaring pengaman; cache negatif cek marker di `entity_size` sekarang kedaluwarsa 5 detik. Lihat §8b. Release v0.1.0 sudah dibuat; v0.1.1 menyusul setelah tes ulang.
