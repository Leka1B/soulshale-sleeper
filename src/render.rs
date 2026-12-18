//! Placeholder substitution, legacy `&` conversion, native markup and click components.

use std::fmt::Write as _;

use soulshale_plugin::Text;

use crate::config::Format;

/// Formats `sleepers / eligible * 100` with at most two fraction digits, half-even, capped at
/// 100. `eligible == 0` is treated as 1, matching the original.
pub fn format_percent(sleepers: u32, eligible: u32) -> String {
    let eligible = eligible.max(1);
    let sleepers = sleepers.min(eligible);
    format_ratio(u64::from(sleepers), u64::from(eligible))
}

/// Formats an arbitrary nonnegative ratio as a percentage with up to two fraction digits,
/// half-even. Used for tests and messages.
pub fn format_ratio(numerator: u64, denominator: u64) -> String {
    let denominator = denominator.max(1);
    let scaled = u128::from(numerator) * 10_000;
    let den = u128::from(denominator);
    let mut q = scaled / den;
    let r = scaled % den;
    // Half-even tie break.
    if r * 2 > den || (r * 2 == den && q % 2 == 1) {
        q += 1;
    }
    let whole = q / 100;
    let frac = q % 100;
    if frac == 0 {
        whole.to_string()
    } else if frac % 10 == 0 {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    }
}

/// `ceil(eligible * percentage / 100)` using integers.
pub fn count_needed(eligible: u32, percentage: i64) -> i64 {
    let total = i128::from(eligible.max(1)) * i128::from(percentage) + 99;
    let needed = total / 100;
    i64::try_from(needed).unwrap_or(i64::MAX)
}

/// Single-pass replacement of `%name%` tokens. Values are not expanded again; unknown tokens
/// stay literal. The output buffer is cleared and reused.
pub fn render(template: &str, pairs: &[(&str, &str)], out: &mut String) {
    out.clear();
    let mut rest = template;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let mut matched = false;
        for (key, value) in pairs {
            let after_percent = &rest[1..];
            if let Some(after) = after_percent
                .strip_prefix(*key)
                .and_then(|s| s.strip_prefix('%'))
            {
                out.push_str(value);
                rest = after;
                matched = true;
                break;
            }
        }
        if !matched {
            out.push('%');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
}

const LEGACY_COLORS: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

#[derive(Clone, Copy, Default)]
struct LegacyStyle {
    color: Option<&'static str>,
    obfuscated: bool,
    bold: bool,
    italic: bool,
    underlined: bool,
    strikethrough: bool,
}

impl LegacyStyle {
    fn apply(&mut self, code: char) {
        match code {
            '0'..='9' => {
                *self = Self {
                    color: LEGACY_COLORS
                        .get(usize::try_from(code as u32 - '0' as u32).unwrap_or(0))
                        .copied(),
                    ..Self::default()
                };
            }
            'a'..='f' => {
                *self = Self {
                    color: LEGACY_COLORS
                        .get(usize::try_from(code as u32 - 'a' as u32).unwrap_or(0) + 10)
                        .copied(),
                    ..Self::default()
                };
            }
            'k' => self.obfuscated = true,
            'l' => self.bold = true,
            'm' => self.strikethrough = true,
            'n' => self.underlined = true,
            'o' => self.italic = true,
            'r' => *self = Self::default(),
            _ => {}
        }
    }

    fn flush(self, out: &mut String, run: &mut String) {
        if run.is_empty() {
            return;
        }
        if let Some(color) = self.color {
            out.push('<');
            out.push_str(color);
            out.push('>');
        }
        if self.obfuscated {
            out.push_str("<obfuscated>");
        }
        if self.bold {
            out.push_str("<bold>");
        }
        if self.italic {
            out.push_str("<italic>");
        }
        if self.underlined {
            out.push_str("<underlined>");
        }
        if self.strikethrough {
            out.push_str("<strikethrough>");
        }
        for c in run.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '<' => out.push_str("\\<"),
                c => out.push(c),
            }
        }
        if self.strikethrough {
            out.push_str("</strikethrough>");
        }
        if self.underlined {
            out.push_str("</underlined>");
        }
        if self.italic {
            out.push_str("</italic>");
        }
        if self.bold {
            out.push_str("</bold>");
        }
        if self.obfuscated {
            out.push_str("</obfuscated>");
        }
        if let Some(color) = self.color {
            out.push_str("</");
            out.push_str(color);
            out.push('>');
        }
        run.clear();
    }
}

/// Converts `&` legacy color/format codes into native markup. Legacy text is escaped so literal
/// `<` and `\` stay literal.
pub fn legacy_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut run = String::new();
    let mut style = LegacyStyle::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&'
            && let Some(&next) = chars.peek()
        {
            let code = next.to_ascii_lowercase();
            if "0123456789abcdefklmnor".contains(code) {
                style.flush(&mut out, &mut run);
                chars.next();
                style.apply(code);
                continue;
            }
        }
        run.push(c);
    }
    style.flush(&mut out, &mut run);
    out
}

/// Converts a rendered message into a `Text` in the configured format. Empty messages return
/// `None`.
pub fn to_text(rendered: &str, format: Format) -> Option<Text> {
    if rendered.is_empty() {
        return None;
    }
    Some(match format {
        Format::Legacy => Text::mini(&legacy_markup(rendered)),
        Format::Native => Text::mini(rendered),
    })
}

/// Builds a chat component for a vote button: the rendered label with a `run_command` click.
pub fn click_button(rendered: &str, format: Format, command: &str) -> Text {
    let inner = match format {
        Format::Legacy => Text::mini(&legacy_markup(rendered)).as_str().to_owned(),
        Format::Native => Text::mini(rendered).as_str().to_owned(),
    };
    let mut json = String::from("{\"text\":\"\",\"extra\":");
    if inner.starts_with('[') {
        json.push_str(&inner);
    } else {
        json.push('[');
        json.push_str(&inner);
        json.push(']');
    }
    json.push_str(",\"click_event\":{\"action\":\"run_command\",\"command\":\"");
    push_json_string(&mut json, command);
    json.push_str("\"}}");
    Text::json(json)
}

fn push_json_string(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_formatting_golden() {
        assert_eq!(format_percent(0, 4), "0");
        assert_eq!(format_percent(1, 4), "25");
        assert_eq!(format_percent(1, 3), "33.33");
        assert_eq!(format_percent(2, 3), "66.67");
        assert_eq!(format_percent(1, 8), "12.5");
        assert_eq!(format_percent(1, 16), "6.25");
        assert_eq!(format_percent(1, 32), "3.12");
        assert_eq!(format_percent(3, 32), "9.38");
        assert_eq!(format_percent(5, 4), "100");
        assert_eq!(format_percent(1, 0), "100");
        assert_eq!(format_ratio(0, 1), "0");
        assert_eq!(format_ratio(100, 1), "10000");
        assert_eq!(format_ratio(1, 6), "16.67");
        assert_eq!(format_ratio(125, 1000), "12.5");
    }

    #[test]
    fn count_needed_ceiling() {
        assert_eq!(count_needed(0, 25), 1);
        assert_eq!(count_needed(4, 25), 1);
        assert_eq!(count_needed(5, 25), 2);
        assert_eq!(count_needed(1, 0), 0);
        assert_eq!(count_needed(3, 100), 3);
        assert_eq!(count_needed(3, 33), 1);
        assert_eq!(count_needed(4, 33), 2);
    }

    #[test]
    fn render_is_single_pass_and_keeps_unknown() {
        let mut out = String::new();
        render(
            "%player% %count% %percent% %unknown% %player%",
            &[("player", "%count%"), ("count", "3"), ("percent", "75%")],
            &mut out,
        );
        assert_eq!(out, "%count% 3 75% %unknown% %count%");
    }

    #[test]
    fn legacy_conversion() {
        assert_eq!(
            legacy_markup("&aSleep &l> &7text"),
            "<green>Sleep </green><green><bold>> </bold></green><gray>text</gray>"
        );
        assert_eq!(legacy_markup("&z & done"), "&z & done");
        assert_eq!(legacy_markup("&Ahi"), "<green>hi</green>");
        assert_eq!(legacy_markup("&a<red> &\\"), "<green>\\<red> &\\\\</green>");
    }

    #[test]
    fn native_and_legacy_text_and_empty_skip() {
        assert!(to_text("", Format::Legacy).is_none());
        assert_eq!(
            to_text("&aHi", Format::Legacy).map(|t| (t.is_json(), t.as_str().to_owned())),
            Some((true, r#"["",{"text":"Hi","color":"green"}]"#.to_owned()))
        );
        let native = to_text("<gold>Hi", Format::Native).expect("text");
        assert!(native.is_json());
        assert_eq!(native.as_str(), r#"["",{"text":"Hi","color":"gold"}]"#);
        let literal = to_text("<nope> Hi", Format::Native).expect("literal");
        assert_eq!(literal.as_str(), r#"["",{"text":"<nope> Hi"}]"#);
    }

    #[test]
    fn click_buttons_are_json_with_run_command() {
        let yes = click_button("&a&lYes", Format::Legacy, "/sleep yes");
        assert_eq!(
            yes.as_str(),
            r#"{"text":"","extra":["",{"text":"Yes","color":"green","bold":true}],"click_event":{"action":"run_command","command":"/sleep yes"}}"#
        );
        let no = click_button("<red><bold>No", Format::Native, "/sleep no");
        assert_eq!(
            no.as_str(),
            r#"{"text":"","extra":["",{"text":"No","color":"red","bold":true}],"click_event":{"action":"run_command","command":"/sleep no"}}"#
        );
    }
}
