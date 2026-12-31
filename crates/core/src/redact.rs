//! Removes personal details before anything is sent to an AI model.

pub struct Redactor {
    words: Vec<(String, &'static str)>,
}

impl Redactor {
    /// Uses the user name, computer name and home folder of this PC.
    pub fn for_this_pc() -> Self {
        let mut w = vec![];
        for k in ["USERPROFILE", "HOME"] {
            if let Ok(v) = std::env::var(k) {
                w.push((v, "[home folder]"));
            }
        }
        for k in ["USERNAME", "USER"] {
            if let Ok(v) = std::env::var(k) {
                w.push((v, "[user]"));
            }
        }
        if let Some(h) = sysinfo::System::host_name() {
            w.push((h, "[computer]"));
        }
        Self::new(w)
    }

    pub fn new(words: Vec<(String, &'static str)>) -> Self {
        // Very short names would match inside ordinary words.
        let mut words: Vec<_> = words
            .into_iter()
            .filter(|(w, _)| w.chars().count() >= 3)
            .collect();
        // Paths appear with doubled backslashes inside JSON.
        let doubled: Vec<_> = words
            .iter()
            .filter(|(w, _)| w.contains('\\'))
            .map(|(w, t)| (w.replace('\\', "\\\\"), *t))
            .collect();
        words.extend(doubled);
        words.sort_by_key(|(w, _)| std::cmp::Reverse(w.len()));
        Self { words }
    }

    pub fn clean(&self, text: &str) -> String {
        // Redact whole email and hardware-address tokens before word replacement
        // so a username inside "alice@example.com" becomes "[email]", not "[user]@example.com".
        let mut s: String = text
            .split_inclusive(|c: char| !(c.is_alphanumeric() || "@.:-_+".contains(c)))
            .map(|tok| {
                let cut = tok
                    .char_indices()
                    .last()
                    .filter(|(_, c)| !(c.is_alphanumeric() || "@.:-_+".contains(*c)))
                    .map_or(tok.len(), |(i, _)| i);
                let (word, end) = tok.split_at(cut);
                match private_kind(word) {
                    Some(tag) => format!("{tag}{end}"),
                    None => tok.to_string(),
                }
            })
            .collect();
        for (w, tag) in &self.words {
            s = replace_ignore_case(&s, w, tag);
        }
        s
    }
}

fn private_kind(w: &str) -> Option<&'static str> {
    let w = w.trim_matches(|c: char| ".:-_+".contains(c));
    if let Some((a, b)) = w.split_once('@') {
        if !a.is_empty() && b.contains('.') {
            return Some("[email]");
        }
    }
    for sep in [':', '-'] {
        let p: Vec<&str> = w.split(sep).collect();
        if p.len() == 6
            && p.iter()
                .all(|x| x.len() == 2 && x.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Some("[hardware address]");
        }
    }
    None
}

fn replace_ignore_case(s: &str, word: &str, with: &str) -> String {
    let (hay, needle) = (s.to_ascii_lowercase(), word.to_ascii_lowercase());
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(i) = hay[at..].find(&needle) {
        out.push_str(&s[at..at + i]);
        out.push_str(with);
        at += i + needle.len();
    }
    out.push_str(&s[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_personal_details() {
        let r = Redactor::new(vec![
            ("C:\\Users\\Meena".into(), "[home folder]"),
            ("Meena".into(), "[user]"),
        ]);
        let t = r.clean(r#"{"p":"C:\\Users\\meena\\x","m":"AA-bb-CC-11-22-33","e":"meena.k@mail.com","ip":"1.1.1.1"}"#);
        assert!(!t.to_lowercase().contains("meena"), "{t}");
        assert!(t.contains("[home folder]") && t.contains("[hardware address]"));
        assert!(!t.contains("mail.com"), "{t}");
        assert!(t.contains("1.1.1.1"));
    }

    #[test]
    fn hides_full_email_even_when_username_matches_local_part() {
        let r = Redactor::new(vec![("Alice".into(), "[user]")]);
        let t = r.clean("Email alice@example.com or Alice.Smith@clinic.co.in about Alice's PC.");
        assert_eq!(t, "Email [email] or [email] about [user]'s PC.");
        assert!(!t.contains("example.com") && !t.contains("clinic.co.in"));
    }

    #[test]
    fn keeps_other_scripts_intact() {
        let r = Redactor::new(vec![("ab".into(), "[user]")]);
        assert_eq!(r.clean("ஒலி வரவில்லை, about"), "ஒலி வரவில்லை, about");
    }
}
