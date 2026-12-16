use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> String {
    let mut h = [
        0x6a09e667u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let bits = (data.len() as u64) * 8;
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_be_bytes());
    let (chunks, remainder) = m.as_chunks::<64>();
    debug_assert!(remainder.is_empty());
    for c in chunks {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c2, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add((e & f) ^ ((!e) & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c2) ^ (b & c2));
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c2;
            c2 = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (idx, val) in [a, b, c2, d, e, f, g, hh].iter().enumerate() {
            h[idx] = h[idx].wrapping_add(*val);
        }
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

#[derive(Clone)]
pub struct Block {
    pub seq: u64,
    pub ts: String,
    pub core: usize,
    pub task: String,
    pub evt: String,
    pub pay: String,
    pub prev: String,
    pub hash: String,
}
#[derive(Clone)]
pub struct Logger {
    tx: Sender<(u128, usize, String, String, String)>,
}
impl Logger {
    pub fn log(&self, core: usize, task: &str, evt: &str, pay: String) {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        let _ = self.tx.send((ts, core, task.into(), evt.into(), pay));
    }
}

pub fn start_logger(db: PathBuf) -> (Logger, JoinHandle<Vec<Block>>) {
    let (tx, rx) = mpsc::channel::<(u128, usize, String, String, String)>();
    let h = thread::spawn(move || {
        let _ = Command::new("sqlite3").arg(&db).arg("CREATE TABLE IF NOT EXISTS chain(seq INT PRIMARY KEY, ts TEXT, core INT, task TEXT, evt TEXT, pay TEXT, prev TEXT, hash TEXT);").output();
        let mut all = load_db(&db).unwrap_or_default();
        let mut added = Vec::new();
        while let Ok((ts, core, task, evt, pay)) = rx.recv() {
            let seq = all.len() as u64 + 1;
            let prev = all
                .last()
                .map(|b| b.hash.clone())
                .unwrap_or_else(|| "0".repeat(64));
            let hash = sha256(
                format!("{}|{}|{}|{}|{}|{}|{}", seq, ts, core, task, evt, pay, prev).as_bytes(),
            );
            let b = Block {
                seq,
                ts: ts.to_string(),
                core,
                task,
                evt,
                pay,
                prev,
                hash,
            };
            all.push(b.clone());
            added.push(b);
        }
        if !added.is_empty() {
            let mut sql = String::from("BEGIN;");
            for b in &added {
                sql.push_str(&format!(
                    "INSERT INTO chain VALUES({},'{}',{},'{}','{}','{}','{}','{}');",
                    b.seq,
                    b.ts,
                    b.core,
                    b.task,
                    b.evt,
                    b.pay.replace('\'', "''"),
                    b.prev,
                    b.hash
                ));
            }
            sql.push_str("COMMIT;");
            let _ = Command::new("sqlite3").arg(&db).arg(&sql).output();
        }
        all
    });
    (Logger { tx }, h)
}

pub fn load_db(db: &Path) -> Result<Vec<Block>, String> {
    if !db.exists() {
        return Ok(Vec::new());
    }
    let out = Command::new("sqlite3")
        .arg("-separator")
        .arg("\x1f")
        .arg(db)
        .arg("SELECT * FROM chain ORDER BY seq;")
        .output()
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let c: Vec<&str> = line.split('\x1f').collect();
        if c.len() == 8 {
            res.push(Block {
                seq: c[0].parse().unwrap_or(0),
                ts: c[1].into(),
                core: c[2].parse().unwrap_or(0),
                task: c[3].into(),
                evt: c[4].into(),
                pay: c[5].into(),
                prev: c[6].into(),
                hash: c[7].into(),
            });
        }
    }
    Ok(res)
}

pub fn verify_db(blocks: &[Block]) -> Result<(usize, String), String> {
    let mut prev = "0".repeat(64);
    for (i, b) in blocks.iter().enumerate() {
        if b.seq != (i as u64 + 1) || b.prev != prev {
            return Err(format!("Link broken at seq {}", b.seq));
        }
        let h = sha256(
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                b.seq, b.ts, b.core, b.task, b.evt, b.pay, b.prev
            )
            .as_bytes(),
        );
        if h != b.hash {
            return Err(format!("Tamper at seq {}", b.seq));
        }
        prev = b.hash.clone();
    }
    Ok((blocks.len(), prev))
}

pub fn export_cert(blocks: &[Block]) -> PathBuf {
    let (_, root) = verify_db(blocks).unwrap_or((0, "ERR".into()));
    let json = format!(
        "{{\"engine\":\"ARTOS v4.0\",\"blocks\":{},\"root_hash\":\"{}\"}}\n",
        blocks.len(),
        root
    );
    let p = if Path::new("/sdcard/Download").exists() {
        PathBuf::from("/sdcard/Download/ARTOS_ChainCert.json")
    } else {
        PathBuf::from("ARTOS_ChainCert.json")
    };
    let _ = fs::write(&p, json);
    p
}

pub fn inspect_db(db: &Path, filter: Option<&str>) -> Result<(), String> {
    let blocks = load_db(db)?;
    let (total, root) = verify_db(&blocks)?;
    println!(
        "=== ARTOS PROVENANCE DB INSPECTOR ({} blocks | Root: {}...) ===",
        total,
        &root[..16]
    );
    let mut shown = 0usize;
    for b in &blocks {
        if let Some(f) = filter {
            if !b.evt.eq_ignore_ascii_case(f) && !b.task.eq_ignore_ascii_case(f) {
                continue;
            }
        }
        println!(
            "#{:03} [Core {}] {:<14} | {:<10} | {} | hash={}..",
            b.seq,
            b.core,
            b.task,
            b.evt,
            b.pay,
            &b.hash[..12]
        );
        shown += 1;
    }
    println!("Displayed {} matching event(s).", shown);
    Ok(())
}
