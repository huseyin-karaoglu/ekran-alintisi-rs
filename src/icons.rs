//! Fluent tarzı çizgi ikonlar (SVG) — Python sürümündeki `app/icons.py` ile birebir aynı yollar.
//! 24x24 viewBox, yalnız çizgi (stroke) tabanlı; {c} renkle değişir.

pub const SVG_TMPL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round">{b}</svg>"#;

pub const BODIES: &[(&str, &str)] = &[
    ("new", r#"M12 5v14M5 12h14"#),
    ("rect", r#"M4 6h16v12H4z"#),
    ("freeform", r#"M12 4c4.4 0 8 2.6 8 6s-3.6 6.2-8 6.2-8-2.6-8-6S7.6 4 12 4zM7.2 15.9c-.9 1.8-.2 4 1.9 4.1 1.5.1 2.5-1.2 1.8-2.6"#),
    ("window", r#"M3 5h18v14H3zM3 9h18"#),
    ("full", r#"M4 9V4h5M20 15v5h-5M15 4h5v5M9 20H4v-5"#),
    ("video", r#"M3 6h12v12H3zM15 10l6-3.2v10.4L15 14z"#),
    ("timer", r#"M12 21a8 8 0 100-16 8 8 0 000 16zM12 9v4l2.5 2M9 2h6"#),
    ("perfect", r#"M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9zM18.5 15.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z"#),
    ("eyedropper", r#"M17.5 3.5a2.1 2.1 0 013 3L17 10l-3-3zM14.5 7.5l-9 9L5 20l3.5-.5 9-9"#),
    ("pen", r#"M4 20l4.2-.9L19 8.3l-3.3-3.3L5 15.8zM14.5 6.2l3.3 3.3"#),
    ("highlighter", r#"M4 20h7M8.5 16.5l8.3-11.2 3 2.2-8.3 11.2zM6.5 18.5l2-2"#),
    ("eraser", r#"M8 20h12M4.5 15.5l7.5-8 4.5 4.2-6.5 6.8H6.3zM8.8 12.2l4.4 4.2"#),
    ("shapes", r#"M4 4h8v8H4zM15.5 15.5m-4.5 0a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0"#),
    ("emoji", r#"M12 21a9 9 0 100-18 9 9 0 000 18zM8.5 14.2c1.8 2.2 5.2 2.2 7 0M9 9.5h.01M15 9.5h.01"#),
    ("crop", r#"M7 3v14h14M3 7h14v14"#),
    ("text", r#"M5 6h14M12 6v13M9 19h6"#),
    ("undo", r#"M9 14L4 9l5-5M4 9h10a6 6 0 010 12H8"#),
    ("redo", r#"M15 14l5-5-5-5M20 9H10a6 6 0 000 12h6"#),
    ("copy", r#"M9 9h10v10H9zM5 15V5h10"#),
    ("save", r#"M5 5h11l3 3v11H5zM8 5v5h8V5M8 19v-6h8v6"#),
    ("saveas", r#"M4 5h12l3 3v5M8 5v5h7V5M4 19V5M8 19H4M14 20l5.2-5.2 1.9 1.9L16 21.9h-2z"#),
    ("share", r#"M12 15V4M8 8l4-4 4 4M5 14v5h14v-5"#),
    ("search", r#"M11 17a6 6 0 100-12 6 6 0 000 12zM20 20l-4.4-4.4M8.5 11h5M11 8.5v5"#),
    ("settings", r#"M18.6 10.0L21.1 10.2L21.1 13.8L18.6 14.0L18.1 15.2L19.7 17.2L17.2 19.7L15.2 18.1L14.0 18.6L13.8 21.1H10.2L10.0 18.6L8.8 18.1L6.8 19.7L4.3 17.2L5.9 15.2L5.4 14.0L2.9 13.8V10.2L5.4 10.0L5.9 8.8L4.3 6.8L6.8 4.3L8.8 5.9L10.0 5.4L10.2 2.9H13.8L14.0 5.4L15.2 5.9L17.2 4.3L19.7 6.8L18.1 8.8Z M12 14.4a2.4 2.4 0 100-4.8 2.4 2.4 0 000 4.8z"#),
    ("more", r#"M5.5 12h.01M12 12h.01M18.5 12h.01"#),
    ("close", r#"M6 6l12 12M18 6L6 18"#),
    ("min", r#"M6 12h12"#),
    ("max", r#"M6 6h12v12H6z"#),
    ("play", r#"M8 5l11 7-11 7z"#),
    ("pause", r#"M8 5v14M16 5v14"#),
    ("stop", r#"M7 7h10v10H7z"#),
    ("mic", r#"M12 4a3 3 0 013 3v4a3 3 0 01-6 0V7a3 3 0 013-3zM6 11a6 6 0 0012 0M12 17v3M9 20h6"#),
    ("micoff", r#"M12 4a3 3 0 013 3v4a3 3 0 01-6 0V7a3 3 0 013-3zM6 11a6 6 0 0012 0M12 17v3M9 20h6M4 4l16 16"#),
    ("volume", r#"M4 9h3l4-3v12l-4-3H4zM15.5 9.3a3.8 3.8 0 010 5.4M18 7a7.4 7.4 0 010 10"#),
    ("volume_low", r#"M4 9h3l4-3v12l-4-3H4zM15.5 9.3a3.8 3.8 0 010 5.4"#),
    ("volume_off", r#"M4 9h3l4-3v12l-4-3H4zM15 9.5l5.5 5.5M20.5 9.5L15 15"#),
    ("rotate", r#"M20 12a8 8 0 11-2.4-5.7M20 4v4.2h-4.2"#),
    ("rotate_l", r#"M4 12a8 8 0 102.4-5.7M4 4v4.2h4.2"#),
    ("zoomin", r#"M11 17a6 6 0 100-12 6 6 0 000 12zM20 20l-4.4-4.4M8.5 11h5M11 8.5v5"#),
    ("zoomout", r#"M11 17a6 6 0 100-12 6 6 0 000 12zM20 20l-4.4-4.4M8.5 11h5"#),
    ("external", r#"M14 4h6v6M20 4l-9 9M10 6H5v13h13v-5"#),
    ("print", r#"M7 8V4h10v4M7 16H5V9h14v7h-2M7 13h10v7H7z"#),
    ("folder", r#"M4 7h6l2 2h8v10H4z"#),
    ("table", r#"M4 6h16v12H4zM4 10h16M4 14h16M10 6v12"#),
    ("redact", r#"M4 7h16v4H4zM8 15h12M8 19h7"#),
    ("select", r#"M6 4l12 7-5 1.2 3 6-1.9.9-3-6L8 15z"#),
    ("check", r#"M5 12.5l4.5 4.5L19 7.5"#),
    ("scan", r#"M4 8V5h3M20 8V5h-3M4 16v3h3M20 16v3h-3M8 9h8M8 12h8M8 15h5"#),
    ("gif", r#"M3 6h18v12H3zM7.5 6v12M16.5 6v12M3 10h4.5M3 14h4.5M16.5 10H21M16.5 14H21"#),
    ("trim", r#"M6 4v16M18 4v16M6 8h4M14 8h4M6 16h4M14 16h4"#),
    ("profile", r#"M12 12a4 4 0 100-8 4 4 0 000 8zM4.5 20a7.5 7.5 0 0115 0"#),
    ("theme", r#"M12 21a9 9 0 100-18 9 9 0 000 18zM12 3v18"#),
    ("repeat", r#"M17 2l4 4-4 4M3 11V9a3 3 0 013-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 01-3 3H3"#),
    ("lens", r#"M4 8V5h4M20 8V5h-4M4 16v3h4M20 16v3h-4M11 16a5 5 0 100-10 5 5 0 000 10zM17 19l-2.6-2.6"#),
    ("click", r#"M9 4v5h5M4 9l5 0M6.5 6.5L15 15l-4 .9 2 4.4-1.5.7-2-4.4L6.5 19z"#),
    ("mp4", r#"M4 6h16v12H4zM9 10l4 2-4 2zM15.5 10.5v3M18 10.5v3"#),
    ("gif2", r#"M4 6h16v12H4zM8 10.5h2.2v3H8zM13 10.5v3M15.5 10.5h2.5M15.5 12h2"#),
    ("sliders", r#"M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1M15 5v4M9 10v4M17 15v4"#),
];

pub fn body(name: &str) -> &'static str {
    BODIES
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
        .unwrap_or_else(|| BODIES.iter().find(|(k, _)| *k == "more").map(|(_, v)| *v).unwrap_or(""))
}

/// İkonun SVG belgesi (renk: "#rrggbb", kalınlık: 1.9 varsayılan).
pub fn svg(name: &str, color: &str, width: f32) -> String {
    SVG_TMPL
        .replace("{c}", color)
        .replace("{w}", &format!("{width}"))
        .replace("{b}", &format!("<path d=\"{}\"/>", body(name)))
}

/// Uygulama simgesi (256x256 viewBox).
pub const APP_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="#2b88ff"/><stop offset="1" stop-color="#60cdff"/>
</linearGradient>
</defs>
<rect x="8" y="8" width="240" height="240" rx="52" fill="url(#g)"/>
<rect x="52" y="62" width="152" height="132" rx="14" fill="#ffffff" fill-opacity="0.16" stroke="#ffffff" stroke-width="10"/>
<path d="M100 118 h56 M128 90 v56" stroke="#ffffff" stroke-width="10" stroke-linecap="round"/>
<path d="M176 176 l44 44" stroke="#ffffff" stroke-width="14" stroke-linecap="round"/>
<circle cx="164" cy="166" r="26" fill="none" stroke="#ffffff" stroke-width="12"/>
<path d="M60 62v-18h18M196 62v-18h-18M60 194v18h18" stroke="#ffffff" stroke-width="0" fill="none"/>
</svg>"##;
