use serde_json::{Value, json};

use super::svg::{self, convert};
use crate::pages::PUBLIC;

fn svg_doc(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
}

fn shapes(text: &str) -> Value {
    let icon = convert(text.as_bytes()).unwrap_or_else(|e| panic!("{e}: {text}"));
    crate::json::to_js_value(&icon)["shapes"].clone()
}

fn refused(text: &[u8]) -> String {
    match convert(text) {
        Ok(icon) => panic!("read: {icon:?}"),
        Err(reason) => reason,
    }
}

#[test]
fn every_built_in_icon_converts_with_its_strokes() {
    let icons = PUBLIC.get_dir("icons").unwrap();
    let mut count = 0;
    for f in icons
        .files()
        .filter(|f| f.path().extension().is_some_and(|e| e == "svg"))
    {
        let icon = convert(f.contents()).unwrap_or_else(|e| panic!("{}: {e}", f.path().display()));
        assert_eq!(icon.view_box, [0.0, 0.0, 24.0, 24.0]);
        assert!(!icon.shapes.is_empty(), "{}", f.path().display());
        assert!(
            icon.skipped.is_empty(),
            "{}: {:?}",
            f.path().display(),
            icon.skipped
        );
        for s in &icon.shapes {
            assert_eq!(s.t, "path");
            let theme = |p: svg::Paint| matches!(p, svg::Paint::Current | svg::Paint::None);
            assert!(theme(s.stroke) && theme(s.fill), "{}", f.path().display());
            assert_eq!((s.cap, s.join), (svg::Cap::Round, svg::Join::Round));
        }
        count += 1;
    }
    assert!(count >= 50, "{count}");
}

#[test]
fn groups_and_transforms_are_folded_into_the_coordinates() {
    let out = shapes(&svg_doc(
        r##"<g transform="translate(10 0) scale(2)" stroke="#ff0000" stroke-width="1.5" fill="none">
             <path d="M0 0 L1 1"/>
             <g transform="rotate(90)"><line x1="0" y1="0" x2="1" y2="0"/></g>
           </g>"##,
    ));
    assert_eq!(
        out,
        json!([
            { "t": "path", "d": "M10 0L12 2", "fill": "none", "stroke": "#ff0000", "sw": 3, "cap": "butt", "join": "miter", "rule": "nonzero" },
            { "t": "path", "d": "M10 0L10 2", "fill": "none", "stroke": "#ff0000", "sw": 3, "cap": "butt", "join": "miter", "rule": "nonzero" },
        ])
    );
}

#[test]
fn every_shape_becomes_a_path_of_our_own_commands() {
    let out = shapes(&svg_doc(
        r#"<rect x="1" y="2" width="3" height="4"/><polygon points="0,0 1,0 1,1"/>
           <polyline points="0 0 2 2"/><circle cx="12" cy="12" r="2"/><ellipse cx="0" cy="0" rx="2" ry="1"/>
           <rect x="0" y="0" width="10" height="10" rx="2"/>"#,
    ));
    let d: Vec<&str> = out
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["d"].as_str().unwrap())
        .collect();
    assert_eq!(d[0], "M1 2L4 2L4 6L1 6Z");
    assert_eq!(d[1], "M0 0L1 0L1 1Z");
    assert_eq!(d[2], "M0 0L2 2");
    assert!(
        d[3].starts_with("M14 12C14 13.105 13.105 14 12 14C"),
        "{}",
        d[3]
    );
    assert!(d[4].starts_with("M2 0C2 0.552 1.105 1 0 1C"), "{}", d[4]);
    assert!(d[5].starts_with("M2 0L8 0C"), "{}", d[5]);
    assert_eq!(out[0]["fill"], "#000000", "SVG's own default fill");
}

#[test]
fn path_data_is_read_by_the_strict_grammar() {
    let d = |path: &str| shapes(&svg_doc(&format!(r#"<path d="{path}"/>"#)))[0]["d"].clone();
    assert_eq!(d("m1 1 2 0 0 2z"), "M1 1L3 1L3 3Z");
    assert_eq!(d("M1,1H5V5h-1v-1"), "M1 1L5 1L5 5L4 5L4 4");
    assert_eq!(
        d("M0 0Q1 1 2 0T4 0"),
        "M0 0C0.667 0.667 1.333 0.667 2 0C2.667 -0.667 3.333 -0.667 4 0"
    );
    assert_eq!(
        d("M0 0C1 1 2 1 3 0S5 -1 6 0"),
        "M0 0C1 1 2 1 3 0C4 -1 5 -1 6 0"
    );
    assert_eq!(d("M-.5.5 1e1-2"), "M-0.5 0.5L10 -2");
    // Arcs with flags written together, as minifiers write them.
    let arc = d("M0 0a1 1 0 011 1");
    assert!(arc.as_str().unwrap().starts_with("M0 0C"), "{arc}");
    assert!(arc.as_str().unwrap().ends_with("1 1"), "{arc}");
    for bad in [
        "L1 2",
        "M1",
        "M1 2L",
        "M1 2x",
        "M1 2 A1 1 0 2 0 3 3",
        "M1 2C1 2 3",
        "M1e999 0",
        "M NaN 0",
        "M1 2Z 3 4",
    ] {
        let reason = refused(svg_doc(&format!(r#"<path d="{bad}"/>"#)).as_bytes());
        assert!(reason.contains("path data is not valid"), "{bad}: {reason}");
    }
}

#[test]
fn colours_are_parsed_and_written_again() {
    let paint = |v: &str| {
        shapes(&svg_doc(&format!(r#"<path fill="{v}" d="M0 0L1 1"/>"#)))[0]["fill"].clone()
    };
    assert_eq!(paint("#ABC"), "#aabbcc");
    assert_eq!(paint("#112233"), "#112233");
    assert_eq!(paint("rgb(255, 0, 10)"), "#ff000a");
    assert_eq!(paint("rgb(100%,0%,50%)"), "#ff007f");
    assert_eq!(paint("navy"), "#000080");
    assert_eq!(paint("currentColor"), "currentColor");
    assert_eq!(paint("none"), "none");
    for bad in ["hsl(0,0%,0%)", "#12345", "chartreuse", "#ggg"] {
        let reason = refused(svg_doc(&format!(r#"<path fill="{bad}" d="M0 0"/>"#)).as_bytes());
        assert!(
            reason.contains("is not one this app reads"),
            "{bad}: {reason}"
        );
    }
}

const INKSCAPE: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<!-- Created with Inkscape (http://www.inkscape.org/) -->
<svg
   width="24"
   height="24"
   viewBox="0 0 24 24"
   version="1.1"
   id="svg1"
   inkscape:version="1.3.2 (091e20e, 2023-11-25)"
   sodipodi:docname="cap.svg"
   xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
   xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
   xmlns="http://www.w3.org/2000/svg"
   xmlns:svg="http://www.w3.org/2000/svg"
   xmlns:dc="http://purl.org/dc/elements/1.1/"
   xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
   xmlns:cc="http://creativecommons.org/ns#">
  <sodipodi:namedview
     id="namedview1"
     pagecolor="#ffffff"
     bordercolor="#000000"
     inkscape:zoom="22.627417"
     inkscape:current-layer="layer1" />
  <defs
     id="defs1" />
  <metadata id="metadata1"><rdf:RDF><cc:Work rdf:about=""><dc:format>image/svg+xml</dc:format></cc:Work></rdf:RDF></metadata>
  <g
     inkscape:label="Layer 1"
     inkscape:groupmode="layer"
     id="layer1"
     transform="translate(-2,-3)">
    <path
       style="fill:none;fill-opacity:1;stroke:#1a1a1a;stroke-width:2;stroke-linecap:round;stroke-linejoin:round;stroke-dasharray:none;stroke-opacity:1"
       d="m 4,5 h 16 v 16 H 4 Z"
       id="path1"
       sodipodi:nodetypes="ccccc" />
    <circle
       style="fill:#e6e6e6;stroke:none"
       id="path2"
       cx="14"
       cy="15"
       r="3" />
  </g>
</svg>
"##;

#[test]
fn an_inkscape_file_loads_and_its_editor_parts_are_reported_as_skipped() {
    let icon = convert(INKSCAPE.as_bytes()).unwrap();
    let out = crate::json::to_js_value(&icon);
    assert_eq!(out["shapes"][0]["d"], "M2 2L18 2L18 18L2 18Z");
    assert_eq!(out["shapes"][0]["stroke"], "#1a1a1a");
    assert_eq!(out["shapes"][0]["cap"], "round");
    assert_eq!(out["shapes"][1]["fill"], "#e6e6e6");
    assert_eq!(
        icon.skipped,
        ["<sodipodi:namedview>", "<defs>", "<metadata>",]
    );
}

/// Illustrator's "Save as SVG" with Styling: Presentation Attributes.
const ILLUSTRATOR: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<!-- Generator: Adobe Illustrator 28.0.0, SVG Export Plug-In . SVG Version: 6.00 Build 0)  -->
<svg version="1.1" id="Layer_1" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" x="0px" y="0px"
	 viewBox="0 0 24 24" style="enable-background:new 0 0 24 24;" xml:space="preserve">
<g>
	<polygon fill="#F7931E" points="12,2 22,22 2,22 	"/>
	<rect x="11" y="9" fill="#FFFFFF" width="2" height="7"/>
</g>
</svg>
"##;

/// Illustrator's default, Styling: Internal CSS.
const ILLUSTRATOR_CSS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<svg version="1.1" id="Layer_1" xmlns="http://www.w3.org/2000/svg" x="0px" y="0px" viewBox="0 0 24 24" xml:space="preserve">
<style type="text/css">
	.st0{fill:#F7931E;}
</style>
<polygon class="st0" points="12,2 22,22 2,22 "/>
</svg>
"#;

const FIGMA: &str = r##"<svg width="24" height="24" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M12 21C16.9706 21 21 16.9706 21 12C21 7.02944 16.9706 3 12 3C7.02944 3 3 7.02944 3 12C3 16.9706 7.02944 21 12 21Z" stroke="#0D0D0D" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
<path fill-rule="evenodd" clip-rule="evenodd" d="M11 7H13V13H11V7ZM11 15H13V17H11V15Z" fill="#0D0D0D"/>
</svg>
"##;

#[test]
fn illustrator_and_figma_exports_load() {
    let ai = shapes(ILLUSTRATOR);
    assert_eq!(ai[0]["d"], "M12 2L22 22L2 22Z");
    assert_eq!(ai[0]["fill"], "#f7931e");
    assert_eq!(ai[1]["fill"], "#ffffff");

    let figma = convert(FIGMA.as_bytes()).unwrap();
    let out = crate::json::to_js_value(&figma);
    assert_eq!(out["shapes"][0]["fill"], "none");
    assert_eq!(out["shapes"][0]["stroke"], "#0d0d0d");
    assert_eq!(out["shapes"][1]["rule"], "evenodd");
    assert_eq!(figma.skipped, ["property clip-rule"]);

    assert_eq!(
        refused(ILLUSTRATOR_CSS.as_bytes()),
        "has a <style> sheet; export with presentation attributes instead"
    );
}

#[test]
fn the_hostile_set_is_refused_by_name() {
    let laughs = r#"<?xml version="1.0"?><!DOCTYPE lolz [<!ENTITY lol "lol"><!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">]><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><text>&lol2;</text></svg>"#;
    let external = r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M0 0" id="&xxe;"/></svg>"#;
    let cases: Vec<(String, &str)> = vec![
        (laughs.into(), "DOCTYPE"),
        (external.into(), "DOCTYPE"),
        (svg_doc("<script>alert(1)</script>"), "has a script"),
        (svg_doc(r#"<path d="M0 0" onclick="alert(1)"/>"#), "event handler (onclick)"),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1" onload="alert(1)"/>"#.into(),
            "event handler (onload)",
        ),
        (svg_doc(r#"<a href="https://example.com"><path d="M0 0"/></a>"#), "link"),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 1 1"><path d="M0 0" xlink:href="x.svg"/></svg>"#.into(),
            "links to another",
        ),
        (svg_doc(r#"<path d="M0 0" class="javascript:alert(1)"/>"#), "scripts and links are not read"),
        (svg_doc(r#"<path d="M0 0" id="java&#x09;script:x"/>"#), "scripts and links are not read"),
        (svg_doc(r#"<path d="M0 0" style="fill:url(https://evil.example/x)"/>"#), "url(...)"),
        (svg_doc(r#"<path d="M0 0" fill="url(#g)"/>"#), "gradient"),
        (svg_doc(r#"<path d="M0 0" mask="url(#m)"/>"#), "url(...)"),
        (svg_doc(r#"<path d="M0 0" style="filter:blur(2px)"/>"#), "uses a filter"),
        (svg_doc(r#"<image href="x.png"/>"#), "has an image"),
        (svg_doc(r#"<image/>"#), "has an image"),
        (svg_doc("<text>hi</text>"), "has text"),
        (svg_doc("<foreignObject><div/></foreignObject>"), "foreignObject"),
        (svg_doc(r#"<use/>"#), "uses <use>"),
        (svg_doc(r#"<defs><linearGradient id="g"/></defs>"#), "has definitions"),
        (svg_doc(r#"<linearGradient id="g"/>"#), "uses a gradient"),
        (svg_doc(r#"<filter id="f"/>"#), "uses a filter"),
        (svg_doc(r#"<mask id="m"/>"#), "uses a mask"),
        (svg_doc(r#"<path d="M0 0"><animate attributeName="d"/></path>"#), "animation"),
        (svg_doc(r#"<set attributeName="fill" to="red"/>"#), "animation"),
        (svg_doc(r#"<?evil code?><path d="M0 0"/>"#), "processing instruction"),
        (svg_doc(r#"<html:p xmlns:html="http://www.w3.org/1999/xhtml"/>"#), "another XML language"),
        (svg_doc(r#"<path d="M0 0L200000 0"/>"#), "path data is not valid"),
        (svg_doc(r#"<g transform="scale(100000)"><path d="M0 0L5 5"/></g>"#), "past 100000"),
        (svg_doc(r#"<rect width="10%" height="5"/>"#), "units and percentages"),
        (svg_doc(r#"<g transform="perspective(1)"><path d="M0 0"/></g>"#), "transform"),
        ("<html/>".into(), "no <svg> root"),
        (r#"<svg viewBox="0 0 1 1"/>"#.into(), "no <svg> root"),
        (svg_doc("<path d='M0 0'"), "not readable SVG"),
    ];
    for (text, expected) in cases {
        let reason = refused(text.as_bytes());
        assert!(
            reason.contains(expected),
            "{text}\n  gave: {reason}\n  want: {expected}"
        );
    }
}

#[test]
fn the_caps_hold() {
    let deep = format!(
        "{}<path d='M0 0L1 1'/>{}",
        "<g>".repeat(9),
        "</g>".repeat(9)
    );
    assert!(refused(svg_doc(&deep).as_bytes()).contains("nests groups more than 8 deep"));
    let ok = format!(
        "{}<path d='M0 0L1 1'/>{}",
        "<g>".repeat(8),
        "</g>".repeat(8)
    );
    assert_eq!(shapes(&svg_doc(&ok)).as_array().unwrap().len(), 1);

    let huge_path = format!("M0 0{}", "L1 1".repeat(svg::MAX_PATH_COMMANDS));
    assert!(refused(svg_doc(&format!("<path d='{huge_path}'/>")).as_bytes()).contains("commands"));
    let many = "<path d='M0 0L1 1'/>".repeat(svg::MAX_SHAPES + 1);
    assert!(refused(svg_doc(&many).as_bytes()).contains("shapes"));
    let big = svg_doc(&format!("<!--{}-->", "x".repeat(svg::MAX_SVG_BYTES)));
    assert!(refused(big.as_bytes()).contains("larger than 64 KiB"));
    let mut latin = svg_doc("<path d='M0 0'/>").into_bytes();
    latin.insert(5, 0xe9);
    assert_eq!(refused(&latin), "is not UTF-8 text");
    let mut bom = b"\xef\xbb\xbf".to_vec();
    bom.extend_from_slice(svg_doc("<path d='M0 0L1 1'/>").as_bytes());
    assert!(convert(&bom).is_ok());
}

#[test]
fn a_traced_drawing_of_normal_size_loads_and_the_one_path_limit_counts_converted_commands() {
    // 701 points, about 9,800 characters of path text: a traced outline.
    let points: Vec<String> = (0..701)
        .map(|i| {
            let a = f64::from(i) / 701.0 * std::f64::consts::TAU;
            format!("{:.3} {:.3}", 12.0 + 10.0 * a.cos(), 12.0 + 10.0 * a.sin())
        })
        .collect();
    let traced = format!("M{}Z", points.join(" L"));
    assert!(traced.len() > 8_000);
    let out = shapes(&svg_doc(&format!("<path d='{traced}'/>")));
    assert_eq!(out[0]["d"].as_str().unwrap().matches('L').count(), 700);

    // 3,000 half-circle arcs pass the reader's command count but convert to 6,000 curves.
    let arcs = format!("M0 0{}", " a1 1 0 1 1 2 0".repeat(3_000));
    let reason = refused(svg_doc(&format!("<path d='{arcs}'/>")).as_bytes());
    assert!(reason.contains("more than 5000 commands"), "{reason}");
}

#[test]
fn names_from_the_file_are_cut_short_in_messages() {
    let long = "x".repeat(500);
    let reason = refused(svg_doc(&format!("<rect on{long}='a' width='1' height='1'/>")).as_bytes());
    assert!(reason.len() < 120, "{reason}");
    let reason = refused(svg_doc(&format!("<{long}/>")).as_bytes());
    assert!(reason.len() < 120, "{reason}");
}

#[test]
fn what_would_change_the_drawing_is_honoured_or_refused_never_ignored() {
    // Honoured: a transform on the root, and display="none" on a shape or a group.
    let moved = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" transform="translate(2 3)"><path d="M0 0L1 1"/></svg>"#;
    assert_eq!(shapes(moved)[0]["d"], "M2 3L3 4");
    let hidden = svg_doc(
        "<path d='M0 0L1 1'/><path display='none' d='M5 5L6 6'/><g style='display:none'><path d='M7 7L8 8'/></g>",
    );
    assert_eq!(shapes(&hidden).as_array().unwrap().len(), 1);
    let all_hidden = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" display="none"><path d="M0 0L1 1"/></svg>"#;
    assert_eq!(shapes(all_hidden).as_array().unwrap().len(), 0);
    // At their initial value these change nothing and are read.
    let plain =
        svg_doc("<path visibility='visible' fill-opacity='1' stroke-miterlimit='4' d='M0 0L1 1'/>");
    assert_eq!(shapes(&plain).as_array().unwrap().len(), 1);

    for (body, reason) in [
        (
            "<path visibility='hidden' d='M0 0'/>",
            "visibility \"hidden\" is not supported; only visible",
        ),
        (
            "<path style='fill-opacity:.5' d='M0 0'/>",
            "fill-opacity \".5\" is not supported; only 1",
        ),
        (
            "<path stroke-opacity='0' d='M0 0'/>",
            "stroke-opacity \"0\" is not supported; only 1",
        ),
        (
            "<path paint-order='stroke' d='M0 0'/>",
            "paint-order \"stroke\" is not supported; only normal",
        ),
        (
            "<path vector-effect='non-scaling-stroke' d='M0 0'/>",
            "vector-effect",
        ),
        ("<path color='red' d='M0 0'/>", "color \"red\""),
        (
            "<path stroke-miterlimit='1' d='M0 0'/>",
            "stroke-miterlimit",
        ),
        (
            "<path frobnicate='1' d='M0 0'/>",
            "frobnicate is not read by this app and could change the drawing; remove it",
        ),
        (
            "<path style='transform:scale(2)' d='M0 0'/>",
            "transform is not read by this app",
        ),
    ] {
        let got = refused(svg_doc(body).as_bytes());
        assert!(got.contains(reason), "{body}: {got}");
    }
}

#[test]
fn a_processing_instruction_anywhere_is_refused() {
    for text in [
        r#"<?xml version="1.0"?><?xml-stylesheet href="evil.css"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0L1 1"/></svg>"#.to_owned(),
        svg_doc("<g><?php echo 1 ?><path d='M0 0L1 1'/></g>"),
        format!("{}<?after?>", svg_doc("<path d='M0 0L1 1'/>")),
    ] {
        assert_eq!(refused(text.as_bytes()), "has a processing instruction; not read", "{text}");
    }
    // The XML declaration is not a processing instruction.
    let declared = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>{}"#,
        svg_doc("<path d='M0 0L1 1'/>")
    );
    assert_eq!(shapes(&declared).as_array().unwrap().len(), 1);
}

#[test]
fn what_is_inside_metadata_is_dropped_unread() {
    let text = svg_doc(
        "<metadata><script>alert(1)</script><path d='M9 9L10 10'/><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'/></metadata><path d='M0 0L1 1'/>",
    );
    let icon = convert(text.as_bytes()).unwrap();
    assert_eq!(icon.shapes.len(), 1);
    assert_eq!(icon.skipped, ["<metadata>"]);
}
