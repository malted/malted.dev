use rusqlite::{Connection, Result};
use std::io::BufRead;
use std::sync::mpsc::{Sender, channel};

pub fn start(path: &str) {
    let mut conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS access (
             raw    TEXT NOT NULL,
             ts     REAL    GENERATED ALWAYS AS (json_extract(raw, '$.ts')),
             ip     TEXT    GENERATED ALWAYS AS (json_extract(raw, '$.request.client_ip')),
             host   TEXT    GENERATED ALWAYS AS (json_extract(raw, '$.request.host')),
             uri    TEXT    GENERATED ALWAYS AS (json_extract(raw, '$.request.uri')),
             status INTEGER GENERATED ALWAYS AS (json_extract(raw, '$.status'))
         );
         CREATE INDEX IF NOT EXISTS access_ts ON access(ts);

         CREATE TABLE IF NOT EXISTS location (
             raw     TEXT NOT NULL,
             ts      REAL NOT NULL DEFAULT (unixepoch('subsec')),
             lat     REAL GENERATED ALWAYS AS (json_extract(raw, '$.lat')),
             lng     REAL GENERATED ALWAYS AS (json_extract(raw, '$.lng')),
             city    TEXT GENERATED ALWAYS AS (json_extract(raw, '$.city')),
             state   TEXT GENERATED ALWAYS AS (json_extract(raw, '$.state')),
             country TEXT GENERATED ALWAYS AS (json_extract(raw, '$.country'))
         );
         CREATE INDEX IF NOT EXISTS location_ts ON location(ts);",
    )
    .unwrap();

    let (tx_access, rx_access) = channel();
    let (tx_location, rx_location) = channel::<String>();

    std::thread::spawn(move || {
        let l = std::net::TcpListener::bind("0.0.0.0:5140").unwrap();

        for stream in l.incoming().flatten() {
            let tx_access_clone = tx_access.clone();
            std::thread::spawn(move || {
                for line in std::io::BufReader::new(stream)
                    .lines()
                    .map_while(Result::ok)
                {
                    let _ = tx_access_clone.send(line);
                }
            });
        }
    });

    std::thread::spawn(move || -> rusqlite::Result<()> {
        while let Ok(first) = rx_access.recv() {
            let t = conn.transaction()?;
            {
                let mut ins = t.prepare_cached("INSERT INTO access (raw) VALUES (?1)")?;
                ins.execute([first])?;
                for line in rx_access.try_iter() {
                    ins.execute([line])?;
                }
            }
            t.commit()?;
        }

        Ok(())
    });

    let p = path.to_owned();
    std::thread::spawn(move || -> rusqlite::Result<()> {
        let mut conn2 = Connection::open(p).unwrap();

        while let Ok(first) = rx_location.recv() {
            let t = conn2.transaction()?;
            {
                let mut ins = t.prepare_cached("INSERT INTO location (raw) VALUES (?1)")?;
                ins.execute([first])?;
                for line in rx_location.try_iter() {
                    ins.execute([line])?;
                }
            }
            t.commit()?;
        }

        Ok(())
    });

    crate::LOCATION_TX
        .set(tx_location)
        .expect("do not call db::start more than once");
}
