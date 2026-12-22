//! Translated text.

use std::path::Path;

use gettextrs::{bind_textdomain_codeset, bindtextdomain, textdomain};

pub use gettextrs::gettext as tr;

const DOMAIN: &str = "pulse-game";

/// Marks for extraction a text that is translated where it is shown.
pub const fn msgid(text: &'static str) -> &'static str {
    text
}

/// GTK sets the locale when it starts.
pub fn init(share: &Path) -> Result<(), std::io::Error> {
    bindtextdomain(DOMAIN, share.join("locale"))?;
    bind_textdomain_codeset(DOMAIN, "UTF-8")?;
    textdomain(DOMAIN)?;
    Ok(())
}

/// Puts the values, in order, where a translated text has `%d`, `%s` or `%.2f`.
pub fn fill(template: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut text = String::new();
    let mut rest = template;
    for value in values {
        let Some((position, length)) = ["%d", "%s", "%.2f"]
            .iter()
            .filter_map(|mark| rest.find(mark).map(|position| (position, mark.len())))
            .min()
        else {
            break;
        };
        text += &rest[..position];
        text += &value.to_string();
        rest = &rest[position + length..];
    }
    text + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_marks_in_order() {
        assert_eq!(
            fill("PHASE %d! +%d ◇ %s", &[&2, &50, &"%d"]),
            "PHASE 2! +50 ◇ %d"
        );
        assert_eq!(fill("%.2fs OFF", &[&"0.04"]), "0.04s OFF");
    }
}
