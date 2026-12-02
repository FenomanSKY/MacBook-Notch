#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chord {
    pub modifiers: u32,
    pub key: u32,
}

pub fn parse(value: &str) -> Option<Chord> {
    let mut pieces = value.split('+').peekable();
    let mut modifiers = 0;
    while let Some(piece) = pieces.next() {
        if pieces.peek().is_none() {
            let key = match piece {
                "Space" => 0x20,
                "Delete" => 0x2e,
                "Insert" => 0x2d,
                "Home" => 0x24,
                "End" => 0x23,
                "PageUp" => 0x21,
                "PageDown" => 0x22,
                "ArrowLeft" => 0x25,
                "ArrowUp" => 0x26,
                "ArrowRight" => 0x27,
                "ArrowDown" => 0x28,
                "Enter" => 0x0d,
                _ => match piece.as_bytes() {
                    [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => u32::from(*c),
                    [b'F', ..] => {
                        let number = piece[1..].parse::<u32>().ok()?;
                        if !(1..=24).contains(&number)
                            || number == 12
                            || piece != format!("F{number}")
                        {
                            return None;
                        }
                        0x6f + number
                    }
                    _ => return None,
                },
            };
            let reserved = modifiers & 8 != 0
                || (key == 0x2e && modifiers & 3 == 3)
                || (key == 0x20 && modifiers == 1)
                || (key == 0x73 && modifiers == 1)
                || (key == 0x0d && modifiers == 1);
            return (modifiers != 0 && !reserved).then_some(Chord { modifiers, key });
        }
        let bit = match piece {
            "Alt" => 1,
            "Ctrl" => 2,
            "Shift" => 4,
            "Win" => 8,
            _ => return None,
        };
        if modifiers & bit != 0 {
            return None;
        }
        modifiers |= bit;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    None,
}

pub fn action(hold: bool, pressed: bool, listening: bool) -> Action {
    match (hold, pressed, listening) {
        (_, true, false) => Action::Start,
        (false, true, true) | (true, false, true) => Action::Stop,
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_chords() {
        assert_eq!(
            parse("Ctrl+Alt+Space"),
            Some(Chord {
                modifiers: 3,
                key: 32
            })
        );
        assert_eq!(
            parse("Shift+Ctrl+F9"),
            Some(Chord {
                modifiers: 6,
                key: 0x78
            })
        );
        for key in [
            "Space",
            "Win+L",
            "Alt+Ctrl+Delete",
            "Ctrl+Ctrl+A",
            "Ctrl+F12",
            "Ctrl+F01",
            "Alt+F4",
            "Alt+Space",
            "Ctrl+",
            "Win+Shift+A",
        ] {
            assert_eq!(parse(key), None, "{key}");
        }
    }

    #[test]
    fn toggle_and_hold() {
        use Action::*;
        assert_eq!(action(false, true, false), Start);
        assert_eq!(action(false, false, true), None);
        assert_eq!(action(false, true, true), Stop);
        assert_eq!(action(true, true, false), Start);
        assert_eq!(action(true, true, true), None);
        assert_eq!(action(true, false, true), Stop);
    }
}
