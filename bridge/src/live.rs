//! Live settings: `settings.apply` JSON -> actions and the `settings.applied` reply
//!. `decide` is pure; `live_setting` is the hook Kyty's session socket calls.

use crate::{audio, kyty};
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Set at start from the configuration.
pub static FULLSCREEN: AtomicBool = AtomicBool::new(false);

#[derive(Default, Debug, PartialEq)]
pub struct Actions {
    pub size: Option<(u32, u32)>,
    pub haptic_gain: Option<f32>,
}

#[derive(Default)]
pub struct Decision {
    pub actions: Actions,
    /// raw JSON of the request's id
    id: String,
    /// (key, raw JSON value)
    applied: Vec<(String, String)>,
    values: Vec<(String, String)>,
    refused: Vec<(String, &'static str)>,
}

impl Decision {
    pub fn reply(&self) -> String {
        let object = |pairs: Vec<(&str, String)>| {
            let members: Vec<String> = pairs.iter().map(|(key, value)| format!("{}:{value}", quote(key))).collect();
            format!("{{{}}}", members.join(","))
        };
        let raw = |pairs: &[(String, String)]| object(pairs.iter().map(|(key, value)| (key.as_str(), value.clone())).collect());
        let refused = object(self.refused.iter().map(|(key, reason)| (key.as_str(), quote(reason))).collect());
        format!(
            r#"{{"type":"settings.applied","id":{},"applied":{},"values":{},"refused":{}}}"#,
            self.id,
            raw(&self.applied),
            raw(&self.values),
            refused
        )
    }

    fn refuse(&mut self, key: &str, reason: &'static str) {
        self.refused.push((key.into(), reason));
    }
}

pub fn decide(apply: &str, fullscreen: bool) -> Decision {
    let mut decision = Decision { id: "null".into(), ..Default::default() };
    let Some(message) = json::object(apply) else { return decision };
    let member = |name: &str| message.iter().find(|(key, _)| key == name).map(|(_, value)| *value);
    decision.id = member("id").unwrap_or("null").into();
    let Some(values) = member("values").and_then(json::object) else { return decision };
    for (key, value) in values {
        let whole: Option<u32> = value.parse().ok();
        match key.as_str() {
            // The cap is also a patch of the game's code, applied before the game starts.
            "display.fps" if matches!(whole, Some(30 | 60)) => decision.refuse(&key, "Applies at the next start"),
            "display.resolution" if resolution(value).is_some() => {
                if fullscreen {
                    decision.refuse(&key, "Leave fullscreen first");
                } else {
                    decision.actions.size = resolution(value);
                    decision.applied.push((key, value.into()));
                }
            }
            "controller.haptics" if whole.is_some_and(|percent| (100..=400).contains(&percent)) => {
                decision.actions.haptic_gain = Some(whole.unwrap() as f32 / 100.0);
                decision.values.push((key, value.into()));
            }
            _ => decision.refuse(&key, "Not supported"),
        }
    }
    decision
}

/// `"<width>x<height>"` as raw JSON, both 1..7680.
fn resolution(raw: &str) -> Option<(u32, u32)> {
    let (width, height) = raw.strip_prefix('"')?.strip_suffix('"')?.split_once('x')?;
    let side = |text: &str| text.parse().ok().filter(|pixels| (1..=7680).contains(pixels));
    Some((side(width)?, side(height)?))
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

fn apply(request: &str) -> String {
    let decision = decide(request, FULLSCREEN.load(Ordering::Relaxed));
    if let Some((width, height)) = decision.actions.size {
        unsafe { (kyty().set_window_size.unwrap())(width, height) };
    }
    if let Some(gain) = decision.actions.haptic_gain {
        audio::set_haptic_gain(gain);
    }
    decision.reply()
}

/// `KytyEmbedHooks.live_setting`: the reply stays valid until the next call.
pub unsafe extern "C" fn live_setting(apply_json: *const c_char) -> *const c_char {
    static REPLY: Mutex<Option<CString>> = Mutex::new(None);
    let reply = apply(CStr::from_ptr(apply_json).to_str().unwrap_or(""));
    REPLY.lock().unwrap().insert(CString::new(reply).unwrap_or_default()).as_ptr()
}

/// Just enough JSON: the members of one object, values as raw text.
mod json {
    fn skip_space(text: &str, at: usize) -> usize {
        at + text[at..].len() - text[at..].trim_start().len()
    }

    /// `at` is the opening quote; returns the decoded string and the index after the closing quote.
    fn string(text: &str, at: usize) -> Option<(String, usize)> {
        let mut out = String::new();
        let mut chars = text[at..].char_indices().skip(1);
        while let Some((offset, c)) = chars.next() {
            match c {
                '"' => return Some((out, at + offset + 1)),
                '\\' => match chars.next()?.1 {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }

    /// Index after the value starting at `at`.
    fn value_end(text: &str, at: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        match *bytes.get(at)? {
            b'"' => Some(string(text, at)?.1),
            b'{' | b'[' => {
                let (mut depth, mut i) = (0, at);
                loop {
                    match *bytes.get(i)? {
                        b'"' => i = string(text, i)?.1 - 1,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
            }
            _ => {
                let end = text[at..].find([',', '}', ']', ' ', '\n', '\t', '\r']).map_or(text.len(), |n| at + n);
                (end > at).then_some(end)
            }
        }
    }

    pub fn object(text: &str) -> Option<Vec<(String, &str)>> {
        let mut members = Vec::new();
        let mut at = skip_space(text, 0);
        if text.as_bytes().get(at) != Some(&b'{') {
            return None;
        }
        at = skip_space(text, at + 1);
        if text.as_bytes().get(at) == Some(&b'}') {
            return Some(members);
        }
        loop {
            if text.as_bytes().get(at) != Some(&b'"') {
                return None;
            }
            let (key, after_key) = string(text, at)?;
            at = skip_space(text, after_key);
            if text.as_bytes().get(at) != Some(&b':') {
                return None;
            }
            at = skip_space(text, at + 1);
            let end = value_end(text, at)?;
            members.push((key, &text[at..end]));
            at = skip_space(text, end);
            match text.as_bytes().get(at)? {
                b',' => at = skip_space(text, at + 1),
                b'}' => return Some(members),
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(values: &str) -> String {
        format!(r#"{{"type":"settings.apply","id":7,"values":{values}}}"#)
    }

    #[test]
    fn frame_cap() {
        for fps in [30, 60] {
            let d = decide(&request(&format!(r#"{{"display.fps":{fps}}}"#)), false);
            assert_eq!(d.actions, Actions::default());
            assert_eq!(
                d.reply(),
                r#"{"type":"settings.applied","id":7,"applied":{},"values":{},"refused":{"display.fps":"Applies at the next start"}}"#
            );
        }
        for bad in ["45", "\"60\"", "60.5", "null"] {
            let d = decide(&request(&format!(r#"{{"display.fps":{bad}}}"#)), false);
            assert_eq!(d.actions, Actions::default());
            assert!(d.reply().contains(r#""refused":{"display.fps":"Not supported"}"#), "{}", d.reply());
        }
    }

    #[test]
    fn resolution() {
        let d = decide(&request(r#"{"display.resolution":"2560x1440"}"#), false);
        assert_eq!(d.actions.size, Some((2560, 1440)));
        assert!(d.reply().contains(r#""applied":{"display.resolution":"2560x1440"}"#));
        for bad in ["\"abcx\"", "\"0x0\"", "\"9000x9000\"", "\"1920x\"", "\"1920x1080x2\"", "1920"] {
            let d = decide(&request(&format!(r#"{{"display.resolution":{bad}}}"#)), false);
            assert!(d.actions.size.is_none() && d.reply().contains("Not supported"), "{bad}");
        }
        let d = decide(&request(r#"{"display.resolution":"1920x1080"}"#), true);
        assert!(d.actions.size.is_none() && d.reply().contains("Leave fullscreen first"));
    }

    #[test]
    fn haptics_and_a_mixed_request() {
        let d = decide(&request(r#" { "controller.haptics" : 300, "display.fps": "x", "no\"pe": {"a":[1,"}"]} } "#), false);
        assert_eq!(d.actions, Actions { haptic_gain: Some(3.0), ..Default::default() });
        assert_eq!(
            d.reply(),
            r#"{"type":"settings.applied","id":7,"applied":{},"values":{"controller.haptics":300},"refused":{"display.fps":"Not supported","no\"pe":"Not supported"}}"#
        );
        for bad in ["50", "450", "\"200\"", "2.5"] {
            let d = decide(&request(&format!(r#"{{"controller.haptics":{bad}}}"#)), false);
            assert!(d.actions.haptic_gain.is_none() && d.reply().contains("Not supported"), "{bad}");
        }
    }

    #[test]
    fn requests_without_values_or_not_json() {
        let empty = r#"{"type":"settings.applied","id":8,"applied":{},"values":{},"refused":{}}"#;
        assert_eq!(decide(r#"{"type":"settings.apply","id":8}"#, false).reply(), empty);
        assert_eq!(decide(r#"{"id":8,"values":[1]}"#, false).reply(), empty);
        assert_eq!(decide(r#"{"id":"a-1","values":{}}"#, false).reply(), empty.replace('8', "\"a-1\""));
        for bad in ["", "[]", "{\"id\":", "{\"values\":{\"display.fps\":60}"] {
            let d = decide(bad, false);
            assert_eq!(d.actions, Actions::default(), "{bad}");
            assert_eq!(d.reply(), empty.replace('8', "null"));
        }
    }
}
