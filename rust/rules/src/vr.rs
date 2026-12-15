//! Every player's VR, in a SQLite file of this server's own (`vr.db`, next to its `server.toml`).
//!
//! The game works the VR out by itself after each race and keeps it in the player's save (a new player has 1000). It
//! tells the server when it looks for a worldwide race; the server writes that down. So a row is as new as the
//! player's last search, and it is the word of their game: good for showing, not for deciding anything.
//!
//! Changes reach the file on a thread of its own: a player's search never waits for the disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

/// Above any VR the game shows.
pub const MAX: u32 = 99_999;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS vr (
    user     TEXT    NOT NULL PRIMARY KEY,  -- the gamertag in lower case
    name     TEXT    NOT NULL,              -- the gamertag as the player writes it
    id       INTEGER NOT NULL,              -- the player's id in the game, made from the gamertag
    vr       INTEGER NOT NULL,              -- the VR of their last search
    best     INTEGER NOT NULL,              -- the highest one seen
    searches INTEGER NOT NULL,              -- how often they looked for a worldwide race
    updated  INTEGER NOT NULL               -- when the last one was, in seconds since 1970
);";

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

/// The store of `server <args>`. A file that cannot be opened is said on stderr, and the server runs without it.
pub fn for_command(args: &[String]) -> Option<Store> {
    let program = std::env::current_exe().ok();
    let file = file_for(
        args,
        |k| std::env::var(k).ok(),
        program.as_deref().and_then(Path::parent),
    )?;
    if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(folder);
    }
    match Store::open(&file) {
        Ok(store) => {
            eprintln!("players' VR: {}", file.display());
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

struct Seen {
    name: String,
    id: u64,
    vr: u32,
    at: u64,
}

pub struct Store {
    writer: Mutex<Option<(Sender<Seen>, JoinHandle<()>)>>,
}

impl Store {
    /// The file at `path`, made when missing.
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("vr-writer".into())
            .spawn(move || write(db, rx))?;
        Ok(Self {
            writer: Mutex::new(Some((tx, handle))),
        })
    }

    /// `name`'s game said this VR just now.
    pub fn saw(&self, name: &str, id: u64, vr: u32) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((tx, _)) = writer.as_ref() {
            let _ = tx.send(Seen {
                name: name.to_owned(),
                id,
                vr,
                at,
            });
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

fn write(mut db: Connection, seen: Receiver<Seen>) {
    let save = |db: &mut Connection, rows: &[Seen]| -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        for s in rows {
            tx.prepare_cached(
                "INSERT INTO vr (user, name, id, vr, best, searches, updated) VALUES (?1, ?2, ?3, ?4, ?4, 1, ?5)
                 ON CONFLICT (user) DO UPDATE SET name = ?2, id = ?3, vr = ?4, best = max(best, ?4),
                                                  searches = searches + 1, updated = ?5",
            )?
            .execute(params![s.name.to_ascii_lowercase(), s.name, s.id as i64, s.vr, s.at as i64])?;
        }
        tx.commit()
    };
    // Whatever waits is written in one transaction.
    while let Ok(first) = seen.recv() {
        let rows: Vec<Seen> = std::iter::once(first).chain(seen.try_iter()).collect();
        if let Err(e) = save(&mut db, &rows) {
            eprintln!("the VR of {} player(s) was not saved: {e}", rows.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vr_outlives_the_server() {
        let folder = std::env::temp_dir().join(format!("deluxekartmp-vr-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("vr.db");
        let id = 5_225_119_194_951_112_798;
        {
            let store = Store::open(&file).unwrap();
            store.saw("Ana", 1 << 32, 1000);
            store.saw("Bia", id, 1006);
        }
        {
            let store = Store::open(&file).unwrap();
            store.saw("bia", id, 990);
        }
        let db = Connection::open(&file).unwrap();
        let row = |user: &str| {
            db.query_row(
                "SELECT name, id, vr, best, searches FROM vr WHERE user = ?1",
                [user],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, u32>(2)?,
                        r.get::<_, u32>(3)?,
                        r.get::<_, u32>(4)?,
                    ))
                },
            )
            .unwrap()
        };
        assert_eq!(row("ana"), ("Ana".into(), 1 << 32, 1000, 1000, 1));
        assert_eq!(row("bia"), ("bia".into(), id as i64, 990, 1006, 2));
        drop(db);
        std::fs::remove_dir_all(&folder).unwrap();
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
