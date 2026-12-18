//! Offline schematic previews. Only emit numeric SVG geometry and escaped text.
use super::inspect::Catalog;
use roxmltree::Node;
use std::fmt::Write;
fn attr<'a>(n: Node<'a, '_>, name: &str) -> &'a str {
    n.attributes()
        .find(|a| a.name() == name)
        .map_or("", |a| a.value())
}
fn number(s: &str, fallback: f32) -> f32 {
    s.trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0. && *v <= 8192.)
        .unwrap_or(fallback)
}
fn color(c: &str, t: &Catalog, default: &str) -> String {
    let c = t.literal(c).trim_start_matches('#');
    if !c.is_ascii() || !c.chars().all(|c| c.is_ascii_hexdigit()) {
        return default.into();
    }
    match c.len() {
        3 | 6 => format!("#{c}"),
        4 => format!("#{}{}", &c[1..], &c[..1]),
        8 => format!("#{}{}", &c[2..], &c[..2]),
        _ => default.into(),
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn shape(n: Node<'_, '_>, t: &Catalog, out: &mut String) {
    let child = |tag| n.children().find(|v| v.tag_name().name() == tag);
    let fill = child("solid").map_or("none".into(), |v| color(attr(v, "color"), t, "none"));
    let stroke =
        child("stroke").map_or("#86bce3".into(), |v| color(attr(v, "color"), t, "#86bce3"));
    let width = child("stroke").map_or(1., |v| number(attr(v, "width"), 1.));
    let r = child("corners").map_or(0., |v| number(attr(v, "radius"), 0.));
    let geo = match attr(n, "shape") {
        "oval" | "ring" => "ellipse cx='96' cy='56' rx='88' ry='49'".to_owned(),
        "line" => "path d='M8 56 H184'".into(),
        _ => format!("rect x='8' y='6' width='176' height='100' rx='{r}'"),
    };
    let _ = write!(
        out,
        "<{geo} fill='{fill}' stroke='{stroke}' stroke-width='{width}'/>"
    );
}
fn drawable(n: Node<'_, '_>, t: &Catalog, out: &mut String) {
    match n.tag_name().name() {
        "shape" => shape(n, t, out),
        "vector" => {
            let w = number(attr(n, "viewportWidth"), 24.).max(1.);
            let h = number(attr(n, "viewportHeight"), 24.).max(1.);
            let scale = (192. / w).min(112. / h);
            let _ = write!(
                out,
                "<g transform='translate({} {}) scale({scale})'>",
                (192. - scale * w) / 2.,
                (112. - scale * h) / 2.
            );
            for el in n
                .descendants()
                .filter(|v| v.tag_name().name() == "path")
                .take(512)
            {
                let d = attr(el, "pathData");
                if d.len() > 262144
                    || !d
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b", .-+\t\r\n".contains(&c))
                {
                    continue;
                }
                let fill = color(
                    attr(el, "fillColor"),
                    t,
                    if attr(el, "strokeColor").is_empty() {
                        "#76dcff"
                    } else {
                        "none"
                    },
                );
                let stroke = color(attr(el, "strokeColor"), t, "none");
                let sw = number(attr(el, "strokeWidth"), 1.);
                let _ = write!(
                    out,
                    "<path d='{d}' fill='{fill}' stroke='{stroke}' stroke-width='{sw}'/>"
                );
            }
            out.push_str("</g>");
        }
        _ => {
            let value = attr(n, "drawable");
            let fill = color(
                if value.is_empty() {
                    attr(n, "color")
                } else {
                    value
                },
                t,
                "#334459",
            );
            let _ = write!(
                out,
                "<rect width='192' height='112' fill='{fill}'/><text x='4' y='58' fill='white' font-size='10'>{}</text>",
                escape(t.literal(value))
            );
        }
    }
}
fn layout(n: Node<'_, '_>, t: &Catalog, out: &mut String, area: [f32; 4], depth: usize) {
    let [x, y, w, h] = area;
    if w < 4. || h < 4. || depth > 12 || out.len() > 256000 {
        return;
    }
    let tag = n.tag_name().name().rsplit('.').next().unwrap_or("");
    let text = t.literal(attr(n, "text"));
    let content = if text.is_empty() { tag } else { text };
    let fill = color(
        attr(n, "background"),
        t,
        if tag.contains("Button") {
            "#28699c"
        } else {
            "#192b3e"
        },
    );
    let fg = color(attr(n, "textColor"), t, "#d1e8ff");
    let label = escape(&content.chars().take((w / 6.) as usize).collect::<String>());
    let _ = write!(
        out,
        "<rect x='{x}' y='{y}' width='{w}' height='{h}' rx='3' fill='{fill}' stroke='#63819b'/><text x='{}' y='{}' font-size='10' fill='{fg}'>{label}</text>",
        x + 4.,
        y + 13.
    );
    let kids = n
        .children()
        .filter(|k| k.is_element() && attr(*k, "visibility") != "gone")
        .take(80)
        .collect::<Vec<_>>();
    let horizontal = attr(n, "orientation") == "horizontal";
    let mut left = if horizontal { w - 8. } else { h - 22. };
    let mut offset = 0.;
    for (i, child) in kids.iter().enumerate() {
        let length = number(
            attr(
                *child,
                if horizontal {
                    "layout_width"
                } else {
                    "layout_height"
                },
            ),
            0.,
        );
        let slot = if length > 0. {
            length.min(left)
        } else {
            left / (kids.len() - i) as f32
        };
        let rect = if horizontal {
            [x + 4. + offset, y + 18., slot - 3., h - 22.]
        } else {
            [x + 4., y + 18. + offset, w - 8., slot - 3.]
        };
        layout(*child, t, out, rect, depth + 1);
        offset += slot;
        left -= slot;
    }
}
pub fn preview(p: &str, s: &str, t: &Catalog) -> Option<String> {
    if !p.ends_with(".xml") || s.len() > 2 << 20 {
        return None;
    }
    let doc = roxmltree::Document::parse(s).ok()?;
    let root = doc.root_element();
    let mut out = String::new();
    let (w, h) = match root.tag_name().name() {
        "resources" if root.children().any(|n| n.has_tag_name("color")) => {
            let mut count = 0;
            for n in root.children().filter(|n| n.has_tag_name("color")).take(12) {
                let value = color(n.text().unwrap_or("").trim(), t, "#808080");
                let name = escape(attr(n, "name"));
                let y = count * 26;
                let _ = write!(
                    out,
                    "<rect x='0' y='{y}' width='34' height='22' fill='{value}'/><text x='43' y='{}' fill='#86bce3' font-size='13'>{name}</text>",
                    y + 16
                );
                count += 1
            }
            (320, count * 26)
        }
        "vector" | "shape" => {
            drawable(root, t, &mut out);
            (192, 112)
        }
        "selector" => {
            for (i, item) in root
                .children()
                .filter(Node::is_element)
                .take(12)
                .enumerate()
            {
                let _ = write!(out, "<g transform='translate(0 {})'>", i * 136);
                drawable(
                    item.children().find(Node::is_element).unwrap_or(item),
                    t,
                    &mut out,
                );
                let state = item
                    .attributes()
                    .filter(|a| a.name().starts_with("state_"))
                    .map(|a| format!("{}={}", a.name(), a.value()))
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = write!(
                    out,
                    "<text y='125' fill='#86bce3' font-size='9'>{}</text></g>",
                    escape(if state.is_empty() { "default" } else { &state })
                );
            }
            (
                192,
                136 * root
                    .children()
                    .filter(Node::is_element)
                    .count()
                    .clamp(1, 12),
            )
        }
        tag if p.starts_with("res/layout")
            || tag.ends_with("Layout")
            || matches!(
                tag,
                "ScrollView" | "merge" | "layout" | "TextView" | "Button" | "ImageView"
            ) =>
        {
            layout(root, t, &mut out, [2., 2., 356., 636.], 0);
            (360, 640)
        }
        _ => return None,
    };
    Some(format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' viewBox='0 0 {w} {h}'>{out}</svg>"
    ))
}

pub(super) fn live(p: &str, s: &str) -> Option<iced::widget::svg::Handle> {
    if s.len() > 512 << 10 {
        return None;
    }
    let svg = if p.ends_with(".svg") {
        let doc = roxmltree::Document::parse(s).ok()?;
        if doc.root_element().tag_name().name() != "svg"
            || doc.descendants().any(|n| {
                n.is_element()
                    && (matches!(
                        n.tag_name().name(),
                        "image" | "script" | "foreignObject" | "style" | "use"
                    ) || n.attributes().any(|a| {
                        a.name() == "href"
                            || a.value().contains("url(") && !a.value().contains("url(#")
                    }))
            })
        {
            return None;
        }
        s.to_owned()
    } else {
        preview(p, s, &Catalog::default())?
    };
    Some(iced::widget::svg::Handle::from_memory(svg.into_bytes()))
}
