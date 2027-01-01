//! touches: nothing
//! His own hands on the mouse and the keys. While she points, presses or types, they mean: let go. This file tells a hand that
//! wants the PC from a bump against the desk.

/// What a mouse or a keyboard did. Which key it was is looked at here and nowhere kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// The mouse moved by so many dots, to the right and down.
    Moved(i32, i32),
    /// A mouse button went down, or the wheel turned.
    Button,
    /// This key went down, by its number in Windows.
    Key(u32),
}

/// Less than this within `TOGETHER_MS` is a bump, or a mouse that trembles on its place.
const FAR: i32 = 25;
const TOGETHER_MS: u64 = 400;
/// Keys that change nothing in the window in front: volume and music, and F13 to F24, which hardly any program listens to.
fn aside(key: u32) -> bool {
    matches!(key, 0 | 0xFF | 0xAD..=0xB3 | 0x7C..=0x87)
}

#[derive(Debug, Default)]
pub struct Grip {
    since: u64,
    way: (i32, i32),
}
impl Grip {
    /// Does he want the mouse or the keys for himself? `hers`: keys that talk to her, such as the talk key and Esc.
    pub fn takes(&mut self, now: u64, t: Touch, hers: &[u32]) -> bool {
        match t {
            Touch::Moved(x, y) => {
                if now.saturating_sub(self.since) > TOGETHER_MS {
                    *self = Grip { since: now, way: (0, 0) };
                }
                self.way = (self.way.0.saturating_add(x), self.way.1.saturating_add(y));
                self.way.0.saturating_abs().max(self.way.1.saturating_abs()) >= FAR
            }
            Touch::Button => true,
            Touch::Key(k) => !hers.contains(&k) && !aside(k),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ESC: u32 = 0x1B;

    #[test]
    fn a_hand_on_the_mouse_and_a_bump() {
        let mut g = Grip::default();
        assert!(!g.takes(1000, Touch::Moved(9, 2), &[]) && !g.takes(1010, Touch::Moved(9, 2), &[]), "a bump");
        assert!(g.takes(1020, Touch::Moved(9, 2), &[]), "and on it goes");
        // A bump every second adds up to nothing.
        assert!((1..20).all(|n| !g.takes(1020 + n * 1000, Touch::Moved(20, 0), &[])));
        // A mouse that trembles goes nowhere, however long it does.
        assert!((0..500).all(|n| !g.takes(50_000 + n * 8, Touch::Moved(if n % 2 == 0 { 3 } else { -3 }, 0), &[])));
        assert!(g.takes(90_000, Touch::Moved(0, -40), &[]) && g.takes(99_000, Touch::Button, &[]));
        assert!(Grip::default().takes(1, Touch::Moved(i32::MIN, i32::MIN), &[]));
    }
    #[test]
    fn keys_that_are_his_and_keys_that_are_hers() {
        let mut g = Grip::default();
        for (key, his) in [(0x41, true), (0x0D, true), (0x11, true), (0x70, true), (ESC, false), (0x78, false), (0xAF, false), (0x7E, false), (0, false)] {
            assert_eq!(g.takes(1, Touch::Key(key), &[ESC, 0x78]), his, "{key:#x}");
        }
    }
}
