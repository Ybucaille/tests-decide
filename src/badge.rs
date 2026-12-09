//! Proof badge: a flat SVG generated from the last `check` report. No network, no service.

use crate::check::Report;

const GREEN: &str = "#3fb950";
const RED: &str = "#e5534b";
const GREY: &str = "#555";

pub fn message(r: &Report) -> (String, &'static str) {
    if r.total == 0 {
        ("no cases".into(), GREY)
    } else if r.differing == 0 {
        (format!("{}/{} identical", r.total, r.total), GREEN)
    } else {
        (format!("{}/{} differ", r.differing, r.total), RED)
    }
}

pub fn svg(label: &str, r: &Report) -> String {
    let (msg, color) = message(r);
    render(label, &msg, color)
}

/// Rough text width for 11px Verdana/DejaVu: close enough for a badge.
fn width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            if c.is_ascii_uppercase() || c == 'm' || c == 'w' {
                8
            } else if "il.,:/1 ".contains(c) {
                4
            } else {
                7
            }
        })
        .sum::<usize>()
        + 12
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render(label: &str, msg: &str, color: &str) -> String {
    let (lw, mw) = (width(label), width(msg));
    let w = lw + mw;
    let (l, m) = (esc(label), esc(msg));
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="20" role="img" aria-label="{l}: {m}">
<title>{l}: {m}</title>
<clipPath id="r"><rect width="{w}" height="20" rx="3"/></clipPath>
<g clip-path="url(#r)"><rect width="{lw}" height="20" fill="#0d1117"/><rect x="{lw}" width="{mw}" height="20" fill="{color}"/></g>
<g fill="#fff" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11" text-anchor="middle">
<text x="{lx}" y="14">{l}</text><text x="{mx}" y="14">{m}</text></g>
</svg>
"##,
        lx = lw / 2,
        mx = lw + mw / 2,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(total: usize, differing: usize) -> Report {
        Report {
            total,
            identical: total - differing,
            differing,
            compared: String::new(),
            failures: vec![],
        }
    }

    #[test]
    fn green_and_red() {
        let ok = svg("tests-decide", &rep(1000, 0));
        assert!(ok.contains("1000/1000 identical") && ok.contains(GREEN));
        let bad = svg("tests-decide", &rep(1000, 15));
        assert!(bad.contains("15/1000 differ") && bad.contains(RED));
        assert!(svg("x", &rep(0, 0)).contains("no cases"));
    }
}
