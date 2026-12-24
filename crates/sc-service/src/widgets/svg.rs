//! A player's vector icon, read from an SVG file and turned into plain geometry for the page
//! (docs/widget-format-v1.md, section 6a). No string from the file reaches the page: every shape
//! becomes one path of our own commands (M, L, C, Z) in absolute coordinates, with groups and
//! transforms folded in, and the paint is re-written from parsed values.
//!
//! Only plain geometry is read: `path`, `circle`, `ellipse`, `rect`, `line`, `polyline`,
//! `polygon` and `g`. Editor metadata is skipped and reported. Anything that can run, load,
//! link or paint beyond a flat colour is refused by name.

use std::f64::consts::PI;

use serde::Serialize;

pub const MAX_SVG_BYTES: usize = 64 * 1024;
/// Elements of any kind in one file.
pub const MAX_ELEMENTS: usize = 2000;
/// Shapes drawn from one file.
pub const MAX_SHAPES: usize = 500;
/// Group levels below the root.
pub const MAX_NESTING: usize = 8;
pub const MAX_PATH_COMMANDS: usize = 5000;
/// Points written for one icon, a cubic counting three.
pub const MAX_POINTS: usize = 20_000;
pub const MAX_COORD: f64 = 1e5;

/// `"none"`, `"currentColor"` or `"#rrggbb"`, written by us from the parsed colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    None,
    Current,
    Rgb([u8; 3]),
}

impl Serialize for Paint {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::None => s.serialize_str("none"),
            Self::Current => s.serialize_str("currentColor"),
            Self::Rgb([r, g, b]) => s.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    Nonzero,
    Evenodd,
}

/// One shape as the page gets it: `{ "t": "path", "d", "fill", "stroke", "sw", ... }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shape {
    pub t: &'static str,
    pub d: String,
    pub fill: Paint,
    pub stroke: Paint,
    pub sw: f64,
    pub cap: Cap,
    pub join: Join,
    pub rule: Rule,
    #[serde(skip_serializing_if = "is_one")]
    pub opacity: f64,
    /// The stroke's dash lengths, as stroke-dasharray gives them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<Vec<f64>>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_one(v: &f64) -> bool {
    (*v - 1.0).abs() < f64::EPSILON
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Icon {
    pub view_box: [f64; 4],
    pub shapes: Vec<Shape>,
    /// Points written, for the board's total.
    #[serde(skip)]
    pub points: usize,
    /// What was left out as harmless: editor metadata and properties this app does not draw.
    #[serde(skip)]
    pub skipped: Vec<String>,
}

/// Read one SVG file's bytes into an icon, or say why not.
pub fn convert(bytes: &[u8]) -> Result<Icon, String> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err(format!("is larger than {} KiB", MAX_SVG_BYTES / 1024));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: u32::try_from(MAX_ELEMENTS * 4).unwrap_or(u32::MAX),
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, options).map_err(|e| match e {
        roxmltree::Error::DtdDetected => {
            "has a DOCTYPE (entities are never read); remove it".to_owned()
        }
        roxmltree::Error::NodesLimitReached => "has too many parts".to_owned(),
        e => format!("is not readable SVG: {e}"),
    })?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return Err("is not an SVG file (no <svg> root)".into());
    }
    let mut reader = Reader {
        out: Vec::new(),
        skipped: Vec::new(),
        elements: 0,
        points: 0,
    };
    // Anywhere in the file, before the root included: a stylesheet can be named in one.
    if doc.root().descendants().any(|n| n.is_pi()) {
        return Err("has a processing instruction; not read".into());
    }
    let view_box = view_box(root)?;
    let style = Style::default().inherit(root, &mut reader)?;
    let m = match root.attribute("transform") {
        Some(t) => transform(t)?,
        None => IDENTITY,
    };
    if !style.hidden {
        reader.children(root, m, &style, 0)?;
    }
    Ok(Icon {
        view_box,
        shapes: reader.out,
        points: reader.points,
        skipped: reader.skipped,
    })
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const INKSCAPE_NS: &str = "http://www.inkscape.org/namespaces/inkscape";
const SODIPODI_NS: &str = "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd";

fn view_box(root: roxmltree::Node) -> Result<[f64; 4], String> {
    let parsed = if let Some(vb) = root.attribute("viewBox") {
        let n = numbers(vb).ok_or("viewBox must be four numbers")?;
        <[f64; 4]>::try_from(n.as_slice()).map_err(|_| "viewBox must be four numbers")?
    } else {
        let size = |name| root.attribute(name).and_then(length);
        match (size("width"), size("height")) {
            (Some(w), Some(h)) => [0.0, 0.0, w, h],
            _ => return Err("has no viewBox".into()),
        }
    };
    if parsed[2] <= 0.0 || parsed[3] <= 0.0 || parsed.iter().any(|v| v.abs() > MAX_COORD) {
        return Err("viewBox must have a size above 0 and within 100000".into());
    }
    Ok(parsed.map(round))
}

type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn multiply(m: Matrix, n: Matrix) -> Matrix {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

fn apply(m: Matrix, (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

#[derive(Debug, Clone)]
struct Style {
    fill: Paint,
    stroke: Paint,
    sw: f64,
    cap: Cap,
    join: Join,
    rule: Rule,
    opacity: f64,
    dash: Option<Vec<f64>>,
    /// `display="none"`: the element and all inside it are not drawn.
    hidden: bool,
}

impl Default for Style {
    /// SVG's own initial values.
    fn default() -> Self {
        Self {
            fill: Paint::Rgb([0, 0, 0]),
            stroke: Paint::None,
            sw: 1.0,
            cap: Cap::Butt,
            join: Join::Miter,
            rule: Rule::Nonzero,
            opacity: 1.0,
            dash: None,
            hidden: false,
        }
    }
}

/// Attributes read nowhere and harmless: names, editor state, sizes the viewBox stands for.
fn ignored_attribute(a: &roxmltree::Attribute) -> bool {
    matches!(a.namespace(), Some(INKSCAPE_NS | SODIPODI_NS))
        || a.namespace() == Some("http://www.w3.org/XML/1998/namespace")
        || matches!(
            a.name(),
            "id" | "class"
                | "version"
                | "width"
                | "height"
                | "x"
                | "y"
                | "preserveAspectRatio"
                | "role"
                | "focusable"
                | "enable-background"
        )
        || a.name().starts_with("aria-")
        || a.name().starts_with("data-")
}

const PAINT_PROPS: &[&str] = &[
    "fill",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "fill-rule",
    "opacity",
    "stroke-dasharray",
];
const MAX_DASHES: usize = 16;

/// Properties that change nothing an icon draws here (`clip-rule` matters only with a clip path,
/// which is refused): skipped and reported.
const HARMLESS_PROPS: &[&str] = &[
    "clip-rule",
    "shape-rendering",
    "color-rendering",
    "image-rendering",
    "text-rendering",
    "color-interpolation",
    "color-interpolation-filters",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "letter-spacing",
    "word-spacing",
    "writing-mode",
    "direction",
    "overflow",
    "enable-background",
];

/// Properties read only at their initial value (`a|b` for several), since the page has no way to
/// draw another; any other value is refused.
const AT_DEFAULT_ONLY: &[(&str, &str)] = &[
    ("visibility", "visible"),
    ("fill-opacity", "1"),
    ("stroke-opacity", "1"),
    ("stroke-miterlimit", "4"),
    ("stroke-dashoffset", "0"),
    ("color", "currentColor|currentcolor"),
    ("paint-order", "normal"),
    ("vector-effect", "none"),
    ("mix-blend-mode", "normal"),
];

/// Properties that change what is drawn in a way this app cannot show.
const REFUSED_PROPS: &[(&str, &str)] = &[
    ("filter", "uses a filter, not supported"),
    ("mask", "uses a mask, not supported"),
    ("clip-path", "uses a clip path, not supported"),
    ("marker-start", "uses markers, not supported"),
    ("marker-mid", "uses markers, not supported"),
    ("marker-end", "uses markers, not supported"),
    ("marker", "uses markers, not supported"),
];

impl Style {
    /// This element's paint over the inherited one, from its attributes and its style attribute.
    fn inherit(mut self, node: roxmltree::Node, reader: &mut Reader) -> Result<Self, String> {
        let mut declared: Vec<(String, String)> = Vec::new();
        for a in node.attributes() {
            let (name, value) = (a.name(), a.value());
            check_value(name, value)?;
            if a.namespace().is_none() && name.starts_with("on") {
                return Err(format!(
                    "has an event handler ({}); scripts are not read",
                    clip(name)
                ));
            }
            if name == "href" || name == "base" {
                return Err("links to another file or address (href); not read".into());
            }
            if ignored_attribute(&a) || is_geometry(node.tag_name().name(), name) {
                continue;
            }
            if name == "style" && a.namespace().is_none() {
                for decl in value.split(';') {
                    let Some((k, v)) = decl.split_once(':') else {
                        if !decl.trim().is_empty() {
                            return Err("its style attribute is not plain declarations".into());
                        }
                        continue;
                    };
                    declared.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
                }
                continue;
            }
            if a.namespace().is_some() {
                reader.skip(format!("attribute {}", clip(name)));
                continue;
            }
            declared.push((name.to_owned(), value.trim().to_owned()));
        }
        for (name, value) in declared {
            if let Some((_, reason)) = REFUSED_PROPS.iter().find(|(p, _)| *p == name) {
                if value != "none" {
                    return Err((*reason).into());
                }
                continue;
            }
            if let Some((_, default)) = AT_DEFAULT_ONLY.iter().find(|(p, _)| *p == name) {
                if !default.split('|').any(|d| d == value) && value != "inherit" {
                    return Err(format!(
                        "{} {} is not supported; only {}",
                        clip(&name),
                        short(&value),
                        default.replace('|', " or ")
                    ));
                }
                continue;
            }
            if name == "display" {
                self.hidden = value == "none";
                continue;
            }
            if HARMLESS_PROPS.contains(&name.as_str()) {
                reader.skip(format!("property {}", clip(&name)));
                continue;
            }
            if !PAINT_PROPS.contains(&name.as_str()) {
                return Err(format!(
                    "{} is not read by this app and could change the drawing; remove it",
                    clip(&name)
                ));
            }
            if matches!(value.as_str(), "inherit" | "unset" | "") {
                continue;
            }
            match name.as_str() {
                "fill" => self.fill = paint(&value)?,
                "stroke" => self.stroke = paint(&value)?,
                "stroke-width" => {
                    self.sw = length(&value)
                        .filter(|w| *w >= 0.0 && *w <= MAX_COORD)
                        .ok_or_else(|| {
                            format!("stroke-width {} is not a plain number", short(&value))
                        })?;
                }
                "stroke-linecap" => {
                    self.cap = match value.as_str() {
                        "butt" => Cap::Butt,
                        "round" => Cap::Round,
                        "square" => Cap::Square,
                        _ => {
                            return Err(format!(
                                "stroke-linecap {} is not one SVG has",
                                short(&value)
                            ));
                        }
                    };
                }
                "stroke-linejoin" => {
                    self.join = match value.as_str() {
                        "miter" | "miter-clip" | "arcs" => Join::Miter,
                        "round" => Join::Round,
                        "bevel" => Join::Bevel,
                        _ => {
                            return Err(format!(
                                "stroke-linejoin {} is not one SVG has",
                                short(&value)
                            ));
                        }
                    };
                }
                "fill-rule" => {
                    self.rule = match value.as_str() {
                        "nonzero" => Rule::Nonzero,
                        "evenodd" => Rule::Evenodd,
                        _ => return Err(format!("fill-rule {} is not one SVG has", short(&value))),
                    };
                }
                "stroke-dasharray" => {
                    self.dash = if value == "none" {
                        None
                    } else {
                        let dashes = numbers(&value)
                            .filter(|d| {
                                !d.is_empty()
                                    && d.len() <= MAX_DASHES
                                    && d.iter().all(|v| *v >= 0.0)
                            })
                            .ok_or_else(|| {
                                format!("stroke-dasharray {} is not plain numbers", short(&value))
                            })?;
                        Some(dashes)
                    };
                }
                "opacity" => {
                    let o = number(&value)
                        .filter(|o| (0.0..=1.0).contains(o))
                        .ok_or_else(|| {
                            format!("opacity {} is not a number from 0 to 1", short(&value))
                        })?;
                    self.opacity *= o;
                }
                _ => {}
            }
        }
        Ok(self)
    }
}

/// Refused wherever it is: a script address, or a reference to anything outside the file.
fn check_value(name: &str, value: &str) -> Result<(), String> {
    let lower = value.to_ascii_lowercase();
    let squeezed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squeezed.contains("javascript:")
        || squeezed.contains("vbscript:")
        || squeezed.starts_with("data:")
    {
        return Err(format!(
            "{} holds an address; scripts and links are not read",
            clip(name)
        ));
    }
    if squeezed.contains("url(") {
        return Err(if matches!(name, "fill" | "stroke" | "style") {
            "uses a gradient or pattern (url(...)), not supported".to_owned()
        } else {
            format!(
                "{} refers to something else (url(...)); not read",
                clip(name)
            )
        });
    }
    if squeezed.contains("expression(") || squeezed.contains("@import") {
        return Err(format!("{} holds a style expression; not read", clip(name)));
    }
    Ok(())
}

/// An element or attribute name from the file, cut to 40 characters for a message.
fn clip(name: &str) -> String {
    name.chars().take(40).collect()
}

fn short(s: &str) -> String {
    serde_json::to_string(&s.chars().take(40).collect::<String>()).expect("a string serializes")
}

fn is_geometry(element: &str, attr: &str) -> bool {
    let keys: &[&str] = match element {
        "path" => &["d"],
        "circle" => &["cx", "cy", "r"],
        "ellipse" => &["cx", "cy", "rx", "ry"],
        "rect" => &["x", "y", "width", "height", "rx", "ry"],
        "line" => &["x1", "y1", "x2", "y2"],
        "polyline" | "polygon" => &["points"],
        "svg" => &["viewBox"],
        _ => &[],
    };
    keys.contains(&attr) || attr == "transform"
}

const NAMED: &[(&str, [u8; 3])] = &[
    ("black", [0, 0, 0]),
    ("white", [255, 255, 255]),
    ("red", [255, 0, 0]),
    ("lime", [0, 255, 0]),
    ("green", [0, 128, 0]),
    ("blue", [0, 0, 255]),
    ("yellow", [255, 255, 0]),
    ("cyan", [0, 255, 255]),
    ("aqua", [0, 255, 255]),
    ("magenta", [255, 0, 255]),
    ("fuchsia", [255, 0, 255]),
    ("gray", [128, 128, 128]),
    ("grey", [128, 128, 128]),
    ("silver", [192, 192, 192]),
    ("maroon", [128, 0, 0]),
    ("olive", [128, 128, 0]),
    ("teal", [0, 128, 128]),
    ("navy", [0, 0, 128]),
    ("purple", [128, 0, 128]),
    ("orange", [255, 165, 0]),
];

fn paint(value: &str) -> Result<Paint, String> {
    let v = value.trim().to_ascii_lowercase();
    if v == "none" || v == "transparent" {
        return Ok(Paint::None);
    }
    if v == "currentcolor" {
        return Ok(Paint::Current);
    }
    if let Some(digits) = v.strip_prefix('#') {
        let nibble = |i: usize| u8::from_str_radix(&digits[i..=i], 16).ok();
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
        let rgb = match digits.len() {
            3 | 4 if digits.is_ascii() => {
                [nibble(0), nibble(1), nibble(2)].map(|n| n.map(|n| n * 17))
            }
            6 | 8 if digits.is_ascii() => [byte(0), byte(2), byte(4)],
            _ => [None; 3],
        };
        if let [Some(r), Some(g), Some(b)] = rgb {
            return Ok(Paint::Rgb([r, g, b]));
        }
    }
    if let Some(inner) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split([',', ' ']).filter(|p| !p.is_empty()).collect();
        let channel = |p: &str| match p.strip_suffix('%') {
            Some(pc) => pc.parse::<f64>().ok().map(|f| f * 2.55),
            None => p.parse::<f64>().ok(),
        };
        let rgb: Vec<u8> = parts
            .iter()
            .filter_map(|p| channel(p))
            .filter(|c| c.is_finite())
            .map(|c| c.clamp(0.0, 255.0).round() as u8)
            .collect();
        if let ([_, _, _], [r, g, b]) = (parts.as_slice(), rgb.as_slice()) {
            return Ok(Paint::Rgb([*r, *g, *b]));
        }
    }
    if let Some((_, rgb)) = NAMED.iter().find(|(n, _)| *n == v) {
        return Ok(Paint::Rgb(*rgb));
    }
    Err(format!(
        "colour {} is not one this app reads (use #rrggbb)",
        short(value)
    ))
}

struct Reader {
    out: Vec<Shape>,
    skipped: Vec<String>,
    elements: usize,
    points: usize,
}

/// Skipped as harmless, and reported as skipped.
fn is_metadata(node: roxmltree::Node) -> bool {
    let tag = node.tag_name();
    matches!(tag.namespace(), Some(INKSCAPE_NS | SODIPODI_NS))
        || matches!(tag.name(), "metadata" | "title" | "desc")
        || (tag.name() == "defs" && !node.children().any(|c| c.is_element()))
}

fn refusal(name: &str) -> String {
    let why = match name {
        "script" => "has a script; scripts are not read",
        "style" => "has a <style> sheet; export with presentation attributes instead",
        "use" => "uses <use>, not supported; expand it in the editor",
        "image" => "has an image; only vector shapes are read",
        "text" | "tspan" | "textPath" => "has text; turn it into paths in the editor",
        "foreignObject" => "has a foreignObject; not read",
        "a" => "has a link; not read",
        "filter" | "feGaussianBlur" | "feOffset" | "feBlend" => "uses a filter, not supported",
        "mask" => "uses a mask, not supported",
        "clipPath" => "uses a clip path, not supported",
        "linearGradient" | "radialGradient" | "stop" => "uses a gradient, not supported",
        "pattern" => "uses a pattern, not supported",
        "animate" | "animateMotion" | "animateTransform" | "set" | "mpath" => {
            "has an animation, not supported"
        }
        "defs" => "has definitions (gradients, symbols), not supported",
        "symbol" | "marker" => "uses symbols or markers, not supported",
        "switch" | "iframe" | "video" | "audio" | "canvas" => "has embedded content; not read",
        _ => "",
    };
    if why.is_empty() {
        format!("has <{}>, not supported", clip(name))
    } else {
        why.to_owned()
    }
}

impl Reader {
    fn skip(&mut self, what: String) {
        if !self.skipped.contains(&what) {
            self.skipped.push(what);
        }
    }

    fn children(
        &mut self,
        parent: roxmltree::Node,
        m: Matrix,
        style: &Style,
        depth: usize,
    ) -> Result<(), String> {
        for node in parent.children() {
            if !node.is_element() {
                continue;
            }
            self.elements += 1;
            if self.elements > MAX_ELEMENTS {
                return Err(format!("has more than {MAX_ELEMENTS} elements"));
            }
            if is_metadata(node) {
                let tag = node.tag_name();
                let prefix = match tag.namespace() {
                    Some(INKSCAPE_NS) => "inkscape:",
                    Some(SODIPODI_NS) => "sodipodi:",
                    _ => "",
                };
                self.skip(format!("<{prefix}{}>", clip(tag.name())));
                continue;
            }
            let tag = node.tag_name();
            if tag.namespace() != Some(SVG_NS) {
                return Err(format!(
                    "has <{}> from another XML language; not read",
                    clip(tag.name())
                ));
            }
            let name = tag.name();
            if !matches!(
                name,
                "g" | "path" | "circle" | "ellipse" | "rect" | "line" | "polyline" | "polygon"
            ) {
                return Err(refusal(name));
            }
            let style = style.clone().inherit(node, self)?;
            if style.hidden {
                continue;
            }
            let m = match node.attribute("transform") {
                Some(t) => multiply(m, transform(t)?),
                None => m,
            };
            if name == "g" {
                if depth + 1 > MAX_NESTING {
                    return Err(format!("nests groups more than {MAX_NESTING} deep"));
                }
                self.children(node, m, &style, depth + 1)?;
                continue;
            }
            if node.children().any(|c| c.is_element()) {
                let inner = node
                    .children()
                    .find(|c| c.is_element())
                    .expect("an element child");
                return Err(refusal(inner.tag_name().name()));
            }
            let segments = shape(node)?;
            if segments.is_empty() {
                continue;
            }
            self.emit(&segments, m, &style)?;
        }
        Ok(())
    }

    fn emit(&mut self, segments: &[Seg], m: Matrix, style: &Style) -> Result<(), String> {
        if self.out.len() == MAX_SHAPES {
            return Err(format!("has more than {MAX_SHAPES} shapes"));
        }
        // The one limit on a path the page gets, after arcs and curves are converted.
        if segments.len() > MAX_PATH_COMMANDS {
            return Err(format!("path has more than {MAX_PATH_COMMANDS} commands"));
        }
        let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        let mut d = String::new();
        for seg in segments {
            let pts: &[(f64, f64)] = match seg {
                Seg::M(p) | Seg::L(p) => std::slice::from_ref(p),
                Seg::C(a, b, c) => &[*a, *b, *c],
                Seg::Z => &[],
            };
            d.push(match seg {
                Seg::M(_) => 'M',
                Seg::L(_) => 'L',
                Seg::C(..) => 'C',
                Seg::Z => 'Z',
            });
            for (i, p) in pts.iter().enumerate() {
                let (x, y) = apply(m, *p);
                if !x.is_finite() || !y.is_finite() || x.abs() > MAX_COORD || y.abs() > MAX_COORD {
                    return Err("a coordinate is past 100000 or not a number".into());
                }
                if i > 0 {
                    d.push(' ');
                }
                d.push_str(&format!("{} {}", round(x), round(y)));
            }
            self.points += pts.len();
        }
        if self.points > MAX_POINTS {
            return Err(format!("has more than {MAX_POINTS} points"));
        }
        self.out.push(Shape {
            t: "path",
            d,
            fill: style.fill,
            stroke: style.stroke,
            sw: round(style.sw * scale),
            cap: style.cap,
            join: style.join,
            rule: style.rule,
            opacity: round(style.opacity),
            dash: style
                .dash
                .as_ref()
                .map(|d| d.iter().map(|v| round(v * scale)).collect()),
        });
        Ok(())
    }
}

/// Three decimals, with no negative zero.
fn round(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Seg {
    M((f64, f64)),
    L((f64, f64)),
    C((f64, f64), (f64, f64), (f64, f64)),
    Z,
}

fn attr_number(node: roxmltree::Node, name: &str) -> Result<f64, String> {
    match node.attribute(name) {
        None => Ok(0.0),
        Some(v) => length(v).ok_or_else(|| {
            format!(
                "{name} {} is not a plain number (units and percentages are not read)",
                short(v)
            )
        }),
    }
}

/// The shape as segments in its own coordinates; empty when it draws nothing.
fn shape(node: roxmltree::Node) -> Result<Vec<Seg>, String> {
    let n = |name| attr_number(node, name);
    Ok(match node.tag_name().name() {
        "path" => path(node.attribute("d").unwrap_or_default())?,
        "line" => vec![Seg::M((n("x1")?, n("y1")?)), Seg::L((n("x2")?, n("y2")?))],
        "circle" => {
            let r = n("r")?;
            ellipse(n("cx")?, n("cy")?, r, r)
        }
        "ellipse" => ellipse(n("cx")?, n("cy")?, n("rx")?, n("ry")?),
        "rect" => rect(node)?,
        "polyline" | "polygon" => {
            let values = numbers(node.attribute("points").unwrap_or_default())
                .ok_or("points must be numbers")?;
            if values.len() % 2 == 1 {
                return Err("points must come in pairs".into());
            }
            let mut segs: Vec<Seg> = values
                .as_chunks::<2>()
                .0
                .iter()
                .enumerate()
                .map(|(i, &[x, y])| {
                    if i == 0 {
                        Seg::M((x, y))
                    } else {
                        Seg::L((x, y))
                    }
                })
                .collect();
            if node.tag_name().name() == "polygon" && !segs.is_empty() {
                segs.push(Seg::Z);
            }
            segs
        }
        _ => Vec::new(),
    })
}

/// The cubic approximation of a quarter circle.
const KAPPA: f64 = 0.552_284_749_830_793_4;

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<Seg> {
    if rx <= 0.0 || ry <= 0.0 {
        return Vec::new();
    }
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        Seg::M((cx + rx, cy)),
        Seg::C((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
        Seg::C((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
        Seg::C((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
        Seg::C((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
        Seg::Z,
    ]
}

fn rect(node: roxmltree::Node) -> Result<Vec<Seg>, String> {
    let n = |name| attr_number(node, name);
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    if w <= 0.0 || h <= 0.0 {
        return Ok(Vec::new());
    }
    let given = |name| node.attribute(name).is_some();
    let (mut rx, mut ry) = (n("rx")?, n("ry")?);
    match (given("rx"), given("ry")) {
        (true, false) => ry = rx,
        (false, true) => rx = ry,
        _ => {}
    }
    let (rx, ry) = (rx.clamp(0.0, w / 2.0), ry.clamp(0.0, h / 2.0));
    if rx == 0.0 || ry == 0.0 {
        return Ok(vec![
            Seg::M((x, y)),
            Seg::L((x + w, y)),
            Seg::L((x + w, y + h)),
            Seg::L((x, y + h)),
            Seg::Z,
        ]);
    }
    let (kx, ky) = (rx * (1.0 - KAPPA), ry * (1.0 - KAPPA));
    let (r, b) = (x + w, y + h);
    Ok(vec![
        Seg::M((x + rx, y)),
        Seg::L((r - rx, y)),
        Seg::C((r - kx, y), (r, y + ky), (r, y + ry)),
        Seg::L((r, b - ry)),
        Seg::C((r, b - ky), (r - kx, b), (r - rx, b)),
        Seg::L((x + rx, b)),
        Seg::C((x + kx, b), (x, b - ky), (x, b - ry)),
        Seg::L((x, y + ry)),
        Seg::C((x, y + ky), (x + kx, y), (x + rx, y)),
        Seg::Z,
    ])
}

/// A plain number, optionally in px.
fn length(v: &str) -> Option<f64> {
    number(v.trim().strip_suffix("px").unwrap_or(v.trim()))
}

fn number(v: &str) -> Option<f64> {
    let mut lexer = Lexer::new(v.trim());
    let n = lexer.number()?;
    lexer.at_end().then_some(n)
}

/// Numbers separated by commas or white space, as viewBox and points have them.
fn numbers(v: &str) -> Option<Vec<f64>> {
    let mut lexer = Lexer::new(v);
    let mut out = Vec::new();
    lexer.wsp();
    while !lexer.at_end() {
        out.push(lexer.number()?);
        lexer.comma_wsp();
        if out.len() > MAX_POINTS * 2 {
            return None;
        }
    }
    Some(out)
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Lexer<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            s: s.as_bytes(),
            i: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn at_end(&self) -> bool {
        self.i >= self.s.len()
    }

    fn wsp(&mut self) {
        while self
            .peek()
            .is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c'))
        {
            self.i += 1;
        }
    }

    fn comma_wsp(&mut self) {
        self.wsp();
        if self.peek() == Some(b',') {
            self.i += 1;
            self.wsp();
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.i - start
    }

    /// SVG's number: sign, digits, a fraction, an exponent; finite and within range.
    fn number(&mut self) -> Option<f64> {
        let start = self.i;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.i += 1;
        }
        let whole = self.digits();
        let mut frac = 0;
        if self.peek() == Some(b'.') {
            self.i += 1;
            frac = self.digits();
        }
        if whole == 0 && frac == 0 {
            self.i = start;
            return None;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let before = self.i;
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                self.i = before;
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).ok()?;
        text.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && n.abs() <= MAX_COORD)
    }

    fn flag(&mut self) -> Option<bool> {
        let f = match self.peek()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.i += 1;
        Some(f)
    }

    fn starts_number(&self) -> bool {
        self.peek()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
    }
}

/// Path data by the SVG grammar, strictly: a bad number, a missing argument or a stray
/// character refuses the whole path. Turned into absolute M, L, C and Z.
fn path(d: &str) -> Result<Vec<Seg>, String> {
    let bad = |what: &str| Err(format!("path data is not valid: {what}"));
    let mut lx = Lexer::new(d);
    let mut out = Vec::new();
    let (mut cur, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut last_cubic: Option<(f64, f64)> = None;
    let mut last_quad: Option<(f64, f64)> = None;
    let mut commands = 0;
    lx.wsp();
    if lx.at_end() {
        return Ok(out);
    }
    while !lx.at_end() {
        let Some(cmd) = lx.peek().filter(u8::is_ascii_alphabetic) else {
            return bad("a command letter was expected");
        };
        lx.i += 1;
        if commands == 0 && !matches!(cmd, b'M' | b'm') {
            return bad("it must start with M");
        }
        let rel = cmd.is_ascii_lowercase();
        let base =
            |cur: (f64, f64), p: (f64, f64)| if rel { (cur.0 + p.0, cur.1 + p.1) } else { p };
        let mut first = true;
        loop {
            commands += 1;
            if commands > MAX_PATH_COMMANDS {
                return Err(format!("path has more than {MAX_PATH_COMMANDS} commands"));
            }
            lx.wsp();
            let mut num = || {
                let n = lx.number();
                lx.comma_wsp();
                n
            };
            let (mut nc, mut nq) = (None, None);
            match cmd.to_ascii_uppercase() {
                b'Z' => {
                    out.push(Seg::Z);
                    cur = start;
                }
                b'M' | b'L' | b'T' => {
                    let (Some(x), Some(y)) = (num(), num()) else {
                        return bad("a point is missing");
                    };
                    let p = base(cur, (x, y));
                    match cmd.to_ascii_uppercase() {
                        b'M' if first => {
                            out.push(Seg::M(p));
                            start = p;
                        }
                        b'T' => {
                            let q =
                                last_quad.map_or(cur, |c| (2.0 * cur.0 - c.0, 2.0 * cur.1 - c.1));
                            out.push(quad(cur, q, p));
                            nq = Some(q);
                        }
                        _ => out.push(Seg::L(p)),
                    }
                    cur = p;
                }
                b'H' => {
                    let Some(x) = num() else {
                        return bad("a number is missing");
                    };
                    cur = (if rel { cur.0 + x } else { x }, cur.1);
                    out.push(Seg::L(cur));
                }
                b'V' => {
                    let Some(y) = num() else {
                        return bad("a number is missing");
                    };
                    cur = (cur.0, if rel { cur.1 + y } else { y });
                    out.push(Seg::L(cur));
                }
                b'C' => {
                    let v: Vec<Option<f64>> = (0..6).map(|_| num()).collect();
                    let Some(v) = v.into_iter().collect::<Option<Vec<f64>>>() else {
                        return bad("a curve needs six numbers");
                    };
                    let (a, b, p) = (
                        base(cur, (v[0], v[1])),
                        base(cur, (v[2], v[3])),
                        base(cur, (v[4], v[5])),
                    );
                    out.push(Seg::C(a, b, p));
                    nc = Some(b);
                    cur = p;
                }
                b'S' => {
                    let v: Vec<Option<f64>> = (0..4).map(|_| num()).collect();
                    let Some(v) = v.into_iter().collect::<Option<Vec<f64>>>() else {
                        return bad("a smooth curve needs four numbers");
                    };
                    let a = last_cubic.map_or(cur, |c| (2.0 * cur.0 - c.0, 2.0 * cur.1 - c.1));
                    let (b, p) = (base(cur, (v[0], v[1])), base(cur, (v[2], v[3])));
                    out.push(Seg::C(a, b, p));
                    nc = Some(b);
                    cur = p;
                }
                b'Q' => {
                    let v: Vec<Option<f64>> = (0..4).map(|_| num()).collect();
                    let Some(v) = v.into_iter().collect::<Option<Vec<f64>>>() else {
                        return bad("a quadratic curve needs four numbers");
                    };
                    let (q, p) = (base(cur, (v[0], v[1])), base(cur, (v[2], v[3])));
                    out.push(quad(cur, q, p));
                    nq = Some(q);
                    cur = p;
                }
                b'A' => {
                    let (Some(rx), Some(ry), Some(rot)) = (num(), num(), num()) else {
                        return bad("an arc needs its radii and rotation");
                    };
                    let large = lx.flag();
                    lx.comma_wsp();
                    let sweep = lx.flag();
                    lx.comma_wsp();
                    let (Some(large), Some(sweep)) = (large, sweep) else {
                        return bad("an arc's flags must be 0 or 1");
                    };
                    let mut num = || {
                        let n = lx.number();
                        lx.comma_wsp();
                        n
                    };
                    let (Some(x), Some(y)) = (num(), num()) else {
                        return bad("an arc's end point is missing");
                    };
                    let p = base(cur, (x, y));
                    out.extend(arc(cur, rx, ry, rot, large, sweep, p));
                    cur = p;
                }
                _ => return bad("an unknown command"),
            }
            last_cubic = nc;
            last_quad = nq;
            first = false;
            lx.wsp();
            if cmd.eq_ignore_ascii_case(&b'Z') || !lx.starts_number() {
                break;
            }
        }
    }
    Ok(out)
}

fn quad(p0: (f64, f64), q: (f64, f64), p: (f64, f64)) -> Seg {
    let two_thirds = |a: f64, b: f64| a + 2.0 / 3.0 * (b - a);
    Seg::C(
        (two_thirds(p0.0, q.0), two_thirds(p0.1, q.1)),
        (two_thirds(p.0, q.0), two_thirds(p.1, q.1)),
        p,
    )
}

/// An elliptical arc as cubics, by the SVG implementation notes (F.6.5 and F.6.6).
fn arc(
    p0: (f64, f64),
    rx: f64,
    ry: f64,
    rotation: f64,
    large: bool,
    sweep: bool,
    p: (f64, f64),
) -> Vec<Seg> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if p0 == p {
        return Vec::new();
    }
    if rx == 0.0 || ry == 0.0 {
        return vec![Seg::L(p)];
    }
    let phi = rotation.to_radians();
    let (sin, cos) = phi.sin_cos();
    let (dx, dy) = ((p0.0 - p.0) / 2.0, (p0.1 - p.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (
        cos * cx1 - sin * cy1 + (p0.0 + p.0) / 2.0,
        sin * cx1 + cos * cy1 + (p0.1 + p.1) / 2.0,
    );
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let (ux, uy) = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let (vx, vy) = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= 2.0 * PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * PI;
    }
    let parts = (delta.abs() / (PI / 2.0)).ceil().max(1.0);
    let step = delta / parts;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |t: f64| {
        let (s, c) = t.sin_cos();
        (
            cx + rx * c * cos - ry * s * sin,
            cy + rx * c * sin + ry * s * cos,
        )
    };
    let deriv = |t: f64| {
        let (s, c) = t.sin_cos();
        (-rx * s * cos - ry * c * sin, -rx * s * sin + ry * c * cos)
    };
    let mut out = Vec::new();
    let mut t = theta1;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for i in 0..parts as usize {
        let t2 = t + step;
        let (a, b) = (point(t), point(t2));
        let (da, db) = (deriv(t), deriv(t2));
        let end = if i + 1 == parts as usize { p } else { b };
        out.push(Seg::C(
            (a.0 + k * da.0, a.1 + k * da.1),
            (b.0 - k * db.0, b.1 - k * db.1),
            end,
        ));
        t = t2;
    }
    out
}

/// `transform`: translate, scale, rotate, skewX, skewY and matrix, numbers only.
fn transform(t: &str) -> Result<Matrix, String> {
    let bad = || format!("transform {} is not plain numbers", short(t));
    let mut m = IDENTITY;
    let mut rest = t.trim();
    while !rest.is_empty() {
        let open = rest.find('(').ok_or_else(bad)?;
        let close = rest.find(')').ok_or_else(bad)?;
        if close < open {
            return Err(bad());
        }
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let args = numbers(&rest[open + 1..close]).ok_or_else(bad)?;
        let next = match (name, args.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => [*a, *b, *c, *d, *e, *f],
            ("translate", [x]) => [1.0, 0.0, 0.0, 1.0, *x, 0.0],
            ("translate", [x, y]) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            ("scale", [s]) => [*s, 0.0, 0.0, *s, 0.0, 0.0],
            ("scale", [x, y]) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            ("rotate", [a]) => rotate(*a),
            ("rotate", [a, x, y]) => multiply(
                multiply([1.0, 0.0, 0.0, 1.0, *x, *y], rotate(*a)),
                [1.0, 0.0, 0.0, 1.0, -x, -y],
            ),
            ("skewX", [a]) => [1.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", [a]) => [1.0, a.to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => return Err(bad()),
        };
        m = multiply(m, next);
        rest = rest[close + 1..].trim_start();
    }
    if m.iter().any(|v| !v.is_finite()) {
        return Err(bad());
    }
    Ok(m)
}

fn rotate(degrees: f64) -> Matrix {
    let (s, c) = degrees.to_radians().sin_cos();
    [c, s, -s, c, 0.0, 0.0]
}
