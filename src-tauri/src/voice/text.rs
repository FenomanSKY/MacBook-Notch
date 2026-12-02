use crate::settings::Language;

#[derive(Clone, Copy)]
pub struct Formatter {
    language: Language,
    sentence: bool,
    space: bool,
}

impl Formatter {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            sentence: true,
            space: false,
        }
    }

    pub fn push(&mut self, raw: &str) -> String {
        let commands: &[(&str, &str)] = match self.language {
            Language::Id => &[
                ("tanda tanya", "?"),
                ("tanda seru", "!"),
                ("baris baru", "\n"),
                ("titik", "."),
                ("koma", ","),
            ],
            Language::En => &[
                ("question mark", "?"),
                ("exclamation mark", "!"),
                ("new line", "\n"),
                ("period", "."),
                ("comma", ","),
            ],
        };
        let lower = raw.to_lowercase();
        let mut words = lower
            .split_whitespace()
            .filter(|word| !repeated_letter(word))
            .peekable();
        let mut output = String::new();
        while let Some(word) = words.next() {
            let command = commands.iter().find_map(|(phrase, punctuation)| {
                let (first, second) = phrase.split_once(' ').unwrap_or((phrase, ""));
                (first == word && (second.is_empty() || words.peek() == Some(&second)))
                    .then_some((second, *punctuation))
            });
            if let Some((second, punctuation)) = command {
                if !second.is_empty() {
                    words.next();
                }
                output.push_str(punctuation);
                self.sentence = punctuation != "," || self.sentence;
                self.space = punctuation != "\n";
                continue;
            }
            if self.space {
                output.push(' ');
            }
            if self.sentence {
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    output.extend(first.to_uppercase());
                    output.push_str(chars.as_str());
                }
            } else {
                output.push_str(word);
            }
            self.sentence = word.ends_with(['.', '?', '!']);
            self.space = true;
        }
        output
    }
}

fn repeated_letter(word: &str) -> bool {
    let bytes = word.as_bytes();
    // Sustained mic noise can yield long runs of a single letter from the decoder.
    bytes.len() >= 8
        && bytes[0].is_ascii_alphabetic()
        && bytes.iter().all(|&letter| letter == bytes[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_commands_and_preserves_context_across_endpoints() {
        for (language, first, second, result) in [
            (
                Language::Id,
                "  HALO   KOMA SELAMAT PAGI",
                "TANDA TANYA ÉLÉNA TANDA SERU BARIS BARU HARI INI TITIK LANJUT",
                "Halo, selamat pagi? Éléna!\nHari ini. Lanjut",
            ),
            (
                Language::En,
                "HELLO COMMA GOOD MORNING",
                "QUESTION MARK ÉLÉNA EXCLAMATION MARK NEW LINE TODAY PERIOD AGAIN",
                "Hello, good morning? Éléna!\nToday. Again",
            ),
        ] {
            let mut formatter = Formatter::new(language);
            assert_eq!(formatter.push(first) + &formatter.push(second), result);
        }
    }

    #[test]
    fn whitespace_and_plain_words_do_not_trigger_enter() {
        let mut formatter = Formatter::new(Language::En);
        assert_eq!(formatter.push("WORD\n  NEW"), "Word new");
        assert_eq!(formatter.push("LINER"), " liner");
        assert_eq!(formatter.push(""), "");
    }

    #[test]
    fn discards_long_repeated_letter_tokens_and_keeps_spoken_words() {
        let mut formatter = Formatter::new(Language::Id);
        assert_eq!(
            formatter.push("HALO GUYS Iiiiiiiiiiiii AAAAaaaaaaaa UUUUUUUUUU nnnnnnnnnn"),
            "Halo guys"
        );
        assert_eq!(formatter.push("TITIK YA YA YA HMMM"), ". Ya ya ya hmmm");
    }
}
