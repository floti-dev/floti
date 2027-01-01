//! Turns what was said into what was meant, as the speaker would have typed
//! it: without false starts and slips of the tongue, and with what they took
//! back undone.
//!
//! [`meant`] does it by rules round the [`Tag`]s of a tagger, a small model that
//! marks each word of a text, for a text cut in [`windows`] where it is long.
//! Without tags the rules work alone. What runs the model is the caller's.
//! Nothing here is kept, logged or read from the disk.

mod meant;
mod tags;
mod windows;

use floti_speech_text::words;

pub use meant::meant;
pub use tags::{Case, Kind, Mark, Tag};
pub use windows::{Window, windows};

/// A shorter text is as good as it gets.
const FEWEST_WORDS: usize = 4;

/// Whether a text is one to clean up: long enough, and in English as far as
/// can be told, which is all the rules know. Most words of a text in another
/// language are in no list of English ones.
pub fn is_for_cleanup(text: &str) -> bool {
    let said = text.split_whitespace().map(words::word_of);
    let said: Vec<String> = said.filter(|word| !word.is_empty()).collect();
    let spelled = said
        .iter()
        .filter(|word| word.contains(char::is_alphabetic));
    let (mut all, mut english) = (0, 0);
    for word in spelled {
        all += 1;
        english += usize::from(words::is_ordinary(word));
    }
    said.len() >= FEWEST_WORDS && english * 3 > all * 2
}

#[cfg(test)]
mod tests {
    use super::is_for_cleanup;

    #[test]
    fn only_english_texts_of_some_length_are_cleaned_up() {
        for text in [
            "Can you open the settings page and look at the second tab?",
            "Restart the pnpm dev server on deb12 and tail the log.",
            "Um, so the regex in parse_url breaks on localhost:5173, right?",
            "Merge it into main, please.",
        ] {
            assert!(is_for_cleanup(text), "{text}");
        }
        for text in [
            "",
            "Yes, do that.",
            "1 2 3 4 5",
            "Kannst du bitte die Seite mit den Einstellungen öffnen und nachsehen?",
            "Ich war in dem Haus, und der Hund ist mit mir gekommen.",
            "Peux-tu ouvrir la page des paramètres et regarder le deuxième onglet ?",
            "No preguntes qué puede hacer tu país por ti, pregunta qué puedes hacer tú.",
            "Puoi aprire la pagina delle impostazioni e guardare la seconda scheda?",
            "Kun je de pagina met de instellingen openen en naar het tweede tabblad kijken?",
            "Pode abrir a página de configurações e ver a segunda aba, por favor?",
            "Kan du öppna sidan med inställningar och titta på den andra fliken?",
            "Czy możesz otworzyć stronę ustawień i spojrzeć na drugą kartę?",
            "Можешь открыть страницу настроек и посмотреть вторую вкладку?",
            "設定ページを開いて 二番目の タブを 見て ください",
        ] {
            assert!(!is_for_cleanup(text), "{text}");
        }
    }
}
