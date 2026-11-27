use kargui::Locale;

/// Use the same locale as kargui's built-in controls and fall back to English.
pub(crate) trait LocaleText {
    fn text<'a>(self, english: &'a str, japanese: &'a str) -> &'a str;
}

impl LocaleText for Locale {
    fn text<'a>(self, english: &'a str, japanese: &'a str) -> &'a str {
        if self == Locale::Japanese {
            japanese
        } else {
            english
        }
    }
}
