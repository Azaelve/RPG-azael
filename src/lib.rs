//! slime-rpg: remake Slime Origin Remastered (MIT) buat Starling (Sunrise).
//!
//! Ras Slimecician: pemain jadi Slime saat join — lebih kecil, lompat lebih
//! tinggi, tanpa fall damage, dan mengecil ganti mati. Lihat RENCANA.md.
//!
//! Fase 1: native + pilih ras Slime saat join.
//! Fase 2: ukuran setengah + max health setengah (modifier permanen).
//!
//! v0.1.2: ditulis ulang lawan API asli Starling 0.9.1 (commit 8eb271b3).
//! Bedanya dari SDK nightly-2026-11-20: `EntityTickPostEvent` per-entity
//! (bukan batch), velocity jadi `delta_movement`/`set_delta_movement`
//! (+ `sync_velocity` supaya client pemain ikut merasakan luncuran),
//! baca modifier lewat visitor `visit_attribute_modifiers`, dan
//! `PlayerCommandEvent` butuh 2 lifetime (`<'_, '_>`).

use mod_api::{
    self, AttributeModifier, AttributeModifierView, AttributeOperation, Compound, EntityRef,
    EntitySizeEvent, EntityTickPostEvent, Flow, Host, HostSide, Hooks, Identifier, JavaString,
    LivingDeathEvent, LivingFallEvent, LivingJumpPowerEvent, LivingSpeedEvent, LoopContext,
    ModifierLifetime, PlayerCommandEvent, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerRef,
    PlayerTickPostEvent, ServerHost, SpawnReason, Tag, Text,
};
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Id modifier permanen penanda ras Slime di atribut `minecraft:max_health`.
const SLIME_MARKER_ID: &str = "slime_rpg:slime";
/// Id modifier permanen saat mengecil (Fase 4).
const SHRUNK_MARKER_ID: &str = "slime_rpg:shrunk";
/// Atribut max health vanilla.
const MAX_HEALTH_ATTR: &str = "minecraft:max_health";
/// Faktor ukuran pemain Slime (setengah).
const SLIME_SIZE: f32 = 0.5;
/// Faktor ukuran pemain Slime yang mengecil (seperempat).
const SHRUNK_SIZE: f32 = 0.25;
/// Pengali lompat pemain Slime (1.5x lompat vanilla).
const JUMP_POWER_MULT: f32 = 1.5;
/// Kecepatan vertikal luncuran udara (lompat kedua di udara).
const LAUNCH_VELOCITY: f64 = 1.0;
/// Health pemain Slime setelah mengecil ganti mati.
const SHRUNK_HEALTH: f32 = 5.0;
/// Pengali kecepatan gerak pemain Slime (20% lebih lambat).
const SPEED_MULT: f32 = 0.8;
/// Kecepatan jatuh minimum (blok/tick, negatif) yang memantul saat mendarat.
const BOUNCE_MIN_FALL: f64 = -0.8;
/// Pantulan: sebagian kecepatan jatuh dikembalikan ke atas.
const BOUNCE_RESTITUTION: f64 = 0.55;
/// Kecepatan pantul maksimum ke atas (blok/tick).
const BOUNCE_MAX_VY: f64 = 1.2;
/// Suhu biome minimal yang membakar Slime (>= 1.0, sesuai mod asli).
const HOT_BIOME_TEMP: f32 = 1.0;
/// Cek biome panas tiap N tick.
const BIOME_CHECK_INTERVAL_TICKS: u64 = 20;
/// Lama terbakar tiap kali dicek di biome panas (tick).
const FIRE_TICKS: i32 = 40;
/// Cooldown `/slime summon` (detik).
const SUMMON_COOLDOWN: Duration = Duration::from_secs(30);
/// Jeda sebelum entity yang dicek dan bukan Slime dicek ulang marker-nya.
/// Marker bisa muncul belakangan: dipasang server di tick pertama,
/// sementara client sudah sempat mengecek sebelum sinkronisasi atribut
/// sampai. Tanpa jeda kedaluwarsa ini, client bisa selamanya menganggap
/// pemain bukan Slime.
const MARKER_RECHECK: Duration = Duration::from_secs(5);
/// Jenis entity yang dipanggil `/slime summon`.
const SUMMON_KIND: &str = "minecraft:slime";

/// Status ras per pemain yang sedang online.
///
/// Dipakai hook tanpa `Host` (mis. `living_fall`) yang cuma dapat entity id:
/// mereka cek id di sini, bukan ke game.
#[derive(Default)]
struct Mod {
    /// Entity id pemain Slime yang sedang online.
    slimes: Mutex<HashSet<u32>>,
    /// Entity id pemain Slime yang sedang mengecil (Fase 4).
    shrunk: Mutex<HashSet<u32>>,
    /// UUID pemain -> entity id, buat cleanup saat logout.
    uuid_to_entity: Mutex<HashMap<u128, u32>>,
    /// Entity id yang sudah dicek marker-nya dan BUKAN Slime, beserta waktu
    /// ceknya. Hasil negatif kedaluwarsa setelah [`MARKER_RECHECK`] lalu
    /// dicek ulang — marker bisa muncul belakangan, mis. dipasang server di
    /// tick pertama sementara client sudah mengecek sebelum sinkronisasi
    /// atribut sampai. Tanpa kedaluwarsa, client bisa selamanya menganggap
    /// pemain bukan Slime.
    checked: Mutex<HashMap<u32, Instant>>,
    /// Apakah pemain sedang menahan tombol lompat (tick sebelumnya).
    was_jumping: Mutex<HashMap<u32, bool>>,
    /// Pemain yang sudah memakai luncuran udara sejak terakhir menyentuh tanah.
    air_jumped: Mutex<HashSet<u32>>,
    /// Kecepatan vertikal pemain (tick sebelumnya), buat deteksi pantulan.
    prev_vy: Mutex<HashMap<u32, f64>>,
    /// Apakah pemain menyentuh tanah (tick sebelumnya).
    prev_on_ground: Mutex<HashMap<u32, bool>>,
    /// Penghitung tick pemain (buat throttle cek biome panas).
    tick: Mutex<u64>,
    /// Pemain yang minta `/slime summon` (diproses tick berikutnya).
    summon_requested: Mutex<HashSet<u32>>,
    /// Waktu `/slime summon` terakhir per pemain (cooldown).
    summon_cooldown: Mutex<HashMap<u32, Instant>>,
}

impl Mod {
    /// Tandai pemain sebagai Slime.
    fn register_slime(&self, uuid: u128, entity_id: u32) {
        self.slimes.lock().unwrap().insert(entity_id);
        self.uuid_to_entity.lock().unwrap().insert(uuid, entity_id);
        // Entity id bisa dipakai ulang: hasil cek lama tidak berlaku lagi.
        self.checked.lock().unwrap().clear();
    }

    /// Hapus pemain dari daftar Slime.
    fn unregister_slime(&self, uuid: u128) {
        if let Some(entity_id) = self.uuid_to_entity.lock().unwrap().remove(&uuid) {
            self.slimes.lock().unwrap().remove(&entity_id);
            self.shrunk.lock().unwrap().remove(&entity_id);
            self.was_jumping.lock().unwrap().remove(&entity_id);
            self.air_jumped.lock().unwrap().remove(&entity_id);
            self.prev_vy.lock().unwrap().remove(&entity_id);
            self.prev_on_ground.lock().unwrap().remove(&entity_id);
            self.summon_requested.lock().unwrap().remove(&entity_id);
            self.summon_cooldown.lock().unwrap().remove(&entity_id);
        }
        self.checked.lock().unwrap().clear();
    }

    /// Apakah entity id ini pemain Slime?
    fn is_slime(&self, entity_id: u32) -> bool {
        self.slimes.lock().unwrap().contains(&entity_id)
    }

    /// UUID pemain dari entity id-nya.
    fn uuid_of(&self, entity_id: u32) -> Option<u128> {
        self.uuid_to_entity
            .lock()
            .unwrap()
            .iter()
            .find_map(|(uuid, id)| (*id == entity_id).then_some(*uuid))
    }

    /// Faktor ukuran entity ini: 0.5 buat Slime, 0.25 buat yang mengecil,
    /// None buat bukan Slime.
    fn size_factor(&self, entity_id: u32) -> Option<f32> {
        if self.shrunk.lock().unwrap().contains(&entity_id) {
            Some(SHRUNK_SIZE)
        } else if self.is_slime(entity_id) {
            Some(SLIME_SIZE)
        } else {
            None
        }
    }

    /// Pasang ras Slime ke pemain yang belum terdaftar (bootstrap).
    /// Dipakai `player_tick_post` dan `entity_tick_post` di sisi server.
    /// Mengembalikan true kalau pemain baru saja didaftarkan.
    fn bootstrap_slime(&self, host: &mut dyn ServerHost, player: PlayerRef) -> bool {
        let entity = player.entity();
        let entity_id = entity.id();
        if self.is_slime(entity_id) {
            return false;
        }
        ensure_slime_health(host, entity);
        reset_shrink(host, entity);
        self.register_slime(player.uuid(), entity_id);
        // Di Starling 0.9.1 `GameProfile` meminjam dari host (`name: &str`),
        // jadi salin dulu ke String sebelum `tell` meminjam host lagi.
        let name: Option<String> = player.profile(&*host).map(|profile| profile.name.to_string());
        let _ = player.tell(host, Text::literal(bootstrap_greeting(name.as_deref())));
        true
    }

    /// Logika tiap tick buat satu pemain Slime (server): luncuran udara,
    /// pantulan, biome panas, dan summon slime. Dipanggil `player_tick_post`.
    fn player_tick_logic(
        &self,
        host: &mut dyn ServerHost,
        entity: EntityRef,
        entity_id: u32,
        check_biome: bool,
    ) {
        let Some(living) = host.living(entity) else {
            return;
        };
        let jumping = living.is_jumping(&*host).unwrap_or(false);
        let on_ground = entity.on_ground(&*host).unwrap_or(true);
        let vel = entity.delta_movement(&*host).unwrap_or([0.0, 0.0, 0.0]);
        let was_jumping = self
            .was_jumping
            .lock()
            .unwrap()
            .get(&entity_id)
            .copied()
            .unwrap_or(false);
        let air_jumped = self.air_jumped.lock().unwrap().contains(&entity_id);
        let prev_vy = self
            .prev_vy
            .lock()
            .unwrap()
            .get(&entity_id)
            .copied()
            .unwrap_or(0.0);
        let was_on_ground = self
            .prev_on_ground
            .lock()
            .unwrap()
            .get(&entity_id)
            .copied()
            .unwrap_or(true);

        // Luncuran udara: lompat kedua di udara.
        if on_ground {
            self.air_jumped.lock().unwrap().remove(&entity_id);
        } else if should_launch(jumping, was_jumping, on_ground, air_jumped) {
            let _ = entity.set_delta_movement(&mut *host, [vel[0], LAUNCH_VELOCITY, vel[2]]);
            // Tanpa ini client pemain tidak merasakan luncurannya: server
            // cuma mengubah velocity salinan server.
            let _ = entity.sync_velocity(&mut *host);
            self.air_jumped.lock().unwrap().insert(entity_id);
        }

        // Pantulan: mendarat setelah jatuh kencang -> memantul ke atas.
        if on_ground && !was_on_ground {
            if let Some(bounce_vy) = bounce_velocity(prev_vy) {
                let _ = entity.set_delta_movement(&mut *host, [vel[0], bounce_vy, vel[2]]);
                let _ = entity.sync_velocity(&mut *host);
                let _ = entity.reset_fall_distance(&mut *host);
            }
        }

        // Biome panas: terbakar selama di biome bersuhu >= 1.0.
        if check_biome {
            if let Some(level) = entity.level(&*host) {
                if let Some(block_pos) = entity.block_position(&*host) {
                    if let Some(biome) = level.biome_at(&*host, block_pos) {
                        if let Some(props) = level.biome_properties(&*host, &biome) {
                            if is_hot_biome(props.temperature) {
                                let _ = entity.set_remaining_fire_ticks(&mut *host, FIRE_TICKS);
                            }
                        }
                    }
                }
            }
        }

        // Summon slime (dari `/slime summon`).
        if self.summon_requested.lock().unwrap().remove(&entity_id) {
            let pos = entity.position(&*host);
            let level = entity.level(&*host);
            let mut summoned = false;
            if let (Some(pos), Some(level)) = (pos, level) {
                if let Some(slime) = level.spawn_mob(
                    &mut *host,
                    SUMMON_KIND,
                    [pos[0], pos[1] + 1.0, pos[2]],
                    SpawnReason::MobSummoned,
                ) {
                    let _ = slime.merge_nbt(&mut *host, summon_nbt());
                    summoned = true;
                }
            }
            if summoned {
                if let Some(uuid) = self.uuid_of(entity_id) {
                    if let Some(player) = host.player(uuid) {
                        let _ = player.tell(
                            &mut *host,
                            Text::literal("Slime kecil dipanggil untuk membantumu!"),
                        );
                    }
                }
            }
        }

        self.was_jumping.lock().unwrap().insert(entity_id, jumping);
        self.prev_vy.lock().unwrap().insert(entity_id, vel[1]);
        self.prev_on_ground.lock().unwrap().insert(entity_id, on_ground);
    }
}

/// Apakah entity ini punya marker Slime (modifier permanen di max health)?
/// Dipakai hook yang punya `Host` buat mengenali Slime tanpa daftar lokal —
/// penting di client, yang tidak pernah melihat `player_logged_in`.
///
/// Di Starling 0.9.1 tidak ada lagi `LivingRef::attribute_modifiers`
/// (yang mengembalikan `Vec`); sebagai gantinya visitor
/// `visit_attribute_modifiers` yang memanggil closure per modifier.
fn has_slime_marker(host: &dyn Host, entity: EntityRef) -> bool {
    let Some(living) = host.living(entity) else {
        return false;
    };
    let mut found = false;
    let _ = living.visit_attribute_modifiers(
        host,
        MAX_HEALTH_ATTR,
        &mut |m: AttributeModifierView<'_>| {
            if m.id == SLIME_MARKER_ID {
                found = true;
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        },
    );
    found
}

/// Pastikan pemain punya modifier max-health Slime (permanen, tersimpan
/// bersama pemain). Kalau belum ada, pasang dan clamp health ke max baru.
fn ensure_slime_health(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(living) = host.living(entity) else {
        return;
    };
    if has_slime_marker(&*host, entity) {
        return;
    }
    let Ok(marker_id) = Identifier::parse(SLIME_MARKER_ID) else {
        return;
    };
    let modifier = AttributeModifier::new(marker_id, -0.5, AttributeOperation::AddMultipliedTotal);
    if living.add_attribute_modifier(&mut *host, MAX_HEALTH_ATTR, modifier, ModifierLifetime::Permanent)
    {
        if let (Some(health), Some(max)) =
            (living.health(&*host), living.max_health(&*host))
        {
            if health > max {
                let _ = living.set_health(&mut *host, max);
            }
        }
    }
}

/// Apakah hasil cek marker yang negatif sudah kedaluwarsa dan perlu dicek
/// ulang (lihat [`MARKER_RECHECK`]).
fn marker_check_expired(checked_at: Instant, now: Instant) -> bool {
    now.duration_since(checked_at) >= MARKER_RECHECK
}

/// Pesan sapaan saat ras Slime dipasang: pakai nama kalau diketahui.
fn bootstrap_greeting(name: Option<&str>) -> String {
    match name {
        Some(name) => greeting(name),
        None => "Kamu adalah Slime (Slimecician).".to_string(),
    }
}

/// Skala ukuran [lebar, tinggi, tinggi mata] dengan faktor.
fn scale_size(size: [f32; 3], factor: f32) -> [f32; 3] {
    [size[0] * factor, size[1] * factor, size[2] * factor]
}

/// Lompat pemain Slime: power vanilla dikali [`JUMP_POWER_MULT`].
fn jump_power(power: f32, is_slime: bool) -> f32 {
    if is_slime {
        power * JUMP_POWER_MULT
    } else {
        power
    }
}

/// Apakah pemain boleh meluncur ke udara: baru menekan lompat, sedang di
/// udara, dan belum memakai luncuran sejak terakhir menyentuh tanah.
fn should_launch(jumping: bool, was_jumping: bool, on_ground: bool, air_jumped: bool) -> bool {
    jumping && !was_jumping && !on_ground && !air_jumped
}

/// Hapus modifier mengecil (Fase 4) saat pemain join lagi: kembali ke bentuk
/// Slime biasa (max HP 10). Dipanggil dari `player_logged_in`.
fn reset_shrink(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(living) = host.living(entity) else {
        return;
    };
    let Ok(shrunk_id) = Identifier::parse(SHRUNK_MARKER_ID) else {
        return;
    };
    if living.remove_attribute_modifier(&mut *host, MAX_HEALTH_ATTR, &shrunk_id) {
        if let Some(max) = living.max_health(&*host) {
            let _ = living.set_health(&mut *host, max);
        }
    }
}

/// Kecepatan gerak pemain Slime: 20% lebih lambat.
fn slowed_speed(speed: f32, is_slime: bool) -> f32 {
    if is_slime {
        speed * SPEED_MULT
    } else {
        speed
    }
}

/// Kecepatan pantul ke atas dari kecepatan jatuh sebelumnya. None kalau
/// jatuhnya terlalu pelan buat memantul.
fn bounce_velocity(prev_vy: f64) -> Option<f64> {
    if prev_vy < BOUNCE_MIN_FALL {
        Some((-prev_vy * BOUNCE_RESTITUTION).min(BOUNCE_MAX_VY))
    } else {
        None
    }
}

/// Apakah suhu biome ini membakar Slime (biome panas)?
fn is_hot_biome(temperature: f32) -> bool {
    temperature >= HOT_BIOME_TEMP
}

/// NBT buat slime yang dipanggil: ukuran 1 (kecil).
fn summon_nbt() -> Compound {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("Size"), Tag::Int(1));
    nbt
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// Pemain join: jadikan Slime (modifier permanen + daftar + sapa).
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            let entity = player.entity();
            ensure_slime_health(host, entity);
            reset_shrink(host, entity);
            self.register_slime(event.player, entity.id());
            let _ = player.tell(host, Text::literal(greeting(event.name)));
        }
    }

    /// Pemain logout: bersihkan daftar.
    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.unregister_slime(event.player);
    }

    /// Tiap tick pemain (server): pasang ras Slime ke pemain yang belum
    /// terdaftar — jalur utama di single-player — lalu jalankan logika
    /// per-tick pemain (luncuran udara, pantulan, biome panas, summon).
    ///
    /// `player_logged_in` tidak fire untuk local player di single-player
    /// (hook itu berpasangan untuk network players, lihat catatan SDK di
    /// `sunrise-mod-vocab/src/hooks/notes.rs`), jadi tanpa ini ras tidak
    /// pernah dipasang dan semua efek mati: tidak ada sapaan, max HP tetap
    /// 20. Hook ini fire tiap tick untuk tiap pemain di server, termasuk
    /// local player di integrated server, dengan state pemain sedang
    /// acting — jadi modifier max-health dan sapaan bisa langsung dipakai.
    /// Sekali terdaftar, tick berikutnya langsung dilewati (`is_slime`),
    /// jadi sapaan tidak spam.
    ///
    /// Di Starling 0.9.1 `entity_tick_post` jadi per-entity (bukan batch),
    /// jadi logika per-tick pemain pindah ke sini — hook ini memang fire
    /// sekali per pemain per tick, jadi throttle biome (`tick % 20`) tetap
    /// tepat; `entity_tick_post` tinggal jadi jaring pengaman bootstrap.
    fn player_tick_post(&self, host: HostSide<'_>, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let entity = event.player.entity();
        let entity_id = entity.id();
        self.bootstrap_slime(host, event.player);
        if !self.is_slime(entity_id) {
            return;
        }
        let tick = {
            let mut guard = self.tick.lock().unwrap();
            *guard += 1;
            *guard
        };
        let check_biome = tick % BIOME_CHECK_INTERVAL_TICKS == 0;
        self.player_tick_logic(host, entity, entity_id, check_biome);
    }

    /// Tiap tick satu entity (server): jaring pengaman bootstrap — pemain
    /// yang belum terdaftar sebagai Slime didaftarkan di sini kalau
    /// `player_tick_post` tidak melihatnya.
    ///
    /// Di Starling 0.9.1 hook ini per-entity (`dimension`, `entity`,
    /// `kind`), bukan batch (`entities`/`kinds`) seperti di SDK nightly.
    fn entity_tick_post(&self, host: HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
        let HostSide::Server(host) = host else {
            return;
        };
        if event.kind != "minecraft:player" {
            return;
        }
        let entity_id = event.entity;
        if self.is_slime(entity_id) {
            return;
        }
        let Some(entity) = host.entity(entity_id) else {
            return;
        };
        if let Some(uuid) = entity.uuid(&mut *host) {
            if let Some(player) = host.player(uuid) {
                self.bootstrap_slime(host, player);
            }
        }
    }

    /// Ukuran entity dihitung: pemain Slime jadi setengah (atau seperempat
    /// kalau mengecil). Entity lain tidak disentuh.
    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        let entity_id = event.entity.id();
        let factor = match self.size_factor(entity_id) {
            Some(factor) => factor,
            None => {
                // Belum terdaftar (mis. client yang tidak melihat login):
                // cek marker permanen lewat game. Hasil negatif di-cache
                // sebentar saja lalu dicek ulang — marker bisa muncul
                // belakangan (dipasang server di tick pertama, sinkronisasi
                // atribut ke client butuh waktu); tanpa kedaluwarsa, client
                // bisa selamanya menganggap pemain bukan Slime.
                let now = Instant::now();
                {
                    let mut checked = self.checked.lock().unwrap();
                    if let Some(when) = checked.get(&entity_id) {
                        if !marker_check_expired(*when, now) {
                            return;
                        }
                    }
                    checked.remove(&entity_id);
                }
                if has_slime_marker(host, event.entity) {
                    self.slimes.lock().unwrap().insert(entity_id);
                    SLIME_SIZE
                } else {
                    self.checked.lock().unwrap().insert(entity_id, now);
                    return;
                }
            }
        };
        *event.size = scale_size(*event.size, factor);
    }

    /// Jatuh: pemain Slime tidak kena fall damage.
    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        if event.kind == "minecraft:player" && self.is_slime(event.entity) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Lompat: pemain Slime lompat lebih tinggi.
    fn living_jump_power(&self, _context: &dyn LoopContext, event: &mut LivingJumpPowerEvent<'_>) {
        if event.kind == "minecraft:player" && self.is_slime(event.entity) {
            event.power = jump_power(event.power, true);
        }
    }

    /// Gerak: pemain Slime bergerak lebih lambat.
    fn living_speed(&self, _context: &dyn LoopContext, event: &mut LivingSpeedEvent<'_>) {
        if event.kind == "minecraft:player" && self.is_slime(event.entity) {
            event.speed = slowed_speed(event.speed, true);
        }
    }

    /// Perintah `/slime`: info ras, dan `/slime summon` buat memanggil slime.
    ///
    /// Di Starling 0.9.1 event ini butuh 2 lifetime (`<'_, '_>`) karena
    /// `replies` sekarang `HookList` (bukan `Vec<Text>`); `push`-nya
    /// mengembalikan `Result`, jadi pakai `let _ =`.
    fn player_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerCommandEvent<'_, '_>,
    ) -> Flow {
        let cmd = event.command.trim();
        if cmd != "slime" && !cmd.starts_with("slime ") {
            return Flow::Continue;
        }
        let args = cmd.strip_prefix("slime").map(str::trim).unwrap_or("");
        match args {
            "" | "info" => {
                let _ = event.replies.push(Text::literal(
                    "Kamu adalah Slime (Slimecician): ukuran setengah, max HP 10, lompat lebih tinggi, tanpa fall damage, mantul, dan mengecil ganti mati. Perintah: /slime summon",
                ));
            }
            "summon" => {
                let Some(player) = host.player(event.player) else {
                    return Flow::Cancel;
                };
                let entity_id = player.entity().id();
                if !self.is_slime(entity_id) {
                    let _ = event
                        .replies
                        .push(Text::literal("Kamu bukan Slime, jadi tidak bisa memanggil slime."));
                    return Flow::Cancel;
                }
                let now = Instant::now();
                if let Some(last) = self.summon_cooldown.lock().unwrap().get(&entity_id) {
                    if let Some(remaining) = SUMMON_COOLDOWN.checked_sub(now.duration_since(*last))
                    {
                        let _ = event.replies.push(Text::literal(format!(
                            "Tunggu {} detik lagi sebelum memanggil slime.",
                            remaining.as_secs() + 1
                        )));
                        return Flow::Cancel;
                    }
                }
                self.summon_cooldown.lock().unwrap().insert(entity_id, now);
                self.summon_requested.lock().unwrap().insert(entity_id);
                let _ = event.replies.push(Text::literal("Memanggil slime..."));
            }
            _ => {
                let _ = event
                    .replies
                    .push(Text::literal("Perintah Slime: /slime info, /slime summon"));
            }
        }
        Flow::Cancel
    }

    /// Kematian: pemain Slime yang belum mengecil tidak mati — dia mengecil
    /// (ukuran seperempat, max HP 5) dan tetap hidup dengan 5 health.
    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.kind != "minecraft:player"
            || !self.is_slime(event.entity)
            || self.shrunk.lock().unwrap().contains(&event.entity)
        {
            return Flow::Continue;
        }
        let Some(entity) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        let Some(living) = host.living(entity) else {
            return Flow::Continue;
        };
        let Ok(shrunk_id) = Identifier::parse(SHRUNK_MARKER_ID) else {
            return Flow::Continue;
        };
        let modifier =
            AttributeModifier::new(shrunk_id, -0.5, AttributeOperation::AddMultipliedTotal);
        if !living.add_attribute_modifier(
            &mut *host,
            MAX_HEALTH_ATTR,
            modifier,
            ModifierLifetime::Permanent,
        ) {
            return Flow::Continue;
        }
        let _ = living.set_health(&mut *host, SHRUNK_HEALTH);
        self.shrunk.lock().unwrap().insert(event.entity);
        if let Some(uuid) = entity.uuid(&mut *host) {
            if let Some(player) = host.player(uuid) {
                let _ = player.tell(
                    &mut *host,
                    Text::literal(
                        "Kamu hampir mati — tapi sebagai Slime, kamu mengecil dan selamat!",
                    ),
                );
            }
        }
        Flow::Cancel
    }
}

fn greeting(player: &str) -> String {
    format!("Selamat datang, {player}! Kamu adalah Slime (Slimecician).")
}

// `cargo test` jalan tanpa game: logika yang dipakai hook ada di fungsi biasa.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greets_the_player_by_name() {
        assert_eq!(
            super::greeting("Alex"),
            "Selamat datang, Alex! Kamu adalah Slime (Slimecician)."
        );
    }

    #[test]
    fn bootstrap_greeting_uses_name_when_known() {
        assert_eq!(
            bootstrap_greeting(Some("Alex")),
            "Selamat datang, Alex! Kamu adalah Slime (Slimecician)."
        );
        assert_eq!(bootstrap_greeting(None), "Kamu adalah Slime (Slimecician).");
    }

    #[test]
    fn marker_negative_cache_expires() {
        let at = Instant::now();
        // Baru dicek: belum kedaluwarsa.
        assert!(!marker_check_expired(at, at));
        assert!(!marker_check_expired(at, at + Duration::from_secs(4)));
        // Lewat jeda: harus dicek ulang.
        assert!(marker_check_expired(at, at + MARKER_RECHECK));
        assert!(marker_check_expired(
            at,
            at + MARKER_RECHECK + Duration::from_secs(1)
        ));
    }

    #[test]
    fn register_and_unregister_tracks_slimes() {
        let state = Mod::default();
        state.register_slime(1, 100);
        state.register_slime(2, 101);
        assert!(state.is_slime(100));
        assert!(state.is_slime(101));
        assert!(!state.is_slime(102));
        assert_eq!(state.size_factor(100), Some(SLIME_SIZE));
        assert_eq!(state.size_factor(102), None);
        state.unregister_slime(1);
        assert!(!state.is_slime(100));
        assert!(state.is_slime(101));
    }

    #[test]
    fn scale_size_halves_all_components() {
        // Pemain berdiri vanilla: lebar 0.6, tinggi 1.8, mata 1.62.
        assert_eq!(scale_size([0.6, 1.8, 1.62], SLIME_SIZE), [0.3, 0.9, 0.81]);
        assert_eq!(
            scale_size([0.6, 1.8, 1.62], SHRUNK_SIZE),
            [0.15, 0.45, 0.405]
        );
    }

    #[test]
    fn marker_ids_parse() {
        assert!(Identifier::parse(SLIME_MARKER_ID).is_ok());
        assert!(Identifier::parse(SHRUNK_MARKER_ID).is_ok());
    }

    #[test]
    fn jump_power_boosts_slimes_only() {
        assert_eq!(jump_power(0.42, true), 0.42 * JUMP_POWER_MULT);
        assert_eq!(jump_power(0.42, false), 0.42);
    }

    #[test]
    fn launch_only_on_fresh_jump_press_mid_air() {
        // Tekan lompat baru di udara, belum luncur: boleh.
        assert!(should_launch(true, false, false, false));
        // Menahan tombol: tidak (bukan tekanan baru).
        assert!(!should_launch(true, true, false, false));
        // Di tanah: tidak.
        assert!(!should_launch(true, false, true, false));
        // Sudah luncur sekali: tidak.
        assert!(!should_launch(true, false, false, true));
        // Tidak menekan lompat: tidak.
        assert!(!should_launch(false, false, false, false));
    }

    #[test]
    fn slowed_speed_applies_to_slimes_only() {
        assert_eq!(slowed_speed(1.0, true), SPEED_MULT);
        assert_eq!(slowed_speed(1.0, false), 1.0);
    }

    #[test]
    fn bounce_needs_a_hard_fall() {
        // Jatuh kencang: memantul, dibatasi maksimum.
        assert_eq!(bounce_velocity(-1.0), Some(0.55));
        assert_eq!(bounce_velocity(-3.0), Some(BOUNCE_MAX_VY));
        // Jatuh pelan (lompat sendiri / turun 1 blok): tidak memantul.
        assert_eq!(bounce_velocity(-0.5), None);
        assert_eq!(bounce_velocity(0.0), None);
    }

    #[test]
    fn hot_biome_threshold_is_one() {
        assert!(is_hot_biome(1.0));
        assert!(is_hot_biome(2.0));
        assert!(!is_hot_biome(0.99));
        assert!(!is_hot_biome(0.5));
    }

    #[test]
    fn summon_nbt_is_size_one_slime() {
        let nbt = summon_nbt();
        assert!(matches!(
            nbt.get(&JavaString::from("Size")),
            Some(Tag::Int(1))
        ));
    }
}
