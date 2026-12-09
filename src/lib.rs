//! slime-rpg: remake Slime Origin Remastered (MIT) buat Starling (Sunrise).
//!
//! Ras Slimecician: pemain jadi Slime saat join — lebih kecil, lompat lebih
//! tinggi, tanpa fall damage, dan mengecil ganti mati. Lihat RENCANA.md.
//!
//! Fase 1: native + pilih ras Slime saat join.
//! Fase 2: ukuran setengah + max health setengah (modifier permanen).

use mod_api::{
    self, AttributeModifier, AttributeOperation, EntityRef, EntitySizeEvent, Flow, Host, Hooks,
    Identifier, LivingFallEvent, LivingJumpPowerEvent, LoopContext, ModifierLifetime,
    PlayerLoggedInEvent, PlayerLoggedOutEvent, ServerHost, Text,
};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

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
    /// Entity id yang sudah dicek marker-nya dan BUKAN Slime (biar cek mahal
    /// lewat `Host` cuma sekali per entity per sesi).
    checked: Mutex<HashSet<u32>>,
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
        }
        self.checked.lock().unwrap().clear();
    }

    /// Apakah entity id ini pemain Slime?
    fn is_slime(&self, entity_id: u32) -> bool {
        self.slimes.lock().unwrap().contains(&entity_id)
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
}

/// Apakah entity ini punya marker Slime (modifier permanen di max health)?
/// Dipakai hook yang punya `Host` buat mengenali Slime tanpa daftar lokal —
/// penting di client, yang tidak pernah melihat `player_logged_in`.
fn has_slime_marker(host: &dyn Host, entity: EntityRef) -> bool {
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(modifiers) = living.attribute_modifiers(host, MAX_HEALTH_ATTR) else {
        return false;
    };
    let Ok(marker) = Identifier::parse(SLIME_MARKER_ID) else {
        return false;
    };
    modifiers.iter().any(|m| m.id == marker)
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

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// Pemain join: jadikan Slime (modifier permanen + daftar + sapa).
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            let entity = player.entity();
            ensure_slime_health(host, entity);
            self.register_slime(event.player, entity.id());
            let _ = player.tell(host, Text::literal(greeting(event.name)));
        }
    }

    /// Pemain logout: bersihkan daftar.
    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.unregister_slime(event.player);
    }

    /// Ukuran entity dihitung: pemain Slime jadi setengah (atau seperempat
    /// kalau mengecil). Entity lain tidak disentuh.
    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        let entity_id = event.entity.id();
        let factor = match self.size_factor(entity_id) {
            Some(factor) => factor,
            None => {
                // Belum terdaftar (mis. client yang tidak melihat login):
                // cek marker permanen lewat game, sekali per entity.
                if self.checked.lock().unwrap().contains(&entity_id) {
                    return;
                }
                if has_slime_marker(host, event.entity) {
                    self.slimes.lock().unwrap().insert(entity_id);
                    SLIME_SIZE
                } else {
                    self.checked.lock().unwrap().insert(entity_id);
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
}
