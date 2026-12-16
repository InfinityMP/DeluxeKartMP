# Changelog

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
