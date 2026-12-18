# Changelog

## 0.4.4

- License: GNU AGPL-3.0-or-later, with NobodyPlaysLonelyNow's additional terms for the engine. Whoever runs a modified
  server for players offers them its source. 0.4.3 and earlier keep the GPL-3.0-or-later.
- Built on NobodyPlaysLonelyNow main (c58c153) instead of its `nex-server` branch: the same NEX server and
  `also_accept`. `server --version` and the log at start name DeluxeKartMP and its version, then the engine,
  "Built on NobodyPlaysLonelyNow by anarqz, https://github.com/InfinityMP/NobodyPlaysLonelyNow" and the license.
- Infinity's directory is `https://beholder.infinitymp.dev` in the README and `deploy/server.toml.example`; the
  accounts' name stays `https://id.anarqz.dev`. The example shows the official server's address,
  `https://deluxekartmp.infinitymp.dev`, with `https://deluxekartmp.anarqz.dev` in `also_accept`.

## 0.4.3

- `[identity] also_accept`: the seat also takes tokens addressed to this server's other addresses, besides
  `[announce] endpoint`. Lets the official server answer at `https://deluxekartmp.infinitymp.dev` as well as
  `https://deluxekartmp.anarqz.dev`. Nothing changes without the setting. (NobodyPlaysLonelyNow f743dc2, on the
  `nex-server` branch the server builds on.)

## 0.4.2

- Fixes 0.4.1: a regional search (mode 3, now seen) carries 0 where a worldwide search carries the VR, and 0.4.1 took
  that 0 as the player's VR. Only worldwide searches say the VR again. Regional race time still counts; the next
  worldwide search says what those races did to the VR.

## 0.4.1

- Regional races count toward VR, like worldwide ones. The game (4.0.1) picks a course for session modes 1 and 3 and a battle
  arena for 2 and 4, so 3 is taken to be a regional race; not yet seen in a real search. Battles stay uncounted (they
  have a VR of their own).
- The server log shows every search's mode and attributes (`search: <name> game_mode <n> attribs [...]`), to confirm
  the modes' numbers.

## 0.4.0

- The VR in `vr.db` (and on the leaderboard) is the server's own: it moves by what the player's game says, but by no
  more than 60 a race the server saw them play in a worldwide room with somebody (`DELUXEKARTMP_VR_PER_RACE`). A game
  that says 99,999 no longer gets it.
- On its first start, an older `vr.db` puts everyone back at 1000; what their games said stays in a new `claimed`
  column. Also new: `raced_total` (seconds raced) and `cut` (changes cut short).
- Not tested in a real race yet. The 60 is a ceiling chosen above what races are seen to give, not the game's rule.

## 0.3.0

- Players can see the open rooms in the in-game menu: their state, players and course. A room for friends is listed
  only for who is in it, and a Room ID is shown only to the players of that room. This needs a build of MK8-online with
  the Infinity menu; older builds play as before.
- The player's game reports the course it is on, so the rooms of `GET /seat/v1/lobbies` now carry the course's number,
  and a room counts as racing when a player in it reports a course.
- Not tested yet: courses and the room list in a real race. They were tested with stand-in players.

## 0.2.0

- A status page on the same machine can read the live rooms: worldwide or friends only, their players, and who is
  online in no room (`GET /seat/v1/lobbies`, with the token of `[seats] stats_token_file`).
- A room also says whether a race is on. This is not confirmed in a real race between two homes yet, and the course is
  not known to the server.
- The log has a `match progress` line with what the host's game reports about a race.
- Known problem: the first races between two homes were cut off when one player's game stopped for about 25 seconds.
  This version does not change that.

## 0.1.0

- The first DeluxeKartMP server for MK8-online: sign-in with a seat, worldwide matchmaking, friend rooms, joining a
  friend, 5-digit Room IDs, the NAT check and a relay.
- `server host` sets up and runs everything in one process.
- Each player's VR is kept in `vr.db` (SQLite).
- This is the server program. Players need nothing from here: online play is part of InfinityMP's build of
  [MK8-online](https://github.com/InfinityMP/MK8-online/releases).
- Not tested yet: play between two homes, and more than two players.
