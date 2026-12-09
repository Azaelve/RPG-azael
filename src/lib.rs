//! slime-rpg: remake Slime Origin Remastered (MIT) buat Starling (Sunrise).
//!
//! Ras Slimecician: pemain jadi Slime saat join — lebih kecil, lompat lebih
//! tinggi, tanpa fall damage, dan mengecil ganti mati. Lihat RENCANA.md.
//!
//! Fase 1: native + pilih ras Slime saat join (daftar + sapa pemain).

use mod_api::{self, Hooks, PlayerLoggedInEvent, PlayerLoggedOutEvent, ServerHost, Text};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Status ras per pemain yang sedang online.
///
/// Dipakai hook tanpa `Host` (mis. `living_fall`) yang cuma dapat entity id:
/// mereka cek id di sini, bukan ke game.
#[derive(Default)]
struct Mod {
    /// Entity id pemain Slime yang sedang online.
    slimes: Mutex<HashSet<u32>>,
    /// UUID pemain -> entity id, buat cleanup saat logout.
    uuid_to_entity: Mutex<HashMap<u128, u32>>,
}

impl Mod {
    /// Tandai pemain sebagai Slime.
    fn register_slime(&self, uuid: u128, entity_id: u32) {
        self.slimes.lock().unwrap().insert(entity_id);
        self.uuid_to_entity.lock().unwrap().insert(uuid, entity_id);
    }

    /// Hapus pemain dari daftar Slime.
    fn unregister_slime(&self, uuid: u128) {
        if let Some(entity_id) = self.uuid_to_entity.lock().unwrap().remove(&uuid) {
            self.slimes.lock().unwrap().remove(&entity_id);
        }
    }

    /// Apakah entity id ini pemain Slime?
    fn is_slime(&self, entity_id: u32) -> bool {
        self.slimes.lock().unwrap().contains(&entity_id)
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// Pemain join: jadikan Slime, catat, sapa.
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            let entity_id = player.entity().id();
            self.register_slime(event.player, entity_id);
            let _ = player.tell(host, Text::literal(greeting(event.name)));
        }
    }

    /// Pemain logout: bersihkan daftar.
    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.unregister_slime(event.player);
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
        state.unregister_slime(1);
        assert!(!state.is_slime(100));
        assert!(state.is_slime(101));
    }
}
