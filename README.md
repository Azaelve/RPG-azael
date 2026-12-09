# RPG-azael — slime-rpg

Mod RPG Slime buat **Starling** (Sunrise) — remake Rust dari **Slime Origin Remastered** (MIT) buat Minecraft Java.

- Mod id: `slime_rpg`
- Target: Starling 0.9.1 (Sunrise build `94256510`)
- Status: 8 power Slimecician lengkap (lihat bawah)

## Ras Slimecician

Begitu join, pemain jadi Slime (otomatis, tanpa pilih-pilih):

| Power | Cara kerja |
|---|---|
| Ukuran setengah | Tinggi/lebar/mata ×0.5 |
| Max HP setengah | Max HP 20 → 10 (modifier permanen) |
| Lompat lebih tinggi | Power lompat ×1.5 |
| Luncur ke udara | Lompat kedua di udara (double-jump) meluncurkan ke atas |
| Tanpa fall damage | Jatuh dari ketinggian berapa pun aman |
| Mantul | Mendarat setelah jatuh kencang → memantul ke atas |
| Terbakar di biome panas | Di biome suhu ≥ 1.0 (gurun, savana, dsb.) pemain terbakar |
| Gerak lebih lambat | Kecepatan gerak ×0.8 |
| Mengecil ganti mati | Saat seharusnya mati: tidak mati, tapi mengecil (ukuran ×0.25, max HP 5) dan hidup dengan 5 HP. Kalau sudah mengecil, mati beneran. Join ulang mengembalikan bentuk Slime biasa. |
| Summon slime | `/slime summon` memanggil slime kecil (cooldown 30 detik) |

Perintah: `/slime` / `/slime info` (info ras), `/slime summon` (panggil slime).

Item: **Slime Core** (`slime_rpg:slime_core`) — bisa di-craft dari 4 slime ball, ada di creative tab "Slime".

## Build

```sh
cargo sunrise-mod check
cargo sunrise-mod build
# -> target/sunrise-mod/slime_rpg.smod
```

Butuh Rust 1.95+ dan `cargo-sunrise-mod` (lihat [Sunrise docs](https://playsunrise.net/docs/modding)).

## Install di Starling (HP)

1. Copy `slime_rpg.smod` ke folder game, di `sunrise-mods/`.
2. Aktifkan dengan baris `mod.slime_rpg:true` di `sunrise-mods.txt`.
3. Di dalam game: Options > Mods > Compile (native mod di-compile di HP pas install).
4. Main — kamu langsung jadi Slime begitu join world.

## Rencana & progres

Lihat [`RENCANA.md`](RENCANA.md) — pemetaan fitur asli ke hook Sunrise + progres tiap fase.

## Atribusi & lisensi

- Remake terinspirasi **Slime Origin Remastered** (MIT) dan **Slime Origin** oleh totalelipse. Ditulis ulang dari nol dalam Rust berdasarkan deskripsi fitur — tanpa menyalin kode Java atau aset mod asli.
- Mod ini berlisensi MIT (lihat [`LICENSE`](LICENSE)).
- Bukan produk resmi Mojang/Microsoft. Butuh Minecraft: Java Edition 26.3 sendiri buat Starling/Sunrise.
