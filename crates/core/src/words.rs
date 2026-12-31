//! touches: nothing
//! Words on buttons. A word here can only add a question. A name that is not here proves nothing.

/// Buttons that delete, send, buy, install, share or give rights, in the languages Windows programs come in.
const RISKY: &[&str] = &[
    // English
    "delete",
    "remove",
    "erase",
    "discard",
    "don't save",
    "dont save",
    "empty recycle bin",
    "empty trash",
    "format",
    "reset",
    "wipe",
    "clear all",
    "clear history",
    "overwrite",
    "replace",
    "uninstall",
    "send",
    "reply",
    "post",
    "publish",
    "share",
    "tweet",
    "forward",
    "invite",
    "submit",
    "upload",
    "call",
    "dial",
    "buy",
    "pay",
    "purchase",
    "order",
    "checkout",
    "check out",
    "subscribe",
    "unsubscribe",
    "donate",
    "transfer",
    "withdraw",
    "bid",
    "book",
    "reserve",
    "rent",
    "place order",
    "upgrade",
    "renew",
    "install",
    "run",
    "execute",
    "allow",
    "grant",
    "accept",
    "agree",
    "approve",
    "authorize",
    "authorise",
    "trust",
    "permit",
    "enable macros",
    "enable content",
    "enable editing",
    "sign out",
    "log out",
    "sign in",
    "log in",
    "shut down",
    "restart",
    "reboot",
    "sleep",
    "hibernate",
    "disable",
    "turn off",
    "deactivate",
    "block",
    "revoke",
    "merge",
    "deploy",
    "drop",
    "terminate",
    "end task",
    "kill",
    "force",
    "sign",
    "vote",
    "apply",
    "cancel subscription",
    "close account",
    "leave",
    // German
    "löschen",
    "entfernen",
    "verwerfen",
    "nicht speichern",
    "senden",
    "absenden",
    "antworten",
    "veröffentlichen",
    "teilen",
    "kaufen",
    "bezahlen",
    "zahlen",
    "bestellen",
    "kostenpflichtig",
    "abonnieren",
    "überweisen",
    "buchen",
    "installieren",
    "zulassen",
    "erlauben",
    "akzeptieren",
    "zustimmen",
    "bestätigen",
    "genehmigen",
    "abmelden",
    "herunterfahren",
    "neu starten",
    "zurücksetzen",
    "ausführen",
    "deinstallieren",
    "ersetzen",
    "überschreiben",
    // French
    "supprimer",
    "effacer",
    "retirer",
    "envoyer",
    "répondre",
    "publier",
    "partager",
    "acheter",
    "payer",
    "commander",
    "s'abonner",
    "réserver",
    "installer",
    "autoriser",
    "accepter",
    "confirmer",
    "valider",
    "désinstaller",
    "ne pas enregistrer",
    "remplacer",
    "se déconnecter",
    "éteindre",
    "redémarrer",
    "virement",
    "exécuter",
    // Spanish and Portuguese
    "eliminar",
    "borrar",
    "quitar",
    "enviar",
    "responder",
    "publicar",
    "compartir",
    "comprar",
    "pagar",
    "pedir",
    "suscribirse",
    "reservar",
    "instalar",
    "permitir",
    "aceptar",
    "confirmar",
    "desinstalar",
    "no guardar",
    "reemplazar",
    "cerrar sesión",
    "apagar",
    "reiniciar",
    "transferir",
    "ejecutar",
    "excluir",
    "remover",
    "compartilhar",
    "assinar",
    "aceitar",
    "não salvar",
    "substituir",
    "desligar",
    "sair",
    // Italian
    "elimina",
    "rimuovi",
    "invia",
    "rispondi",
    "pubblica",
    "condividi",
    "acquista",
    "compra",
    "paga",
    "ordina",
    "abbonati",
    "prenota",
    "installa",
    "consenti",
    "accetta",
    "conferma",
    "disinstalla",
    "non salvare",
    "sostituisci",
    "esci",
    "arresta",
    "riavvia",
    "trasferisci",
    "esegui",
    // Dutch
    "verwijderen",
    "wissen",
    "verzenden",
    "versturen",
    "beantwoorden",
    "publiceren",
    "delen",
    "kopen",
    "betalen",
    "bestellen",
    "abonneren",
    "boeken",
    "installeren",
    "toestaan",
    "accepteren",
    "bevestigen",
    "niet opslaan",
    "vervangen",
    "afmelden",
    "afsluiten",
    "opnieuw opstarten",
    "uitvoeren",
    // Swedish, Norwegian, Danish, Finnish
    "ta bort",
    "radera",
    "skicka",
    "svara",
    "publicera",
    "dela",
    "köp",
    "betala",
    "beställ",
    "prenumerera",
    "boka",
    "installera",
    "tillåt",
    "godkänn",
    "bekräfta",
    "avinstallera",
    "spara inte",
    "ersätt",
    "slett",
    "fjern",
    "svar",
    "publiser",
    "kjøp",
    "betal",
    "bestill",
    "godta",
    "tillat",
    "bekreft",
    "slet",
    "køb",
    "afinstaller",
    "tillad",
    "poista",
    "lähetä",
    "osta",
    "maksa",
    "tilaa",
    "asenna",
    "salli",
    "hyväksy",
    "vahvista",
    "avslutt",
    // Polish, Czech, Turkish
    "usuń",
    "wyślij",
    "odpowiedz",
    "opublikuj",
    "udostępnij",
    "kup",
    "zapłać",
    "zamów",
    "zainstaluj",
    "zezwól",
    "akceptuj",
    "potwierdź",
    "odinstaluj",
    "nie zapisuj",
    "smazat",
    "odeslat",
    "koupit",
    "zaplatit",
    "povolit",
    "sil",
    "gönder",
    "yanıtla",
    "yayınla",
    "paylaş",
    "satın al",
    "öde",
    "sipariş",
    "yükle",
    "izin ver",
    "kabul et",
    "onayla",
    "kaldır",
];

/// Small words that mean yes to whatever the window asks.
const YES: &[&str] = &[
    "yes",
    "ok",
    "okay",
    "confirm",
    "continue",
    "proceed",
    "next",
    "finish",
    "done",
    "ja",
    "oui",
    "sí",
    "si",
    "sim",
    "sì",
    "tak",
    "ano",
    "evet",
    "weiter",
    "continuer",
    "continuar",
    "continua",
    "volgende",
    "fortsätt",
    "retry",
    "got it",
];

const MONEY: &[char] = &['$', '€', '£', '¥', '₹', '₩', '₽', '₺', '₪', '₿'];
const MONEY_CODES: &[&str] = &["usd", "eur", "gbp", "chf", "jpy", "cad", "aud", "sek", "nok", "dkk", "pln", "inr", "brl"];

pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = true;
    for c in s.chars() {
        // Shortcut marks, zero-width characters and joiners must not hide a word.
        if matches!(c, '&' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{00ad}') {
            continue;
        }
        let c = if matches!(c, '’' | '‘' | '`') { '\'' } else { c };
        if c.is_alphanumeric() || c == '\'' {
            out.extend(c.to_lowercase());
            gap = false;
        } else if !gap {
            out.push(' ');
            gap = true;
        }
    }
    out.trim_end().to_string()
}

fn holds(text: &str, word: &str) -> bool {
    let hay = format!(" {text} ");
    hay.contains(&format!(" {word} "))
}

pub fn risky(name: &str) -> Option<&'static str> {
    let p = plain(name);
    RISKY.iter().copied().find(|w| holds(&p, &plain(w)))
}

pub fn yes_word(name: &str) -> bool {
    let p = plain(name);
    YES.iter().any(|w| p == *w)
}

pub fn money(name: &str) -> bool {
    if name.chars().any(|c| MONEY.contains(&c)) {
        return true;
    }
    let p = plain(name);
    p.chars().any(|c| c.is_ascii_digit()) && MONEY_CODES.iter().any(|w| holds(&p, w))
}

/// Letters outside the Latin alphabet: the lists above can't judge them. Letters dressed up as Latin ones land here too.
pub fn foreign_script(name: &str) -> bool {
    name.chars().any(|c| c.is_alphabetic() && !matches!(c, '\u{0000}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}'))
}

/// Nothing a person could read: empty, only signs, or a lone symbol from an icon font.
pub fn nameless(name: &str) -> bool {
    !name.chars().any(|c| c.is_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_risky_words() {
        for n in ["Delete", "&Delete", "Pay now", "Jetzt kaufen", "Löschen", "Supprimer", "Don’t Save", "Send\u{200b}", "SEND", "De\u{00ad}lete", "Ta bort", "Remove…"] {
            assert!(risky(n).is_some(), "{n}");
        }
        for n in ["Save", "Bold", "Sender", "Payload", "Orderly", "Search", "Postal code", "Runway"] {
            assert!(risky(n).is_none(), "{n}");
        }
    }
    #[test]
    fn money_and_scripts() {
        assert!(money("Continue for $12") && money("12 EUR") && !money("Page 12"));
        assert!(foreign_script("מחק") && foreign_script("删除") && foreign_script("Sеnd"), "the last one has a Cyrillic e");
        assert!(!foreign_script("Größe ändern"));
        assert!(nameless("") && nameless("…") && nameless("\u{e74d}") && !nameless("B"));
    }
}
