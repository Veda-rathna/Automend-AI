//! Upgrade checker: what is worth buying, and will it fit?
//!
//! Facts come from this PC, from the maker's own page that the user pasted, or
//! from dated price pages. Fixed rules compare them. No AI is involved, so no
//! specification can be made up. A missing fact never becomes a yes.

use crate::service::{self, Prices, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stick {
    pub gb: u32,
    /// "DDR4", "LPDDR5" and so on, when the PC says so.
    pub ddr: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drive {
    pub name: String,
    /// "HDD", "SSD" or empty.
    pub kind: String,
    pub bus: String,
    pub gb: u32,
    /// The system starts from this drive.
    pub system: bool,
}

/// What this PC says about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Specs {
    pub laptop: Option<bool>,
    pub maker: String,
    pub model: String,
    pub processor: String,
    pub graphics: Vec<String>,
    pub sticks: Vec<Stick>,
    pub drives: Vec<Drive>,
    pub free_percent: Option<u64>,
    pub memory_percent: Option<u64>,
    pub battery_percent: Option<u64>,
}

impl Specs {
    pub fn from_reading(v: &Value) -> Option<Self> {
        serde_json::from_value(v.clone()).ok()
    }
    fn total(&self) -> u32 {
        self.sticks.iter().map(|s| s.gb).sum()
    }
    /// The memory type, only if every stick agrees.
    fn ddr(&self) -> Option<&str> {
        let first = self.sticks.first()?.ddr.as_deref()?;
        self.sticks
            .iter()
            .all(|s| s.ddr.as_deref() == Some(first))
            .then_some(first)
    }
}

/// A value and the exact line it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quoted {
    pub value: u32,
    pub quote: String,
}

/// What the maker's page says about the exact model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MakerFacts {
    pub model: String,
    pub time: u64,
    pub max_memory: Option<Quoted>,
    pub slots: Option<Quoted>,
    /// Line saying that memory is soldered.
    pub soldered: Option<String>,
}

fn numbers_before_gb(line: &str) -> Vec<(usize, u32)> {
    let low = line.to_lowercase();
    let b = low.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let from = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let rest = low[i..].trim_start();
            if rest.starts_with("gb") && !rest.starts_with("gbp") && !rest.starts_with("gb/s") {
                if let Ok(n) = low[from..i].parse() {
                    out.push((from, n));
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .map(Into::into)
        .collect()
}

/// True when the page names this exact model: every word of the model that
/// carries a number, such as "15-fd0012" or "G15", has to be there.
fn names_model(page: &str, model: &str) -> bool {
    let page = words(page);
    let special: Vec<_> = words(model)
        .into_iter()
        .filter(|w| w.len() >= 3 && w.chars().any(|c| c.is_ascii_digit()))
        .collect();
    !special.is_empty() && special.iter().all(|w| page.contains(w))
}

/// Reads the text of a specification page. Different values for the same fact
/// cancel each other out.
pub fn read_page(text: &str, model: &str, time: u64) -> Result<MakerFacts, String> {
    if !names_model(text, model) {
        return Err(format!("This page doesn't name your exact model, {model}. Facts about a similar model can be wrong, so I don't use them."));
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.len() < 600)
        .collect();
    let (mut max, mut slots, mut soldered) = (vec![], vec![], None);
    for (i, line) in lines.iter().enumerate() {
        let low = line.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
        // Tables put the label on the line before the value.
        let label = i
            .checked_sub(1)
            .map(|k| lines[k].to_lowercase())
            .filter(|l| l.len() < 40)
            .unwrap_or_default();
        let memory = |s: &str| {
            ["memory", " ram", "ram ", "dimm"]
                .iter()
                .any(|w| s.contains(w))
                || s == "ram"
        };
        let other = has(&[
            "storage", "ssd", "hdd", "emmc", "graphics", "video", "vram", "optane", "gddr",
        ]);
        if other || !(memory(&low) || memory(&label)) {
            continue;
        }
        let quote = if memory(&low) {
            line.to_string()
        } else {
            format!("{} {line}", lines[i - 1])
        };
        let limit = ["up to", "maximum", "max"].iter().find_map(|w| low.find(w));
        let label_limit = label.contains("max");
        let numbers = numbers_before_gb(line);
        let value = match limit {
            Some(at) => numbers.iter().find(|(p, _)| *p > at),
            None if label_limit => numbers.first(),
            None => None,
        };
        if let Some((_, v)) = value.filter(|(_, v)| (2..=512).contains(v)) {
            max.push(Quoted {
                value: *v,
                quote: quote.clone(),
            });
        }
        if low.contains("solder") || low.contains("onboard memory") || low.contains("not upgrad") {
            soldered.get_or_insert(quote.clone());
        }
        if low.contains("slot") || low.contains("dimm") || label.contains("slot") {
            const COUNT: [(&str, u32); 7] = [
                ("no", 0),
                ("one", 1),
                ("two", 2),
                ("four", 4),
                ("1", 1),
                ("2", 2),
                ("4", 4),
            ];
            let w = words(&low.replace("so-dimm", "sodimm").replace('x', " "));
            let near = w.iter().enumerate().find_map(|(k, x)| {
                let n = COUNT.iter().find(|(c, _)| c == x)?.1;
                let after = w.iter().skip(k + 1).take(4);
                after
                    .take_while(|y| !y.contains("solder"))
                    .any(|y| y.contains("dimm") || y.starts_with("slot"))
                    .then_some(n)
            });
            let alone = || {
                (label.contains("slot") && w.len() == 1)
                    .then(|| COUNT.iter().find(|(c, _)| *c == w[0]).map(|c| c.1))
                    .flatten()
            };
            if let Some(n) = near.or_else(alone) {
                slots.push(Quoted { value: n, quote });
            }
        }
    }
    let one = |v: Vec<Quoted>| -> Option<Quoted> {
        let first = v.first()?.clone();
        v.iter().all(|x| x.value == first.value).then_some(first)
    };
    let facts = MakerFacts {
        model: model.into(),
        time,
        max_memory: one(max),
        slots: one(slots),
        soldered,
    };
    if facts.max_memory.is_none() && facts.slots.is_none() && facts.soldered.is_none() {
        return Err("I found your model on this page, but no clear memory limit or number of slots. Try the full specification page.".into());
    }
    Ok(facts)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    Yes,
    No,
    CantConfirm,
    /// A question about money, or the PC has it already.
    NotNeeded,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Because {
    pub text: String,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Money {
    Fits,
    /// Only the cheapest offers fit.
    Tight,
    TooMuch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Advice {
    pub title: String,
    pub fit: Fit,
    pub answer: String,
    pub because: Vec<Because>,
    /// What to find out before buying.
    pub check: Vec<String>,
    pub prices: Option<Prices>,
    pub money: Option<Money>,
    /// The maker's page could settle it.
    pub needs_page: bool,
}

const PC: &str = "read from this PC";
const PAGE: &str = "the page you pasted";

type Site = (&'static str, &'static str, &'static str);
const VIRNO: Site = (
    "Virnobyte",
    "16 December 2026",
    "https://virnobyte.com/blog/laptop-ram-upgrade-cost-in-india",
);
const RAMC: Site = (
    "RAM Compare",
    "27 November 2026",
    "https://ramcompare.site/laptop-ram",
);
const PICK: Site = (
    "PickPCParts",
    "December 2026",
    "https://pickpcparts.in/storages/sata-ssd/",
);
const SSDP: Site = (
    "SSD Prices",
    "30 December 2026",
    "https://ssdprices.in/ssd/sata/",
);
const BETTER: Site = (
    "Betterwork",
    "30 December 2026",
    "https://betterwork.in/collections/sata-ssd",
);

fn prices(list: &[(Site, u32, u32)], count: u32) -> Option<Prices> {
    if list.len() < 2 || count == 0 {
        return None;
    }
    Some(Prices {
        low: list.iter().map(|x| x.1).min()? * count,
        high: list.iter().map(|x| x.2).max()? * count,
        sources: list
            .iter()
            .map(|((name, date, url), low, high)| Source {
                name: name.to_string(),
                date: date.to_string(),
                url: url.to_string(),
                low: *low,
                high: *high,
            })
            .collect(),
    })
}

/// One stick for a laptop.
fn stick_prices(ddr: &str, gb: u32) -> &'static [(Site, u32, u32)] {
    match (ddr, gb) {
        ("DDR4", 8) => &[(VIRNO, 3899, 4699), (RAMC, 4790, 7000)],
        ("DDR4", 16) => &[(VIRNO, 9499, 12198), (RAMC, 9722, 16709)],
        ("DDR4", 32) => &[(VIRNO, 35777, 35777), (RAMC, 23451, 30076)],
        ("DDR5", 8) => &[(VIRNO, 12400, 15294), (RAMC, 12053, 14096)],
        ("DDR5", 16) => &[(VIRNO, 23450, 31455), (RAMC, 26458, 26890)],
        ("DDR5", 32) => &[(VIRNO, 53156, 61399), (RAMC, 43140, 58329)],
        _ => &[],
    }
}

fn ssd_prices(gb: u32) -> &'static [(Site, u32, u32)] {
    match gb {
        512 => &[
            (PICK, 4670, 19634),
            (SSDP, 5644, 21449),
            (BETTER, 4849, 10984),
        ],
        1000 => &[(PICK, 8758, 30929), (BETTER, 17066, 18752)],
        _ => &[],
    }
}

pub fn known_page(url: &str) -> bool {
    [VIRNO, RAMC, PICK, SSDP, BETTER].iter().any(|s| s.2 == url)
}

fn money(p: Option<&Prices>, budget: Option<u32>) -> Option<Money> {
    let (p, b) = (p?, budget?);
    // Every source has an offer from this price, not just the cheapest one.
    let everywhere = p.low.max(
        p.sources.iter().map(|s| s.low).max().unwrap_or(0)
            * (p.low / p.sources.iter().map(|s| s.low).min().unwrap_or(1).max(1)),
    );
    Some(if b >= everywhere {
        Money::Fits
    } else if b >= p.low {
        Money::Tight
    } else {
        Money::TooMuch
    })
}

fn because(text: impl Into<String>, source: &str) -> Because {
    Because {
        text: text.into(),
        source: source.into(),
    }
}

/// Can this PC have `want` GB of memory in total?
pub fn memory(s: &Specs, page: Option<&MakerFacts>, want: u32, budget: Option<u32>) -> Advice {
    // Facts about another model are never used.
    let page = page.filter(|p| p.model == s.model && !s.model.is_empty());
    let have = s.total();
    let mut a = Advice {
        title: format!("{want} GB of memory"),
        fit: Fit::CantConfirm,
        answer: String::new(),
        because: vec![],
        check: vec![],
        prices: None,
        money: None,
        needs_page: false,
    };
    if have > 0 {
        a.because
            .push(because(format!("It has {have} GB now."), PC));
    }
    if have >= want {
        a.fit = Fit::NotNeeded;
        a.answer = format!("Your PC already has {have} GB.");
        return a;
    }
    let ddr = s.ddr();
    if let Some(d) = ddr {
        a.because
            .push(because(format!("Its memory type is {d}."), PC));
        if d.starts_with("LP") {
            a.fit = Fit::No;
            a.answer = "Memory of this type is built into the main board, so it can't be added or replaced.".into();
            return a;
        }
    }
    let max = page.and_then(|p| p.max_memory.as_ref());
    let slots = page.and_then(|p| p.slots.as_ref());
    let soldered = page.and_then(|p| p.soldered.as_ref());
    for q in [max.map(|q| &q.quote), slots.map(|q| &q.quote), soldered]
        .into_iter()
        .flatten()
    {
        let b = because(format!("\"{q}\""), PAGE);
        if !a.because.contains(&b) {
            a.because.push(b);
        }
    }
    if let Some(q) = slots.filter(|q| q.value == 0) {
        a.fit = Fit::No;
        a.answer = "The maker says there is no memory slot.".into();
        debug_assert!(!q.quote.is_empty());
        return a;
    }
    if let Some(q) = max.filter(|q| q.value < want) {
        a.fit = Fit::No;
        a.answer = format!("The maker allows at most {} GB.", q.value);
        return a;
    }
    let slot_count = slots.map(|q| q.value);
    let each = slot_count.and_then(|n| want.is_multiple_of(n).then(|| want / n));
    let fits = max.is_some()
        && ddr.is_some()
        && have > 0
        && soldered.is_none()
        && each.is_some_and(|g| [4, 8, 16, 32, 48].contains(&g));
    if let (true, Some(n), Some(g), Some(d)) = (fits, slot_count, each, ddr) {
        a.fit = Fit::Yes;
        // Sticks of the right size can stay.
        let keep = s.sticks.iter().filter(|x| x.gb == g).count() as u32;
        let buy = n - keep.min(n);
        a.answer = match (buy, keep) {
            (1, 0) => format!("Yes. Replace the stick with one {g} GB {d} stick."),
            (b, 0) => format!("Yes. Use {b} sticks of {g} GB {d}."),
            (b, k) => format!(
                "Yes. {} {b} {} of {g} GB {d}. {}",
                if s.sticks.len() as u32 > k {
                    "Put in"
                } else {
                    "Add"
                },
                if b == 1 { "stick" } else { "sticks" },
                if s.sticks.len() as u32 > k {
                    format!("Take out the stick that is not {g} GB.")
                } else {
                    "What you have can stay.".into()
                }
            ),
        };
        if s.laptop == Some(true) {
            a.prices = prices(stick_prices(d, g), buy);
        }
        a.check.push(
            "Opening the PC can end the warranty. Ask the brand first, or let a shop do it.".into(),
        );
    } else {
        a.answer = "I can't confirm this yet.".into();
        a.needs_page = max.is_none() || slots.is_none();
        if ddr.is_none() {
            a.check
                .push("The PC doesn't say which memory type it uses.".into());
        }
        if max.is_none() {
            a.check
                .push("The most memory the maker allows for your model".into());
        }
        if slots.is_none() {
            a.check
                .push("How many memory slots there are, or if the memory is soldered".into());
        }
        if soldered.is_some() {
            a.check.push("Part of the memory is soldered. Ask the brand which stick size gives you this total.".into());
        }
        if let (Some(d), Some(true)) = (ddr, s.laptop) {
            a.prices = prices(stick_prices(d, want - have), 1);
        }
    }
    a.money = money(a.prices.as_ref(), budget);
    a
}

/// A new drive in place of the old one.
pub fn drive(s: &Specs, budget: Option<u32>) -> Advice {
    let sys = s.drives.iter().find(|d| d.system);
    let mut a = Advice {
        title: "A solid state drive (SSD)".into(),
        fit: Fit::CantConfirm,
        answer: "I can't confirm which drive fits.".into(),
        because: vec![],
        check: vec![],
        prices: None,
        money: None,
        needs_page: false,
    };
    let Some(d) = sys else {
        a.check
            .push("I couldn't read which drive the PC starts from.".into());
        return a;
    };
    a.because.push(because(
        format!("It starts from {} ({} {}).", d.name, d.bus, d.kind),
        PC,
    ));
    if d.kind == "HDD" && d.bus == "SATA" {
        // A SATA hard disk and a 2.5 inch SATA SSD use the same plug.
        let gb = if d.gb > 600 { 1000 } else { 512 };
        let cheap = if budget.is_some_and(|b| b < 17_066) {
            512
        } else {
            gb
        };
        a.fit = Fit::Yes;
        a.title = format!(
            "A {} SATA SSD, 2.5 inch",
            if cheap == 1000 { "1 TB" } else { "512 GB" }
        );
        a.answer = "Yes. It uses the same plug as your hard disk, and it is the change you will feel most: starting the PC and opening apps get much faster.".into();
        a.prices = prices(ssd_prices(cheap), 1);
        a.check
            .push("Copy your files to another drive first.".into());
        if cheap < gb {
            a.check.push(format!(
                "It is smaller than your disk of {} GB. Check that your files fit.",
                d.gb
            ));
        }
        if s.laptop == Some(false) {
            a.check
                .push("In a desktop it may need a small bracket. It costs little.".into());
        }
    } else if d.kind == "SSD" {
        a.fit = Fit::NotNeeded;
        a.answer =
            "Your PC already starts from an SSD. A newer one would feel almost the same.".into();
        if s.free_percent.is_some_and(|f| f < 15) {
            a.fit = Fit::CantConfirm;
            a.answer =
                "Your PC already has an SSD, but it is nearly full. A larger one can help.".into();
            a.because.push(because(
                format!("Only {}% is free.", s.free_percent.unwrap_or(0)),
                PC,
            ));
            a.check
                .push("The size and type of the drive slot, for example M.2 2280 or 2242".into());
            a.check
                .push("If you have old files you don't need, deleting them is free.".into());
        }
    } else {
        a.check
            .push("What kind of drive is inside and how it is connected".into());
    }
    a.money = money(a.prices.as_ref(), budget);
    a
}

pub fn graphics(s: &Specs, name: &str) -> Advice {
    let mut a = Advice {
        title: if name.is_empty() {
            "A graphics card".into()
        } else {
            name.to_string()
        },
        fit: Fit::CantConfirm,
        answer: String::new(),
        because: vec![],
        check: vec![],
        prices: None,
        money: None,
        needs_page: false,
    };
    match s.laptop {
        Some(true) => {
            a.fit = Fit::No;
            a.because.push(because("This is a laptop.", PC));
            a.answer = "No. A desktop graphics card needs a large slot and its own power supply, and a laptop has neither.".into();
        }
        _ => {
            if s.laptop == Some(false) {
                a.because.push(because("This is a desktop PC.", PC));
            }
            a.answer = "I can't confirm this. The PC can't tell me what decides it.".into();
            a.check = [
                "Watts on the label of your power supply, compared with what the card's maker asks for",
                "The power plugs that the card needs",
                "The free length inside the case, compared with the card's length",
                "A free long slot (PCIe x16) on the motherboard",
            ]
            .map(String::from)
            .to_vec();
        }
    }
    a
}

fn battery(s: &Specs, budget: Option<u32>) -> Option<Advice> {
    let h = s.battery_percent.filter(|h| *h < 65)?;
    let p = (s.laptop == Some(true) && !s.maker.to_lowercase().starts_with("apple"))
        .then(|| service::prices(service::Part::Battery))
        .flatten();
    Some(Advice {
        title: "A new battery".into(),
        fit: Fit::CantConfirm,
        answer: "Your battery is worn out. A new one gives you back the time you had when the laptop was new.".into(),
        because: vec![because(format!("Fully charged, it holds {h}% of what it held when new."), PC)],
        check: vec!["The part number on the old battery. The brand's service center can look it up.".into()],
        money: money(p.as_ref(), budget),
        prices: p,
        needs_page: false,
    })
}

/// What is worth buying, best first. Empty means: keep your money.
pub fn advise(s: &Specs, page: Option<&MakerFacts>, budget: Option<u32>) -> Vec<Advice> {
    let mut out = vec![];
    let d = drive(s, budget);
    if d.fit != Fit::NotNeeded && !s.drives.is_empty() {
        out.push(d);
    }
    let have = s.total();
    let short = (1..=4).contains(&have) || s.memory_percent.is_some_and(|m| m >= 80);
    if short && (1..64).contains(&have) {
        let want = [8, 16, 32, 64]
            .into_iter()
            .find(|w| *w > have)
            .unwrap_or(64);
        let mut m = memory(s, page, want, budget);
        if let Some(p) = s.memory_percent.filter(|p| *p >= 80) {
            m.because.push(because(
                format!("{p}% of the memory is in use right now."),
                PC,
            ));
        }
        if m.fit != Fit::No {
            out.push(m);
        }
    }
    out.extend(battery(s, budget));
    // Never recommend what costs more than the budget.
    out.retain(|a| a.money != Some(Money::TooMuch));
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub text: String,
    pub list: Vec<Advice>,
}

/// Indian grouping: ₹1,00,000
fn rupees(n: u32) -> String {
    let s = n.to_string();
    let (head, tail) = s.split_at(s.len().saturating_sub(3));
    let head: Vec<_> = head
        .as_bytes()
        .rchunks(2)
        .rev()
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    let mut all = head;
    all.push(tail.into());
    format!("₹{}", all.join(","))
}

/// "₹10,000", "Rs 10000", "10k", "1 lakh"
fn budget(text: &str) -> Option<u32> {
    let t = text.to_lowercase().replace(',', "");
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let n: u64 = t[from..i].parse().ok()?;
        let before = t[..from].trim_end();
        let after = t[i..].trim_start();
        let marked = ["₹", "rs", "rs.", "inr", "rupees"]
            .iter()
            .any(|m| before.ends_with(m));
        let word = |w: &str| {
            after
                .strip_prefix(w)
                .is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric()))
        };
        let n = if word("lakh") || word("lakhs") {
            n * 100_000
        } else if word("k") || word("thousand") {
            n * 1000
        } else if marked || word("rupees") || word("rs") || word("inr") {
            n
        } else {
            continue;
        };
        return u32::try_from(n).ok();
    }
    None
}

pub fn answer(question: &str, s: &Specs, page: Option<&MakerFacts>) -> Reply {
    let low = question.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
    let money = budget(question);
    let mut list = vec![];
    if has(&["rtx", "gtx", "radeon", "graphics", "gpu", "geforce", "rx "]) {
        let w: Vec<&str> = question.split_whitespace().collect();
        let name = w
            .iter()
            .position(|x| ["rtx", "gtx", "rx"].contains(&x.to_lowercase().as_str()))
            .map(|i| {
                w[i..]
                    .iter()
                    .take(2)
                    .map(|x| {
                        x.trim_matches(|c: char| !c.is_alphanumeric())
                            .to_uppercase()
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        list.push(graphics(s, &name));
    }
    let about_drive = has(&["ssd", "nvme", "hard disk", "hard drive", "storage", "hdd"]);
    if has(&["ram", "memory"]) && !about_drive {
        let want = numbers_before_gb(&low).first().map(|x| x.1);
        let next = || {
            [8, 16, 32, 64]
                .into_iter()
                .find(|w| *w > s.total())
                .unwrap_or(64)
        };
        list.push(memory(s, page, want.unwrap_or_else(next), money));
    }
    if about_drive {
        list.push(drive(s, money));
    }
    if has(&["battery"]) {
        list.extend(battery(s, money));
    }
    if has(&["processor", "cpu", "i5", "i7", "i9", "ryzen"]) {
        list.push(Advice {
            title: "A faster processor".into(),
            fit: if s.laptop == Some(true) { Fit::No } else { Fit::CantConfirm },
            answer: if s.laptop == Some(true) {
                "Not worth it. In almost every laptop the processor is soldered to the main board.".into()
            } else {
                "I can't confirm this. The motherboard decides it.".into()
            },
            because: vec![because(format!("It has {}.", s.processor), PC)],
            check: if s.laptop == Some(true) {
                vec![]
            } else {
                vec!["The list of supported processors on the motherboard maker's page, with the BIOS version it needs".into()]
            },
            prices: None,
            money: None,
            needs_page: false,
        });
    }
    if !list.is_empty() {
        return Reply {
            text: String::new(),
            list,
        };
    }
    let list = advise(s, page, money);
    let text = match (list.is_empty(), money) {
        (true, Some(_)) => "Keep your money. I found nothing for this budget that would clearly make this PC better.".into(),
        (true, None) => "I found nothing that is clearly worth buying for this PC.".into(),
        (false, Some(b)) => format!("With a budget of {}, I would look at these in this order.", rupees(b)),
        (false, None) => "This is what would help most, in this order.".into(),
    };
    Reply { text, list }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Specs {
        Specs {
            laptop: Some(true),
            maker: "Lenovo".into(),
            model: "IdeaPad 3 15ITL6".into(),
            processor: "i3".into(),
            sticks: vec![Stick {
                gb: 8,
                ddr: Some("DDR4".into()),
            }],
            drives: vec![Drive {
                name: "Seagate".into(),
                kind: "HDD".into(),
                bus: "SATA".into(),
                gb: 1000,
                system: true,
            }],
            memory_percent: Some(88),
            ..Default::default()
        }
    }

    const TWO: &str = "IdeaPad 3 15ITL6 specifications\nMax Memory\nUp to 32GB DDR4-3200\nMemory Slots\nTwo DDR4 SO-DIMM slots, dual-channel\nStorage\nUp to 1TB SSD";

    #[test]
    fn yes_needs_the_makers_word() {
        let s = laptop();
        let a = memory(&s, None, 16, None);
        assert_eq!(a.fit, Fit::CantConfirm);
        assert!(a.needs_page);
        let p = read_page(TWO, &s.model, 0).unwrap();
        assert_eq!(p.max_memory.as_ref().unwrap().value, 32);
        assert_eq!(p.slots.as_ref().unwrap().value, 2);
        let a = memory(&s, Some(&p), 16, Some(6000));
        assert_eq!(a.fit, Fit::Yes, "{a:?}");
        assert!(a.answer.contains("Add 1 stick of 8 GB DDR4"));
        assert_eq!(a.money, Some(Money::Fits));
        assert_eq!(memory(&s, Some(&p), 64, None).fit, Fit::No);
        // The PC has to say its memory type too.
        let mut blind = s.clone();
        blind.sticks[0].ddr = None;
        assert_eq!(memory(&blind, Some(&p), 16, None).fit, Fit::CantConfirm);
        // Facts of another model don't count.
        let mut other = s.clone();
        other.model = "IdeaPad 5 15ITL05".into();
        assert_eq!(memory(&other, Some(&p), 16, None).fit, Fit::CantConfirm);
    }

    #[test]
    fn pages_that_are_wrong_or_unclear_are_not_used() {
        assert!(read_page(TWO, "IdeaPad 3 14ITL6", 0).is_err());
        assert!(read_page("Some page", "Surface", 0).is_err());
        let two_limits = "15ITL6\nMaximum memory: 16 GB\nMaximum memory: 32 GB\nTwo SO-DIMM slots";
        assert_eq!(
            read_page(two_limits, "X 15ITL6", 0).unwrap().max_memory,
            None
        );
        let p = read_page("15ITL6\nGraphics memory up to 24 GB\nMemory: 8GB soldered + 8GB SO-DIMM, up to 16GB\nOne DDR4 SO-DIMM slot", "X 15ITL6", 0).unwrap();
        assert_eq!(p.max_memory.as_ref().unwrap().value, 16);
        assert_eq!(p.slots.as_ref().unwrap().value, 1);
        let mut s = laptop();
        s.model = "X 15ITL6".into();
        assert_eq!(
            memory(&s, Some(&p), 16, None).fit,
            Fit::CantConfirm,
            "partly soldered"
        );
        let p = read_page(
            "15ITL6\nMemory soldered to systemboard, no slots",
            "X 15ITL6",
            0,
        )
        .unwrap();
        assert_eq!(memory(&s, Some(&p), 16, None).fit, Fit::No);
    }

    #[test]
    fn the_questions_from_the_plan() {
        let s = laptop();
        let r = answer("Can I put an RTX 4090 in my laptop?", &s, None);
        assert_eq!(
            (r.list[0].fit, r.list[0].title.as_str()),
            (Fit::No, "RTX 4090")
        );
        let r = answer("I have ₹10,000, what should I upgrade?", &s, None);
        assert!(r.list[0].title.contains("SSD"));
        assert_eq!(r.list[0].fit, Fit::Yes);
        assert!(r.list.iter().all(|a| a.money != Some(Money::TooMuch)));
        let r = answer("Will 32 GB of RAM work?", &s, None);
        assert_eq!(r.list[0].fit, Fit::CantConfirm);
        // Nothing to gain: don't spend.
        let mut good = laptop();
        good.drives[0].kind = "SSD".into();
        good.memory_percent = Some(40);
        assert!(answer("I have 10k", &good, None).list.is_empty());
        assert!(answer("I have rs 500", &s, None).list.is_empty());
        // An unknown PC never gets a yes.
        let nothing = Specs::default();
        for q in ["16gb ram?", "ssd?", "rtx 4060?", "cpu?"] {
            assert!(
                answer(q, &nothing, None)
                    .list
                    .iter()
                    .all(|a| a.fit == Fit::CantConfirm),
                "{q}"
            );
        }
    }

    #[test]
    fn budgets() {
        for (n, t) in [(500, "₹500"), (10_000, "₹10,000"), (123_456, "₹1,23,456")] {
            assert_eq!(rupees(n), t);
        }
        for (t, n) in [
            ("I have ₹10,000", Some(10_000)),
            ("rs. 5000 only", Some(5000)),
            ("about 15k please", Some(15_000)),
            ("1 lakh", Some(100_000)),
            ("16 gb ram", None),
            ("rtx 4090", None),
        ] {
            assert_eq!(budget(t), n, "{t}");
        }
    }

    #[test]
    fn every_price_has_two_sources() {
        for d in ["DDR4", "DDR5"] {
            for g in [8, 16, 32] {
                assert!(prices(stick_prices(d, g), 1)
                    .unwrap()
                    .sources
                    .iter()
                    .all(|s| known_page(&s.url)));
            }
        }
        assert!(prices(stick_prices("DDR3", 8), 1).is_none());
    }
}
