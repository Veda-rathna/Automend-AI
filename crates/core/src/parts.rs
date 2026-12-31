//! Parts check: were the parts inside this PC swapped?
//!
//! One rule shapes this file: a false "changed" is worse than ten "can't
//! tell". "Changed" needs a reliable serial number on both sides, read in the
//! same way, the same in every reading, and confirmed after a restart.

use crate::pc::{Pc, PcError, PcResult, Stop};
use base64::{prelude::BASE64_STANDARD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Drive,
    Memory,
    Motherboard,
    Wifi,
    Battery,
    Screen,
    Processor,
    Graphics,
}

impl Kind {
    const ALL: [Kind; 8] = [
        Kind::Drive,
        Kind::Memory,
        Kind::Motherboard,
        Kind::Battery,
        Kind::Wifi,
        Kind::Screen,
        Kind::Processor,
        Kind::Graphics,
    ];
    pub fn plain(self) -> &'static str {
        match self {
            Kind::Drive => "Storage drive",
            Kind::Memory => "Memory",
            Kind::Motherboard => "Motherboard",
            Kind::Wifi => "Network part",
            Kind::Battery => "Battery",
            Kind::Screen => "Screen",
            Kind::Processor => "Processor",
            Kind::Graphics => "Graphics",
        }
    }
}

/// One part as the system reports it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Part {
    pub kind: Kind,
    /// Maker and model, for people. Never proof of anything.
    pub name: String,
    /// The serial number, if the system gave a usable one.
    pub serial: Option<String>,
    /// How the number was read. Numbers read in different ways, for example
    /// through another storage driver, are not compared.
    pub how: String,
}

impl Part {
    pub fn new(kind: Kind, name: &str, serial: &str, how: &str) -> Self {
        Self {
            kind,
            name: name.split_whitespace().collect::<Vec<_>>().join(" "),
            serial: usable(serial),
            how: how.into(),
        }
    }
}

/// Upper case without spaces and punctuation, or `None` for the filler that
/// many makers leave in.
fn usable(raw: &str) -> Option<String> {
    let s: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    const FILLER: [&str; 16] = [
        "FILLED",
        "DEFAULT",
        "SERIAL",
        "NONE",
        "UNKNOWN",
        "INVALID",
        "NOTAVAIL",
        "NOTSPEC",
        "NOTAPPLIC",
        "OEM",
        "SAMPLE",
        "EMPTY",
        "12345678",
        "0123456",
        "UNDEFINED",
        "ABCDEF",
    ];
    let mut kinds: Vec<char> = s.chars().collect();
    kinds.sort();
    kinds.dedup();
    let zeros = s.chars().filter(|c| matches!(c, '0' | 'F')).count();
    let filler = s.len() < 5
        || kinds.len() < 3
        || zeros * 5 > s.len() * 4
        || FILLER.iter().any(|f| s.contains(f));
    (!filler).then_some(s)
}

/// The same number, allowing for drivers that swap letter pairs or cut it off.
fn same_serial(a: &str, b: &str) -> bool {
    let swapped = |s: &str| -> String {
        s.as_bytes()
            .chunks(2)
            .flat_map(|c| c.iter().rev())
            .map(|b| *b as char)
            .collect()
    };
    let near = |a: &str, b: &str| {
        a == b || (a.len().min(b.len()) >= 6 && (a.contains(b) || b.contains(a)))
    };
    near(a, b) || near(&swapped(a), b)
}

/// Reads the parts several times and keeps a number only when every reading
/// agrees and no two parts share it.
pub fn read(pc: &dyn Pc, stop: &Stop, pause: Duration) -> PcResult<Vec<Part>> {
    let mut parts = pc.parts(stop)?;
    for _ in 0..2 {
        let until = Instant::now() + pause;
        while Instant::now() < until {
            if stop.is_set() {
                return Err(PcError::Stopped);
            }
            std::thread::sleep(Duration::from_millis(50).min(pause));
        }
        parts = agree(&parts, &pc.parts(stop)?);
    }
    let all: Vec<_> = parts.iter().map(|p| (p.kind, p.serial.clone())).collect();
    for p in &mut parts {
        let twins = all
            .iter()
            .filter(|(k, s)| *k == p.kind && s.is_some() && *s == p.serial)
            .count();
        if twins > 1 {
            p.serial = None;
        }
    }
    parts.sort();
    Ok(parts)
}

/// Keeps every part of the first reading, but drops numbers that the second
/// reading does not confirm.
fn agree(first: &[Part], second: &[Part]) -> Vec<Part> {
    let mut out: Vec<Part> = first
        .iter()
        .map(|p| {
            let sure = second
                .iter()
                .any(|q| q.kind == p.kind && q.serial == p.serial && q.how == p.how);
            Part {
                serial: p.serial.clone().filter(|_| sure),
                ..p.clone()
            }
        })
        .collect();
    // A part that shows up only later still exists, but its number is not
    // proven yet.
    for k in Kind::ALL {
        let have = out.iter().filter(|p| p.kind == k).count();
        let now: Vec<_> = second.iter().filter(|p| p.kind == k).collect();
        for p in now.iter().skip(have) {
            out.push(Part {
                serial: None,
                ..(*p).clone()
            });
        }
    }
    out
}

/// The part list as it was before a repair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    /// Milliseconds since 1970.
    pub time: u64,
    pub pc: String,
    /// The numbers were the same again after a restart.
    pub restarted: bool,
    pub parts: Vec<Part>,
}

/// First half of a record: waits on the PC until the restart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub time: u64,
    pub pc: String,
    /// When the system last started, in seconds since 1970.
    pub started: u64,
    pub parts: Vec<Part>,
}

impl Pending {
    pub fn restarted(&self, started_now: u64) -> bool {
        // The clock can drift by a few seconds, so ask for a clear difference.
        started_now > self.started + 60
    }

    pub fn finish(self, now: Vec<Part>, started_now: u64) -> Record {
        Record {
            version: 1,
            time: self.time,
            restarted: self.restarted(started_now),
            parts: agree(&self.parts, &now),
            pc: self.pc,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Same,
    Changed,
    CantTell,
    NotFound,
    /// Was not there before.
    Added,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub kind: Kind,
    pub kind_name: String,
    pub before: String,
    pub now: String,
    pub answer: Answer,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub time: u64,
    pub pc: String,
    /// Every reliable number differs: most likely the record of another PC.
    pub other_pc: bool,
    pub lines: Vec<Line>,
}

pub fn compare(record: &Record, now: &[Part]) -> Report {
    let mut lines = vec![];
    for kind in Kind::ALL {
        let mut old: Vec<&Part> = record.parts.iter().filter(|p| p.kind == kind).collect();
        let mut new: Vec<&Part> = now.iter().filter(|p| p.kind == kind).collect();
        let mut add = |before: &str, now: &str, answer, note: &str| {
            lines.push(Line {
                kind,
                kind_name: kind.plain().into(),
                before: before.into(),
                now: now.into(),
                answer,
                note: note.into(),
            })
        };
        // Same number first, wherever the part sits now.
        old.retain(|o| {
            let hit = new.iter().position(|n| match (&o.serial, &n.serial) {
                (Some(a), Some(b)) => same_serial(a, b),
                _ => false,
            });
            if let Some(i) = hit {
                let n = new.remove(i);
                add(
                    &o.name,
                    &n.name,
                    Answer::Same,
                    "Its serial number is the same.",
                );
            }
            hit.is_none()
        });
        for o in old {
            // The closest candidate: the same model, or else any of its kind.
            let i = new
                .iter()
                .position(|n| n.name == o.name)
                .or((!new.is_empty()).then_some(0));
            let Some(i) = i else {
                add(&o.name, "", Answer::NotFound, "The PC doesn't list this part right now. That can be a loose cable or a setting. Restart the PC and check again.");
                continue;
            };
            let n = new.remove(i);
            let both = o.serial.is_some() && n.serial.is_some();
            if both && o.how == n.how && record.restarted {
                add(
                    &o.name,
                    &n.name,
                    Answer::Changed,
                    "This part is different from before. Its serial number is not the same.",
                );
            } else {
                let why = if both && o.how != n.how {
                    "Windows now reads this number in another way, so the two can't be compared."
                } else if both {
                    "The number looks different, but the record was not confirmed with a restart. So this is no proof."
                } else if o.name != n.name {
                    "This part gives no reliable serial number, and its name looks different. Compare it with your photos or your bill."
                } else {
                    "It is the same model, but this part gives no reliable serial number."
                };
                add(&o.name, &n.name, Answer::CantTell, why);
            }
        }
        for n in new {
            add(
                "",
                &n.name,
                Answer::Added,
                "This part was not on the list before.",
            );
        }
    }
    let count = |a| lines.iter().filter(|l| l.answer == a).count();
    Report {
        time: record.time,
        pc: record.pc.clone(),
        other_pc: count(Answer::Same) == 0 && count(Answer::Changed) >= 2,
        lines,
    }
}

// ---- The locked file ----

#[derive(Serialize, Deserialize)]
struct File {
    automend_parts_record: u32,
    /// Not secret, but protected against edits together with the content.
    saved: u64,
    nonce: String,
    data: String,
}

/// 160 random bits, written without letters that look alike.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKMNPQRSTVWXYZ0123456789";

fn cipher(key: &str) -> Result<XChaCha20Poly1305, String> {
    let k: String = key
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        // The usual misreadings of a handwritten key.
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            'U' => 'V',
            c => c,
        })
        .collect();
    if k.len() != 32 {
        return Err("The recovery key has 32 letters and numbers. Please check it.".into());
    }
    let hash = Sha256::new()
        .chain_update(b"AutoMend parts record 1\0")
        .chain_update(k)
        .finalize();
    XChaCha20Poly1305::new_from_slice(&hash).map_err(|e| e.to_string())
}

/// Locks a record. Returns the file's text and the only key that opens it.
pub fn lock(record: &Record) -> Result<(String, String), String> {
    let mut random = [0u8; 32 + 24];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let (k, nonce) = random.split_at(32);
    let letters: Vec<u8> = k.iter().map(|b| LETTERS[usize::from(b % 32)]).collect();
    let key = letters
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-");
    let nonce: [u8; 24] = nonce.try_into().map_err(|_| "random numbers failed")?;
    let plain = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    let data = cipher(&key)?
        .encrypt(
            &nonce.into(),
            Payload {
                msg: &plain,
                aad: &record.time.to_be_bytes(),
            },
        )
        .map_err(|e| e.to_string())?;
    let file = File {
        automend_parts_record: 1,
        saved: record.time,
        nonce: BASE64_STANDARD.encode(nonce),
        data: BASE64_STANDARD.encode(data),
    };
    Ok((
        serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
        key,
    ))
}

pub fn unlock(file: &str, key: &str) -> Result<Record, String> {
    let not_ours = || "This is not a parts record from AutoMend.".to_string();
    let f: File = serde_json::from_str(file).map_err(|_| not_ours())?;
    if f.automend_parts_record != 1 {
        return Err("This record was made by a newer AutoMend. Please update the app.".into());
    }
    let nonce: [u8; 24] = BASE64_STANDARD
        .decode(&f.nonce)
        .ok()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(not_ours)?;
    let data = BASE64_STANDARD.decode(&f.data).map_err(|_| not_ours())?;
    let plain = cipher(key)?
        .decrypt(
            &nonce.into(),
            Payload {
                msg: &data,
                aad: &f.saved.to_be_bytes(),
            },
        )
        .map_err(|_| "The key doesn't fit this record, or the file was changed.".to_string())?;
    serde_json::from_slice(&plain).map_err(|_| not_ours())
}

/// When the system last started, in seconds since 1970.
pub fn system_started() -> u64 {
    sysinfo::System::boot_time()
}

/// A made-up repair visit, so people can see what the answer looks like.
pub fn example() -> Report {
    let pc = Arc::new(crate::sim::SimPc::new(crate::sim::Fault::None));
    let stop = Stop::default();
    let before = read(pc.as_ref(), &stop, Duration::ZERO).unwrap_or_default();
    let record = Record {
        version: 1,
        time: crate::now_ms() - 3 * 86_400_000,
        pc: "Practice laptop".into(),
        restarted: true,
        parts: before,
    };
    pc.swap(Kind::Drive, "Practice SSD 512GB", "S7XZNF0T112233");
    let now = read(pc.as_ref(), &stop, Duration::ZERO).unwrap_or_default();
    compare(&record, &now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filler_numbers_are_not_numbers() {
        for s in [
            "",
            " ",
            "0",
            "00000000",
            "FFFFFFFF",
            "To Be Filled By O.E.M.",
            "Default string",
            "None",
            "123456789",
            "0123456789ABCDEF",
            "Not Specified",
            "SerNum00 serial",
            "11111111",
            "1212121212",
            "00000001",
            "N/A",
            "0000_0000_0000_0000.",
        ] {
            assert_eq!(usable(s), None, "{s}");
        }
        assert_eq!(usable(" S5GX-NF0R 71 "), Some("S5GXNF0R71".into()));
    }

    #[test]
    fn the_same_number_in_another_dress() {
        assert!(same_serial("S5GXNF0R71", "5SXGFNR017"));
        assert!(same_serial("S5GXNF0R71", "S5GXNF0R"));
        assert!(!same_serial("S5GXNF0R71", "S5GXNF0R72"));
    }

    #[test]
    fn a_locked_record_opens_only_with_its_key_and_unchanged() {
        let r = Record {
            version: 1,
            time: 1_700_000_000_000,
            pc: "Test".into(),
            restarted: true,
            parts: vec![Part::new(Kind::Drive, "SSD", "S5GXNF0R71", "nvme")],
        };
        let (file, key) = lock(&r).unwrap();
        assert_eq!(key.len(), 39);
        assert!(!file.contains("S5GXNF0R71"));
        assert_eq!(unlock(&file, &key).unwrap(), r);
        let sloppy = key
            .to_lowercase()
            .replace('-', " ")
            .replace('0', "o")
            .replace('1', "l");
        assert_eq!(unlock(&file, &sloppy).unwrap(), r);
        let (_, other) = lock(&r).unwrap();
        assert!(unlock(&file, &other).is_err());
        assert!(unlock(&file.replace("1700000000000", "1700000000001"), &key).is_err());
        assert!(unlock(&file, "short").is_err());
        assert!(unlock("{}", &key).is_err());
    }
}
