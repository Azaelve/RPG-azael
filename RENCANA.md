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
| Pilih ras saat join | `player_logged_in` (server, sekali per join) | Bisa — hook ada |
| Ukuran lebih kecil | `entity_size` v2 (collect; ubah width/height/eye height, fire tiap tick buat player) | Bisa — hook ada |
| Max health setengah (saat mengecil) | Attribute modifier (`item_attribute_modifier` / atribut `minecraft:scale` & max health) | Perlu verifikasi mekanisme pastinya |
| Tanpa fall damage | `living_fall` (cancel; ubah distance & damage multiplier) | Bisa — hook ada |
| Lompat lebih tinggi | `living_jump_power` (`living_jump` sendiri listen-only, velocity read-only) | Bisa via `living_jump_power` |
| Luncur ke udara | `player_velocity` / jump power | Perlu verifikasi |
| Gerak lebih lambat | `movement_input` / `entity_move` / `player_move` | Perlu verifikasi |
| Mantul di semua blok | `bounce_restitution` — **block-scoped** (nempel ke state blok, bukan ke player) | Perlu verifikasi — alternatif: `living_fall` + velocity, atau attach ke banyak state |
| Mengecil ganti mati | `living_death` (server, **cancellable**: cancel + heal biar tetap hidup) | Bisa — hook ada |
| Terbakar di biome panas | `entity_tick_pre`/`entity_tick_post` + baca suhu biome | Perlu verifikasi cara baca suhu biome |
| Summon slime | Spawn entity via host API | **Belum terkonfirmasi** — ada `spawn_placements` di SDK, method host-nya belum ketemu; cek panduan for-agents / API docs sebelum implementasi |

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
