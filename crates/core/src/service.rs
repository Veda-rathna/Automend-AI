//! Where to go when hardware needs a repair, and what it may cost.
//!
//! Everything here is written by hand from the pages named next to it. The AI
//! only names the part that failed. It never supplies a price or an address.
//! To update: open each source, change the numbers and the date together.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Drive,
    Battery,
    Screen,
    Keyboard,
    Hinge,
    ChargingPort,
    Fan,
    Memory,
    Motherboard,
    Unknown,
}

impl Part {
    pub fn plain(self) -> &'static str {
        match self {
            Part::Drive => "storage drive",
            Part::Battery => "battery",
            Part::Screen => "screen",
            Part::Keyboard => "keyboard",
            Part::Hinge => "hinge",
            Part::ChargingPort => "charging port",
            Part::Fan => "fan and cooling",
            Part::Memory => "memory",
            Part::Motherboard => "motherboard",
            Part::Unknown => "full check-up",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    pub date: String,
    pub url: String,
    /// Lowest and highest price on that page for an ordinary laptop, in rupees.
    pub low: u32,
    pub high: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prices {
    pub low: u32,
    pub high: u32,
    pub sources: Vec<Source>,
}

/// The card shown when a part needs a service center.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceCard {
    pub part: Part,
    pub part_name: String,
    pub brand: Option<String>,
    pub model: Option<String>,
    /// The brand's own service page for India.
    pub brand_page: Option<String>,
    /// `None` when there are not at least two sources, or this isn't a laptop.
    pub prices: Option<Prices>,
    /// Words for a map search. The user adds the city.
    pub map_words: String,
}

const BIT: (&str, &str, &str) = (
    "24 Bit System, India",
    "August 2026",
    "https://www.24bitsystem.com/laptop-repair-cost-comparison-india-2026",
);
const HUB: (&str, &str, &str) = (
    "Laptop Repair Hub, Hyderabad",
    "December 2026",
    "https://laptoprepairhub.in/hyderabad-laptop-repair-cost-guide-2026/",
);
const CNC: (&str, &str, &str) = (
    "CNC System, Delhi",
    "December 2026",
    "https://www.cnc-system.com/blog/laptop-repair-cost-delhi/",
);

type Quote = ((&'static str, &'static str, &'static str), u32, u32);

/// Budget and mid-range laptops. MacBooks, touch, OLED and gaming cost more.
fn quotes(part: Part) -> &'static [Quote] {
    match part {
        Part::Screen => &[(BIT, 3000, 9000), (HUB, 3000, 12000), (CNC, 2699, 6999)],
        Part::Battery => &[(BIT, 1500, 5000), (HUB, 1200, 4500), (CNC, 799, 5000)],
        Part::Keyboard => &[(BIT, 1200, 5000), (HUB, 800, 2500), (CNC, 999, 2999)],
        Part::Drive => &[(BIT, 2000, 7000), (HUB, 2000, 8000), (CNC, 3500, 5500)],
        Part::Motherboard => &[(BIT, 3000, 12000), (HUB, 5000, 25000), (CNC, 1500, 8000)],
        Part::Memory => &[(BIT, 2000, 7000), (CNC, 1200, 3500)],
        Part::Hinge => &[(BIT, 1500, 6000), (CNC, 799, 3499)],
        Part::ChargingPort => &[(BIT, 1200, 4000), (CNC, 599, 1999)],
        Part::Fan => &[(BIT, 600, 2500), (CNC, 699, 2499)],
        Part::Unknown => &[],
    }
}

pub fn prices(part: Part) -> Option<Prices> {
    let q = quotes(part);
    if q.len() < 2 {
        return None;
    }
    let round = |n: u32| (n + 50) / 100 * 100;
    Some(Prices {
        low: round(q.iter().map(|x| x.1).min()?),
        high: round(q.iter().map(|x| x.2).max()?),
        sources: q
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

/// Words in the maker's name, the brand, and its own page for India.
const BRANDS: [(&[&str], &str, &str); 9] = [
    (
        &["hp", "hewlett-packard"],
        "HP",
        "https://support.hp.com/in-en/help/service-center",
    ),
    (
        &["dell", "alienware"],
        "Dell",
        "https://www.dell.com/support/home/en-in/servicecenter",
    ),
    (
        &["lenovo"],
        "Lenovo",
        "https://support.lenovo.com/in/en/lenovo-service-provider",
    ),
    (
        &["asustek", "asus"],
        "ASUS",
        "https://www.asus.com/in/support/service-center/india",
    ),
    (
        &["acer"],
        "Acer",
        "https://www.acer.com/in-en/about/contacts",
    ),
    (
        &["samsung"],
        "Samsung",
        "https://www.samsung.com/in/support/service-center/",
    ),
    (
        &["micro-star", "msi"],
        "MSI",
        "https://in.msi.com/support/technical_details/how-to-send-my-product-for-repair-service",
    ),
    (
        &["microsoft"],
        "Microsoft Surface",
        "https://support.microsoft.com/en-US/surface/service-providers/",
    ),
    (&["apple"], "Apple", "https://www.apple.com/in/contact"),
];

fn brand(maker: &str) -> Option<(&'static str, &'static str)> {
    let m = maker.to_lowercase();
    let first = m.split([' ', ',', '.']).next().unwrap_or("");
    BRANDS
        .iter()
        .find(|(w, ..)| w.contains(&first))
        .map(|(_, name, page)| (*name, *page))
}

/// `system` is the reading of the system check, if there is one.
pub fn card(part: Part, system: Option<&Value>) -> ServiceCard {
    let text = |k: &str| {
        system
            .and_then(|s| s[k].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("To Be Filled By O.E.M."))
    };
    let b = text("maker").and_then(brand);
    let laptop = system.and_then(|s| s["laptop"].as_bool());
    // A MacBook costs far more than the pages used here say.
    let covered = laptop == Some(true) && b.is_none_or(|(n, _)| n != "Apple");
    let kind = if laptop == Some(false) {
        "computer"
    } else {
        "laptop"
    };
    ServiceCard {
        part,
        part_name: part.plain().into(),
        brand: b.map(|x| x.0.into()),
        model: text("model").map(Into::into),
        brand_page: b.map(|x| x.1.into()),
        prices: covered.then(|| prices(part)).flatten(),
        map_words: match b {
            Some((n, _)) => format!("{n} authorized service center"),
            None => format!("{kind} repair"),
        },
    }
}

/// Fixed pages where users can get an AI key or download a local AI tool.
const AI_PAGES: [&str; 5] = [
    "https://aistudio.google.com/apikey",
    "https://platform.openai.com/api-keys",
    "https://console.anthropic.com/settings/keys",
    "https://ollama.com/download",
    "https://lmstudio.ai/",
];

/// The app opens only pages that are written in this file.
pub fn known_page(url: &str) -> bool {
    crate::upgrade::known_page(url)
        || BRANDS.iter().any(|b| b.2 == url)
        || [BIT, HUB, CNC].iter().any(|s| s.2 == url)
        || AI_PAGES.contains(&url)
}

/// A Google Maps search.
pub fn map_link(words: &str, city: &str) -> String {
    link(
        "https://www.google.com/maps/search/?api=1&query=",
        &format!("{} {}", words.trim(), city.trim()),
    )
}

/// A Google search for the maker's own data of one model.
pub fn specs_link(model: &str) -> String {
    link(
        "https://www.google.com/search?q=",
        &format!("{model} official specifications maximum memory slots"),
    )
}

/// Everything the user typed is encoded, so it can't change the address.
fn link(start: &str, words: &str) -> String {
    let q: String = words.trim().chars().take(120).collect();
    let mut out = String::from(start);
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prices_need_two_sources_and_a_laptop() {
        let hp = json!({"maker": "HP", "model": "HP Laptop 15", "laptop": true});
        let c = card(Part::Battery, Some(&hp));
        assert_eq!(c.brand.as_deref(), Some("HP"));
        let p = c.prices.unwrap();
        assert!(p.sources.len() >= 2 && p.low < p.high);
        assert!(p.sources.iter().all(|s| known_page(&s.url)));
        assert!(card(Part::Unknown, Some(&hp)).prices.is_none());
        let pc = json!({"maker": "HP", "laptop": false});
        assert!(card(Part::Battery, Some(&pc)).prices.is_none());
        let mac = json!({"maker": "Apple Inc.", "laptop": true});
        assert!(card(Part::Screen, Some(&mac)).prices.is_none());
        assert!(card(Part::Screen, None).prices.is_none());
    }

    #[test]
    fn brands_are_matched_by_whole_word() {
        assert_eq!(brand("Micro-Star International").unwrap().0, "MSI");
        assert_eq!(brand("ASUSTeK COMPUTER INC.").unwrap().0, "ASUS");
        assert!(brand("Hphone").is_none());
        assert!(brand("").is_none());
        assert!(brand("Gigabyte Technology").is_none());
    }

    #[test]
    fn map_search_cannot_leave_the_map() {
        let l = map_link("HP service", "Chennai&x=/../ #");
        assert!(l.starts_with("https://www.google.com/maps/search/?api=1&query=HP%20service%20"));
        assert_eq!(l.matches('&').count(), 1);
        assert!(!known_page("https://www.google.com/"));
    }

    #[test]
    fn ai_setup_pages_are_known() {
        for url in AI_PAGES {
            assert!(known_page(url), "{url} should be allowed");
        }
        assert!(!known_page("https://evil.example.com/keys"));
        assert!(!known_page("https://platform.openai.com/other"));
    }
}
