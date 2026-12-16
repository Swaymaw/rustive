use super::paths::{atomic, read_text, Result};
use serde_json::Value;
use std::path::Path;

const DEFAULT: &str = include_str!("../../theme.json");
const COLORS: [&str; 20] = [
    "background",
    "surface",
    "sidebar",
    "text",
    "muted",
    "border",
    "editor",
    "hover",
    "focus",
    "keyword",
    "string",
    "comment",
    "number",
    "macro",
    "type",
    "accent",
    "accent_ink",
    "accent_soft",
    "success",
    "danger",
];
const MINMAX: [(&str, f64, f64); 7] = [
    ("font_size", 11., 24.),
    ("code_size", 10., 23.),
    ("line_height", 1.2, 2.2),
    ("sidebar_width", 170., 400.),
    ("radius", 0., 24.),
    ("navigator_indent", 8., 32.),
    ("cell_gap", 8., 32.),
];
pub fn defaults() -> Value {
    serde_json::from_str(DEFAULT).expect("bundled theme")
}
pub fn load(path: &Path) -> Result<Value> {
    if !path.exists() {
        return Ok(defaults());
    }
    validate(
        serde_json::from_str(&read_text(path, 16384)?)
            .map_err(|e| format!("Invalid theme.json: {e}"))?,
    )
}
pub fn validate(v: Value) -> Result<Value> {
    let entries = v.as_object().ok_or("Theme must be a JSON object.")?;
    let mut theme = defaults();
    for (key, val) in entries {
        if key == "extensions" {
            let config = val
                .as_object()
                .ok_or("Extensions must be a map of named switches.")?;
            if config.len() > 128
                || config
                    .iter()
                    .any(|(k, v)| !super::extensions::valid_id(k) || !v.is_boolean())
            {
                return Err("Invalid extension switches.".into());
            }
        } else if COLORS.contains(&key.as_str()) {
            let s = val.as_str().ok_or_else(|| format!("{key}: use #RRGGBB"))?;
            if s.len() != 7
                || !s.starts_with('#')
                || !s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            {
                return Err(format!("{key}: use #RRGGBB"));
            }
        } else if let Some((_, low, high)) = MINMAX.iter().find(|(n, _, _)| n == key) {
            if !val.as_f64().is_some_and(|n| n >= *low && n <= *high) {
                return Err(format!("{key}: enter a number from {low} to {high}"));
            }
        } else if matches!(key.as_str(), "font" | "code_font") {
            if !matches!(val.as_str(), Some("system" | "serif" | "mono" | "humanist")) {
                return Err(format!("{key}: select system, serif, mono, or humanist"));
            }
        } else {
            return Err(format!("Unknown theme field {key:?}"));
        }
        theme[key] = val.clone();
    }
    Ok(theme)
}
pub fn store(path: &Path, v: Value) -> Result<Value> {
    let v = validate(v)?;
    atomic(
        path,
        serde_json::to_string_pretty(&v)
            .map_err(|e| e.to_string())?
            .as_bytes(),
        None,
    )?;
    Ok(v)
}
fn font(name: &str) -> &str {
    match name {
        "serif" => "Georgia, 'Times New Roman', serif",
        "mono" => "ui-monospace, SFMono-Regular, Consolas, monospace",
        "humanist" => "Verdana, Tahoma, sans-serif",
        _ => "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
    }
}
pub fn css(theme: &Value) -> String {
    let mut out = ":root {".to_owned();
    for (k, css) in [
        ("background", "bg"),
        ("surface", "surface"),
        ("sidebar", "side"),
        ("text", "ink"),
        ("muted", "muted"),
        ("border", "line"),
        ("editor", "code"),
        ("hover", "active"),
        ("focus", "focus"),
        ("keyword", "syntax-keyword"),
        ("string", "syntax-string"),
        ("comment", "syntax-comment"),
        ("number", "syntax-number"),
        ("macro", "syntax-macro"),
        ("type", "syntax-type"),
        ("accent", "accent"),
        ("accent_ink", "accent-ink"),
        ("accent_soft", "accent-soft"),
        ("success", "success"),
        ("danger", "danger"),
    ] {
        out.push_str(&format!("--{css}:{};", theme[k].as_str().unwrap()));
    }
    for (k, _, _) in MINMAX {
        let unit = if k == "line_height" { "" } else { "px" };
        out.push_str(&format!("--{}:{}{unit};", k.replace('_', "-"), theme[k]));
    }
    out.push_str(&format!(
        "--ui-font:{};--code-font:{};}}",
        font(theme["font"].as_str().unwrap()),
        font(theme["code_font"].as_str().unwrap())
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn theme_cannot_inject_css() {
        for invalid in [
            json!({"keyword":"#112233;display:none"}),
            json!({"font":"url(https://elsewhere.invalid/font)"}),
            json!({"code_size":250}),
            json!({"line_height":0.3}),
            json!({"unknown":true}),
        ] {
            assert!(validate(invalid.clone()).is_err(), "{invalid}");
        }
        let valid = validate(json!({"keyword":"#102030","font_size":18})).unwrap();
        let output = css(&valid);
        assert!(output.contains("--syntax-keyword:#102030"));
        assert!(output.contains("--font-size:18px"));
        assert!(output.contains("--surface:#FFFFFF"));
    }
}
