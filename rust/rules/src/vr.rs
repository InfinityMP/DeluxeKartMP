// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 anarqz and contributors. Part of DeluxeKartMP: https://github.com/InfinityMP/DeluxeKartMP
// Free software under the GNU AGPL v3 or later (LICENSE). Built on NobodyPlaysLonelyNow by anarqz,
// https://github.com/InfinityMP/NobodyPlaysLonelyNow (its additional terms: npln/ADDITIONAL-TERMS.md).
//! Every player's VR, in a SQLite file of this server's own (`vr.db`, next to its `server.toml`).
//!
//! The game works the VR out by itself after each race and keeps it in the player's save (a new player has 1000). It
//! says it to the server only when it looks for a worldwide race, and the save is the player's: a game can say 99,999.
//! So the server keeps a VR of its own, the one in the `vr` column:
//!
//! - a player starts at [`START`] here, whatever their game says the first time;
//! - the server sees who shares a worldwide room with another player, and for how long ([`Store::raced`]);
//! - at each search, the VR here moves by what the game's VR moved since its last search, but by no more than those
//!   seconds of racing allow, either way ([`step`]). A game that says 99,999 after one race gets one race's worth.
//!
//! The game's own number is kept too (`claimed`), and how often a change was cut short (`cut`). This is a ceiling, no
//! referee: a game may still lie within it. Only a finish order the players' games report could tell more.
//!
//! Changes reach the file on a thread of its own: a player's search never waits for the disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Transaction};

/// Above any VR the game shows.
pub const MAX: u32 = 99_999;
/// A new player's VR, in the game and here.
pub const START: u32 = 1000;
/// About the shortest a worldwide race takes, with its results and the vote for the next course.
pub const RACE_SECS: f64 = 100.0;
/// The most VR a game may gain or lose in one race ([`RACE_SECS`] of racing), unless `DELUXEKARTMP_VR_PER_RACE` says
/// otherwise. Not the game's own rule, which is not known yet: a ceiling above what a race is seen to give.
pub const PER_RACE: f64 = 60.0;
/// The most seconds one look at the rooms counts for: a server that stood still races nobody.
pub const MAX_STEP_SECS: f64 = 60.0;

/// The VR here after a player's game says `said`, having said `before` at its last search, with `raced` seconds of
/// worldwide racing since: `vr` moves by what the game's VR moved, by at most `per_race` for every [`RACE_SECS`].
pub fn step(vr: u32, before: u32, said: u32, raced: f64, per_race: f64) -> u32 {
    let budget = (raced.max(0.0) / RACE_SECS * per_race.max(0.0)).floor() as i64;
    let change = (i64::from(said) - i64::from(before)).clamp(-budget, budget);
    (i64::from(vr) + change).clamp(0, i64::from(MAX)) as u32
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS vr (
    user     TEXT    NOT NULL PRIMARY KEY,  -- the gamertag in lower case
    name     TEXT    NOT NULL,              -- the gamertag as the player writes it
    id       INTEGER NOT NULL,              -- the player's id in the game, made from the gamertag
    vr       INTEGER NOT NULL,              -- the VR here (see the module's notes); before version 1, the game's
    best     INTEGER NOT NULL,              -- the highest VR here
    searches INTEGER NOT NULL,              -- how often they looked for a worldwide race
    updated  INTEGER NOT NULL               -- when the last one was, in seconds since 1970
);";

/// Version 1: the server's own VR. Every player starts again at [`START`]; what their game said is kept in `claimed`.
fn migrate(db: &mut Connection) -> rusqlite::Result<()> {
    db.execute_batch(SCHEMA)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version < 1 {
        let tx = db.transaction()?;
        tx.execute_batch(&format!(
            "ALTER TABLE vr ADD COLUMN claimed     INTEGER NOT NULL DEFAULT 0; -- the VR their game said last
             ALTER TABLE vr ADD COLUMN raced       REAL    NOT NULL DEFAULT 0; -- seconds of racing since then
             ALTER TABLE vr ADD COLUMN raced_total REAL    NOT NULL DEFAULT 0; -- seconds of racing in all
             ALTER TABLE vr ADD COLUMN cut         INTEGER NOT NULL DEFAULT 0; -- searches whose change was cut short
             UPDATE vr SET claimed = vr, vr = {START}, best = {START};
             PRAGMA user_version = 1;"
        ))?;
        tx.commit()?;
    }
    Ok(())
}

/// `vr.db` for `server <args>` (`args` without the program): `DELUXEKARTMP_VR_DB` when set, else beside the
/// `server.toml` it reads: `server nex [config]`'s, or the data folder's (`--data`, `DELUXEKARTMP_DATA`, else
/// `deluxekartmp-data` beside the program) for `server host` and no arguments. None: a command without players.
pub fn file_for(
    args: &[String],
    env: impl Fn(&str) -> Option<String>,
    program_dir: Option<&Path>,
) -> Option<PathBuf> {
    let p = crate::PRODUCT;
    let var = |k: &str| env(&p.env(k)).filter(|v| !v.trim().is_empty());
    let command = args.first().map(String::as_str);
    if !matches!(command, None | Some("host" | "nex"))
        || args.iter().any(|a| a == "--help" || a == "-h")
    {
        return None;
    }
    if let Some(file) = var("VR_DB") {
        return Some(file.into());
    }
    if command == Some("nex") {
        let config = Path::new(args.get(1).map_or("config/server.toml", String::as_str));
        return Some(config.parent().unwrap_or(Path::new("")).join("vr.db"));
    }
    let flag = args
        .iter()
        .position(|a| a == "--data")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let data = flag.or_else(|| var("DATA")).map(PathBuf::from);
    Some(
        data.or_else(|| Some(program_dir?.join(format!("{}-data", p.id))))?
            .join("vr.db"),
    )
}

/// [`PER_RACE`], or `DELUXEKARTMP_VR_PER_RACE` when it is a number of 0 or more.
pub fn per_race(env: impl Fn(&str) -> Option<String>) -> f64 {
    env(&crate::PRODUCT.env("VR_PER_RACE"))
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(PER_RACE)
}

/// The store of `server <args>`. A file that cannot be opened is said on stderr, and the server runs without it.
pub fn for_command(args: &[String]) -> Option<Store> {
    let program = std::env::current_exe().ok();
    let env = |k: &str| std::env::var(k).ok();
    let file = file_for(args, env, program.as_deref().and_then(Path::parent))?;
    if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(folder);
    }
    let per_race = per_race(env);
    match Store::open_with(&file, per_race) {
        Ok(store) => {
            eprintln!("players' VR: {}, at most {per_race} a race", file.display());
            Some(store)
        }
        Err(e) => {
            // under systemd (JOURNAL_STREAM) "<3>" makes the line an error in the journal, so a check can find it
            let level = if std::env::var_os("JOURNAL_STREAM").is_some() {
                "<3>"
            } else {
                ""
            };
            eprintln!(
                "{level}ERROR players' VR is not kept: {} cannot be opened ({e})",
                file.display()
            );
            None
        }
    }
}

enum Job {
    /// A player's game said its VR.
    Said {
        name: String,
        id: u64,
        vr: u32,
        at: u64,
    },
    /// These players (gamertags) raced for so many seconds.
    Raced(Vec<String>, f64),
    /// Answered once every job sent before it is in the file.
    Flush(Sender<()>),
}

pub struct Store {
    writer: Mutex<Option<(Sender<Job>, JoinHandle<()>)>>,
}

impl Store {
    /// The file at `path`, made when missing, with [`PER_RACE`].
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_with(path, PER_RACE)
    }

    /// The file at `path`, made when missing: a game's VR moves here by at most `per_race` a race.
    pub fn open_with(path: &Path, per_race: f64) -> Result<Self, Box<dyn std::error::Error>> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        migrate(&mut db)?;
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("vr-writer".into())
            .spawn(move || write(db, rx, per_race))?;
        Ok(Self {
            writer: Mutex::new(Some((tx, handle))),
        })
    }

    fn send(&self, job: Job) -> bool {
        let writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        writer.as_ref().is_some_and(|(tx, _)| tx.send(job).is_ok())
    }

    /// `name`'s game said this VR just now.
    pub fn saw(&self, name: &str, id: u64, vr: u32) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.send(Job::Said {
            name: name.to_owned(),
            id,
            vr,
            at,
        });
    }

    /// These players (gamertags) raced worldwide, with somebody, for `secs` seconds.
    pub fn raced(&self, names: Vec<String>, secs: f64) {
        if !names.is_empty() && secs.is_finite() && secs > 0.0 {
            self.send(Job::Raced(names, secs));
        }
    }

    /// Wait until everything so far is in the file.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.send(Job::Flush(done)) {
            let _ = wait.recv();
        }
    }
}

/// Whatever was seen is in the file once the store is gone.
impl Drop for Store {
    fn drop(&mut self) {
        if let Some((tx, handle)) = self
            .writer
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            drop(tx);
            let _ = handle.join();
        }
    }
}

/// A game said its VR: a new player starts at [`START`]; anyone else moves by [`step`].
fn said(
    tx: &Transaction<'_>,
    name: &str,
    id: u64,
    claim: u32,
    at: u64,
    per_race: f64,
) -> rusqlite::Result<()> {
    let user = name.to_ascii_lowercase();
    let row: Option<(u32, u32, f64)> = tx
        .query_row(
            "SELECT vr, claimed, raced FROM vr WHERE user = ?1",
            [&user],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((vr, before, raced)) = row else {
        tx.execute(
            "INSERT INTO vr (user, name, id, vr, best, searches, updated, claimed) VALUES (?1, ?2, ?3, ?4, ?4, 1, ?5, ?6)",
            params![user, name, id as i64, START, at as i64, claim],
        )?;
        return Ok(());
    };
    let new = step(vr, before, claim, raced, per_race);
    let wanted = i64::from(claim) - i64::from(before);
    let took = i64::from(new) - i64::from(vr);
    let cut = took != wanted && new != 0 && new != MAX;
    if cut {
        eprintln!("VR: {name}'s game said {claim} ({wanted:+}) after {raced:.0} s of racing: {took:+} taken, {new} here");
    }
    tx.execute(
        "UPDATE vr SET name = ?2, id = ?3, vr = ?4, best = max(best, ?4), searches = searches + 1, updated = ?5,
                       claimed = ?6, raced = 0, cut = cut + ?7
         WHERE user = ?1",
        params![user, name, id as i64, new, at as i64, claim, i64::from(cut)],
    )?;
    Ok(())
}

fn write(mut db: Connection, jobs: Receiver<Job>, per_race: f64) {
    let save = |db: &mut Connection, batch: &[Job]| -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        for job in batch {
            match job {
                Job::Said { name, id, vr, at } => said(&tx, name, *id, *vr, *at, per_race)?,
                Job::Raced(names, secs) => {
                    let mut q = tx.prepare_cached(
                        "UPDATE vr SET raced = raced + ?2, raced_total = raced_total + ?2 WHERE user = ?1",
                    )?;
                    for name in names {
                        q.execute(params![name.to_ascii_lowercase(), secs])?;
                    }
                }
                Job::Flush(_) => {}
            }
        }
        tx.commit()
    };
    // Whatever waits is written in one transaction, in the order it came.
    while let Ok(first) = jobs.recv() {
        let batch: Vec<Job> = std::iter::once(first).chain(jobs.try_iter()).collect();
        if let Err(e) = save(&mut db, &batch) {
            eprintln!("players' VR: {} change(s) not saved: {e}", batch.len());
        }
        for job in batch {
            if let Job::Flush(done) = job {
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(test: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("deluxekartmp-vr-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// (vr, best, claimed, raced, cut, searches) of `user`.
    fn row(file: &Path, user: &str) -> (u32, u32, u32, f64, u32, u32) {
        let db = Connection::open(file).unwrap();
        db.query_row(
            "SELECT vr, best, claimed, raced, cut, searches FROM vr WHERE user = ?1",
            [user],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap()
    }

    #[test]
    fn a_change_is_taken_up_to_what_the_racing_allows() {
        assert_eq!(step(1000, 1000, 1030, 0.0, 60.0), 1000, "no race seen");
        assert_eq!(
            step(1000, 1000, 99_999, 100.0, 60.0),
            1060,
            "one race's worth"
        );
        assert_eq!(step(1000, 1000, 1030, 100.0, 60.0), 1030);
        assert_eq!(
            step(1000, 1000, 998, 30.0, 60.0),
            998,
            "a dropped race (live, 2026-12-15)"
        );
        assert_eq!(step(1500, 3000, 1000, 250.0, 60.0), 1350, "losses too");
        assert_eq!(step(20, 900, 1, 10_000.0, 60.0), 0);
        assert_eq!(step(MAX - 5, 1000, 2000, 10_000.0, 60.0), MAX);
        assert_eq!(
            step(1000, 1000, 2000, 1e9, 0.0),
            1000,
            "0 a race: nothing moves"
        );
    }

    #[test]
    fn the_vr_here_follows_the_game_within_its_races() {
        let folder = folder("follow");
        let file = folder.join("vr.db");
        let id = 5_225_119_194_951_112_798;
        {
            let store = Store::open(&file).unwrap();
            store.saw("Ana", 1 << 32, 99_999); // whatever it says, a newcomer starts at 1000
            store.saw("Bia", id, 1000);
            store.raced(vec!["ANA".into(), "bia".into(), "Cid".into()], 150.0); // Cid never searched: nobody
            store.saw("Ana", 1 << 32, 99_999); // the same: nothing claimed
            store.saw("bia", id, 1040);
            store.flush();
            assert_eq!(row(&file, "ana"), (1000, 1000, 99_999, 0.0, 0, 2));
            assert_eq!(row(&file, "bia"), (1040, 1040, 1040, 0.0, 0, 2));
            store.raced(vec!["Ana".into()], 100.0);
            store.saw("Ana", 1 << 32, 99_999 - 1); // a loss, honest or not
            store.raced(vec!["Bia".into()], 100.0);
            store.saw("Bia", id, 5000);
        }
        assert_eq!(row(&file, "ana"), (999, 1000, 99_998, 0.0, 0, 3));
        assert_eq!(
            row(&file, "bia"),
            (1100, 1100, 5000, 0.0, 1, 3),
            "cut to one race"
        );
        let db = Connection::open(&file).unwrap();
        let total: f64 = db
            .query_row("SELECT raced_total FROM vr WHERE user = 'ana'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(total, 250.0);
        assert!(db
            .query_row("SELECT 1 FROM vr WHERE user = 'cid'", [], |_| Ok(()))
            .optional()
            .unwrap()
            .is_none());
        drop(db);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A file of 0.3.0: what the games said becomes `claimed`, and everyone starts again at 1000 here.
    #[test]
    fn an_older_file_starts_everyone_again() {
        let folder = folder("migrate");
        let file = folder.join("vr.db");
        {
            let db = Connection::open(&file).unwrap();
            db.execute_batch(SCHEMA).unwrap();
            db.execute_batch(
                "INSERT INTO vr VALUES ('ana', 'Ana', 1, 99999, 99999, 3, 10);
                 INSERT INTO vr VALUES ('bia', 'Bia', 2, 998, 1000, 5, 11);",
            )
            .unwrap();
        }
        {
            let store = Store::open(&file).unwrap();
            store.raced(vec!["ana".into()], 100.0);
            store.saw("Ana", 1, 99_999);
        }
        assert_eq!(row(&file, "ana"), (1000, 1000, 99_999, 0.0, 0, 4));
        assert_eq!(row(&file, "bia"), (1000, 1000, 998, 0.0, 0, 5));
        // opened again: no second reset
        {
            let store = Store::open(&file).unwrap();
            store.raced(vec!["bia".into()], 100.0);
            store.saw("Bia", 2, 1010);
        }
        assert_eq!(row(&file, "bia").0, 1012);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_ceiling_can_be_set() {
        let set = |v: &'static str| {
            move |k: &str| (k == "DELUXEKARTMP_VR_PER_RACE").then(|| v.to_owned())
        };
        assert_eq!(per_race(|_| None), PER_RACE);
        assert_eq!(per_race(set(" 90 ")), 90.0);
        for bad in ["-1", "x", "NaN", "inf"] {
            assert_eq!(per_race(set(bad)), PER_RACE, "{bad}");
        }
    }

    #[test]
    fn the_file_is_beside_the_config() {
        let of = |args: &[&str], set: Option<(&str, &str)>| {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            let env = |k: &str| set.filter(|(key, _)| *key == k).map(|(_, v)| v.to_owned());
            file_for(&args, env, Some(Path::new("bin")))
        };
        let path = |p: &[&str]| Some(p.iter().collect::<PathBuf>());
        assert_eq!(
            of(&["nex", "etc/server.toml"], None),
            path(&["etc", "vr.db"])
        );
        assert_eq!(of(&[], None), path(&["bin", "deluxekartmp-data", "vr.db"]));
        assert_eq!(of(&["host", "--data", "d"], None), path(&["d", "vr.db"]));
        assert_eq!(
            of(&["host"], Some(("DELUXEKARTMP_DATA", "e"))),
            path(&["e", "vr.db"])
        );
        assert_eq!(
            of(&["nex"], Some(("DELUXEKARTMP_VR_DB", "x.db"))),
            path(&["x.db"])
        );
        assert_eq!(of(&["seat", "etc/server.toml"], None), None);
        assert_eq!(of(&["host", "--help"], None), None);
    }
}
