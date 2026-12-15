# Changelog

## 0.1.0

- The first DeluxeKartMP server for MK8-online: sign-in with a seat, worldwide matchmaking, friend rooms, joining a
  friend, 5-digit Room IDs, the NAT check and a relay.
- `server host` sets up and runs everything in one process.
- Each player's VR is kept in `vr.db` (SQLite).
- This is the server program. Players need nothing from here: online play is part of InfinityMP's build of
  [MK8-online](https://github.com/InfinityMP/MK8-online/releases).
- Not tested yet: play between two homes, and more than two players.
