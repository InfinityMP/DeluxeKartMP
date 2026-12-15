//! DeluxeKartMP on the shared NPLN engine: its names ([`PRODUCT`]), how the game signs in, and its players' VR ([`vr`]).

pub mod vr;

use npln_server::{MatchmakeSession, NexGame};

/// Seat tickets start with `dkm1.`, the server reads `DELUXEKARTMP_*` and keeps its files in `deluxekartmp-data`.
/// Beholder and the Identity Provider know the game as `deluxekartmp`.
pub const PRODUCT: product::Product = product::Product {
    name: "DeluxeKartMP",
    id: "deluxekartmp",
    game: "deluxekartmp",
    ticket_prefix: "dkm1",
    env_prefix: "DELUXEKARTMP",
    version: env!("CARGO_PKG_VERSION"),
};

/// What the game (4.0.1) signs in and relays with. These identify the game; they are no secret.
pub const ACCESS_KEY: &str = "09c1c475";
pub const GAME_SERVER: u32 = 0x2B30_9E01;

/// A worldwide race, as the game names it when it looks for one.
const WORLDWIDE_RACE: u32 = 1;
/// Where it puts the player's VR.
const VR_ATTRIBUTE: usize = 1;

/// The VR in a search for a worldwide race. Other searches are left alone until it is known what they carry.
fn vr_of(want: &MatchmakeSession) -> Option<u32> {
    let vr = *want.attribs.get(VR_ATTRIBUTE)?;
    (want.game_mode == WORLDWIDE_RACE && vr <= vr::MAX).then_some(vr)
}

/// What a status page calls a room a search opened. The numbers of the game's other modes are not known yet.
fn kind(room: &MatchmakeSession) -> &'static str {
    if room.game_mode == WORLDWIDE_RACE {
        "race"
    } else {
        "match"
    }
}

/// The game, for `server <args>`.
pub fn game(args: &[String]) -> NexGame {
    let watch = vr::for_command(args).map(|store| -> npln_server::Watch {
        Box::new(move |name, id, want| {
            if let Some(vr) = vr_of(want) {
                store.saw(name, id, vr);
            }
        })
    });
    NexGame {
        access_key: ACCESS_KEY,
        game_server: GAME_SERVER,
        watch,
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_for_a_race_carries_the_vr() {
        // As the game sends it, for a new player.
        let mut want = MatchmakeSession {
            game_mode: 1,
            attribs: vec![0, 1000, 269_553_958, 0, 6400, 0],
            ..Default::default()
        };
        assert_eq!(vr_of(&want), Some(1000));
        want.attribs[1] = u32::MAX;
        assert_eq!(vr_of(&want), None, "no VR the game can have");
        want.attribs = vec![0, 1000];
        want.game_mode = 2;
        assert_eq!(vr_of(&want), None, "not a worldwide race");
        want.attribs.clear();
        assert_eq!(vr_of(&want), None);
    }
}
