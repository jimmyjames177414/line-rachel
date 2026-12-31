//! touches: nothing
//! The words as they are said. On the screen it says `Saved letter.docx`; aloud that is "I saved letter dot docx". Her voice
//! stumbles over quotes, signs and a sentence that starts with a bare verb.

/// Receipts begin with what was done. Aloud there is somebody who did it.
const DID: &[&str] = &["Saved ", "Moved ", "Opened ", "Closed ", "Turned ", "Brought ", "Set "];

/// A question about a step: "Press "Pay $12" in "Shop"" becomes "Shall I press ...".
pub fn question(what: &str) -> String {
    let mut c = what.chars();
    let first: String = c.next().map(|f| f.to_lowercase().collect()).unwrap_or_default();
    format!("Shall I {first}{}?", c.as_str())
}

/// "Saved letter.docx" becomes "I saved letter.docx". Only for a receipt: in a hint "Set the slider to large" is an order to him.
pub fn somebody(words: &str) -> String {
    DID.iter().find(|d| words.starts_with(**d)).map(|_| format!("I {}{}", words[..1].to_lowercase(), &words[1..])).unwrap_or(words.into())
}

pub fn spoken(words: &str) -> String {
    let out: Vec<String> = names(words).split_whitespace().map(word).filter(|w| !w.is_empty()).collect();
    out.join(" ")
}

/// A name in quotes stays one piece without them. A page called "Weather? Nothing is sent." must not sound like a sentence
/// of ours. And where a long text was cut, she says so.
fn names(words: &str) -> String {
    const LONG: usize = 30;
    let c: Vec<char> = words.chars().collect();
    let (mut quoted, mut since) = (false, 0);
    // 27" is a size, and a sign without a partner opens nothing.
    let opens = |i: usize| (i == 0 || c[i - 1].is_whitespace() || c[i - 1] == '(') && c[i + 1..].contains(&'"');
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        since += 1;
        match x {
            '"' if quoted || opens(i) => (quoted, since) = (!quoted, 0),
            '\u{2026}' if since > LONG => out += " and so on, ",
            '.' | '?' | '!' if quoted && c.get(i + 1).is_none_or(|n| n.is_whitespace() || *n == '"') => {
                // Nothing at all at the end of the name: what follows is ours again.
                if c.get(i + 1).is_some_and(|n| n.is_whitespace()) {
                    out.push(',');
                }
            }
            x => out.push(*x),
        }
    }
    out.replace(", ,", ",")
}

/// What her voice can read. A sign it doesn't know, such as an emoji, can make it go on for a minute.
fn readable(c: char) -> bool {
    c.is_alphanumeric() || c.is_ascii_graphic() || matches!(c, '\u{300}'..='\u{36f}' | '\u{2018}' | '\u{2019}' | '\u{2013}' | '\u{2014}' | '€' | '£' | '°')
}

/// Nobody says a longer one, and it would take her minutes.
const LONGEST_WORD: usize = 40;

/// One word, with what stands around it: `$12.50,` becomes `12.50 dollars,`.
fn word(w: &str) -> String {
    let w: String = w.chars().filter(|c| readable(*c) && !matches!(c, '"' | '*' | '`')).collect();
    if w.chars().count() > LONGEST_WORD && !w.contains(['.', '\\', '/', '-', '_']) {
        return w.chars().take(LONGEST_WORD).collect::<String>() + " and so on";
    }
    let end = w.trim_end_matches(['.', ',', ':', ';', '?', '!', ')']);
    let (body, tail) = (end, &w[end.len()..]);
    if matches!(body, "-" | "|" | "") {
        // "OneDrive - Work": a short pause.
        return if body.is_empty() { String::new() } else { ",".into() };
    }
    if let Some(n) = body.strip_prefix('$').filter(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
        return match n.split_once('/') {
            Some((n, each)) => format!("{n} dollars per {each}{tail}"),
            None => format!("{n} dollars{tail}"),
        };
    }
    let c: Vec<char> = body.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        let between = i > 0 && i + 1 < c.len();
        let digits = between && c[i - 1].is_ascii_digit() && c[i + 1].is_ascii_digit();
        match x {
            '.' if between && !digits => out += " dot ",
            '\\' => out += if between { ", " } else { " " },
            '+' if between && !digits => out += " ",
            '_' => out.push(' '),
            x => out.push(*x),
        }
    }
    for (short, long) in [("ctrl ", "control "), ("win ", "windows "), ("esc", "escape")] {
        if out.to_lowercase().starts_with(short) && (short.ends_with(' ') || out.len() == short.len()) {
            out = format!("{long}{}", &out[short.len()..]);
        }
    }
    out.trim().to_string() + tail
}

/// Her voice knows English only. Another alphabet is left to the voice Windows has.
pub fn her_letters(words: &str) -> bool {
    !crate::words::foreign_script(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_a_person_would_say_it() {
        for (shown, said) in [
            ("I saved letter.docx at 9:14 AM. I checked the file.", "I saved letter dot docx at 9:14 AM. I checked the file."),
            ("Set the slider to large.", "Set the slider to large."),
            ("Closed on Mondays.", "Closed on Mondays."),
            ("Done at 9:14 AM. I checked the text: it holds \"hi, you\".", "Done at 9:14 AM. I checked the text: it holds hi, you."),
            ("I took back the move of a.pdf and the text.", "I took back the move of a dot pdf and the text."),
            ("Opened docs.a.example at 9:14 AM.", "Opened docs dot a dot example at 9:14 AM."),
            ("The keys ctrl+s I can't take back.", "The keys control s I can't take back."),
            ("Move \"a.pdf\" from OneDrive - Work\\Documents to Downloads", "Move a dot pdf from OneDrive , Work, Documents to Downloads"),
            ("It costs $12.50, or $3.", "It costs 12.50 dollars, or 3 dollars."),
            ("Press Esc.", "Press escape."),
            ("Settings", "Settings"),
            ("All done 😀", "All done"),
            ("Well done! 👩‍💻✅ Bye.", "Well done! Bye."),
            ("It is $12/month, or $5k.", "It is 12 dollars per month, or 5k dollars."),
            ("Shall I press \"Send\" in \"Weather? Nothing is sent.\"? It says send.", "Shall I press Send in Weather, Nothing is sent? It says send."),
            ("Type \"How are you? I am fine and hope to see you all on Frid\u{2026}\" into \"Message\"", "Type How are you, I am fine and hope to see you all on Frid and so on, into Message"),
            ("A 27\" screen fits. Take the big one.", "A 27 screen fits. Take the big one."),
            ("Press \"Save as\u{2026}\"", "Press Save as"),
            ("2+2 is 4.0 \u{2026}", "2+2 is 4.0"),
            ("", ""),
        ] {
            assert_eq!(spoken(shown), said);
        }
        assert_eq!(somebody("Set the volume to 40 percent at 9:14 AM."), "I set the volume to 40 percent at 9:14 AM.");
        assert_eq!(somebody("Done at 9:14 AM."), "Done at 9:14 AM.");
        assert_eq!(spoken(&"x".repeat(600)), "x".repeat(40) + " and so on");
        assert_eq!(question("Press \"Pay $12\" in \"Shop\""), "Shall I press \"Pay $12\" in \"Shop\"?");
        assert_eq!(question(""), "Shall I ?");
    }
    #[test]
    fn whatever_comes_nothing_breaks() {
        for w in ["\\", ".", "...", "$", "+", "\"\"", "é.ü", "a\\", "😀.😀", "$x", "_", "- - -", "Saved", "Set ", "ctrl+", "\u{2026}", "\"", "\"?", "$/", "€", "\u{4e2d}\u{6587}"] {
            spoken(w);
            question(w);
        }
        assert!(her_letters("Grüße, café 😀") && !her_letters("\u{4e2d}\u{6587}"));
    }
}
