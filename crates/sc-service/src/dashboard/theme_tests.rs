//! Themes: validation, the store and its file, the fallback, and theme names on the dashboard.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;
use crate::json::to_js_value;

/// A user theme as the page sends it: a copy of a built-in under a user id.
fn user_theme(from: &str, id: &str, name: &str) -> Value {
    let mut t = to_js_value(&built_in_theme(from).unwrap());
    t["id"] = json!(id);
    t["name"] = json!(name);
    t
}

fn problems(raw: &Value) -> Vec<String> {
    check_theme(raw).err().unwrap_or_default()
}

fn known_themes(names: &[&str]) -> Known {
    Known {
        themes: Some(names.iter().map(|s| (*s).to_owned()).collect()),
        ..Known::default()
    }
}

fn tab_with(extra: Value) -> Value {
    let mut t = json!({ "id": "test", "name": "Test", "rows": 14, "widgets": [] });
    t.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    t
}

#[test]
fn built_ins_are_complete_and_pass_the_user_checks() {
    assert_eq!(
        built_in_themes()
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        ["rsi", "drake"]
    );
    assert_eq!(built_in_themes()[0].id, DEFAULT_THEME);
    for t in built_in_themes().iter() {
        let copy = check_theme(&user_theme(&t.id, "theme-1", "Copy")).unwrap();
        assert_eq!(copy.colors, t.colors, "{}", t.id);
        assert_eq!(copy.base, t.id);
        for token in COLOR_TOKENS {
            assert!(
                is_hex_color(t.colors.get(token).unwrap()),
                "{} {token}",
                t.id
            );
        }
    }
    let all = built_in_themes();
    let (rsi, drake) = (&all[0], &all[1]);
    assert_eq!(
        (rsi.fonts["text"].as_str(), rsi.bars, rsi.leading_zeros),
        ("condensed", "segmented", true)
    );
    assert_eq!(
        (
            drake.fonts["text"].as_str(),
            drake.bars,
            drake.leading_zeros
        ),
        ("mono", "segmented", false)
    );
}

/// The fonts and sizes the page drew before they were the theme's JSON (dash.html's CSS per
/// font and its FS table): RSI and Drake must draw the same.
#[test]
fn the_built_ins_give_the_page_the_fonts_and_sizes_it_had_in_code() {
    let all = built_in_themes();
    let (rsi, drake) = (&all[0], &all[1]);
    let condensed = r#""Barlow Semi Condensed", "Bahnschrift SemiCondensed", "Bahnschrift", "Roboto Condensed", "Arial Narrow", sans-serif"#;
    let mono = r#""Cascadia Mono", "Consolas", "DejaVu Sans Mono", "Liberation Mono", monospace"#;
    assert_eq!(rsi.family_css("text"), condensed);
    assert_eq!(
        rsi.family_css("ui"),
        r#""Segoe UI", system-ui, "DejaVu Sans", sans-serif"#
    );
    assert_eq!(drake.family_css("text"), mono);
    assert_eq!(
        drake.family_css("ui"),
        mono,
        "Drake's panes are in its text font"
    );
    assert_eq!(
        rsi.family_css("no-such-role"),
        condensed,
        "a role the theme does not name is its text font"
    );
    for t in [rsi, drake] {
        let px = |step: &str| {
            let s = &t.sizes[step];
            [s["label"], s["small"], s["value"], s["big"]]
        };
        assert_eq!(px("72"), [12, 14, 20, 32], "{}", t.id);
        assert_eq!(px("64"), [11, 13, 18, 28], "{}", t.id);
        assert_eq!(px("48"), [11, 12, 15, 22], "{}", t.id);
    }
    let css = theme_css(rsi);
    assert!(css.contains(&format!("--font: {condensed};")));
    assert!(css.contains("--fs-label-72: 12px;") && css.contains("--fs-big-48: 22px;"));
}

#[test]
fn a_theme_takes_the_fonts_and_sizes_it_leaves_out_from_its_base() {
    let mut t = user_theme("drake", "theme-1", "Mine");
    for k in ["faces", "fonts", "sizes"] {
        t.as_object_mut().unwrap().remove(k);
    }
    let got = check_theme(&t).unwrap();
    let drake = built_in_theme("drake").unwrap();
    assert_eq!(
        (&got.faces, &got.fonts, &got.sizes),
        (&drake.faces, &drake.fonts, &drake.sizes)
    );
    // Its own role and sizes over the base's.
    t["fonts"] = json!({ "title": "sans" });
    t["sizes"] = json!({ "72": { "label": 13, "small": 15, "value": 22, "big": 36 } });
    let got = check_theme(&t).unwrap();
    assert_eq!(got.fonts["title"], "sans");
    assert_eq!(got.fonts["text"], "mono");
    assert_eq!(got.sizes["72"]["big"], 36);
    assert_eq!(got.sizes["48"], drake.sizes["48"]);
}

#[test]
fn a_theme_saved_with_a_font_id_takes_that_face_of_its_base() {
    for (base, font, text, ui) in [
        ("rsi", "mono", "mono", "ui"),
        ("drake", "condensed", "condensed", "condensed"),
        ("rsi", "sans", "sans", "ui"),
    ] {
        let mut t = user_theme(base, "theme-1", "Old");
        for k in ["faces", "fonts", "sizes"] {
            t.as_object_mut().unwrap().remove(k);
        }
        t["font"] = json!(font);
        let got = check_theme(&t).unwrap();
        assert_eq!(
            (got.fonts["text"].as_str(), got.fonts["ui"].as_str()),
            (text, ui),
            "{base} {font}"
        );
    }
    let mut t = user_theme("rsi", "theme-1", "Old");
    t.as_object_mut().unwrap().remove("fonts");
    t["font"] = json!("Comic Sans MS");
    assert!(
        problems(&t)
            .iter()
            .any(|p| p.contains("which is not one of its faces")),
        "{:?}",
        problems(&t)
    );
}

#[test]
fn font_families_and_sizes_cannot_become_css_of_their_own() {
    let bad = |k: &str, v: Value| {
        let mut t = user_theme("rsi", "theme-1", "Mine");
        t[k] = v;
        problems(&t)
    };
    for family in [
        "x; } body { display: none",
        "url(evil)",
        "\"quoted\"",
        "<b>",
        "",
    ] {
        assert!(
            !bad("faces", json!({ "condensed": [family] })).is_empty(),
            "{family}"
        );
    }
    assert!(!bad("faces", json!({ "Bad Id": ["Arial"] })).is_empty());
    assert!(!bad("fonts", json!({ "text": "nowhere" })).is_empty());
    assert!(!bad("fonts", json!({ "Bad Role": "mono" })).is_empty());
    assert!(
        !bad(
            "sizes",
            json!({ "50": { "label": 1, "small": 1, "value": 1, "big": 1 } })
        )
        .is_empty()
    );
    assert!(
        !bad(
            "sizes",
            json!({ "72": { "label": 12, "small": 14, "value": 20 } })
        )
        .is_empty()
    );
    assert!(
        !bad(
            "sizes",
            json!({ "72": { "label": "12px", "small": 14, "value": 20, "big": 32 } })
        )
        .is_empty()
    );
    assert!(
        !bad(
            "sizes",
            json!({ "72": { "label": 2, "small": 14, "value": 20, "big": 32 } })
        )
        .is_empty()
    );
    let mut t = user_theme("rsi", "theme-1", "Mine");
    t["faces"] = json!({ "stencil": ["Stencil Std", "Impact", "sans-serif"] });
    t["fonts"] = json!({ "title": "stencil" });
    let css = theme_css(&check_theme(&t).unwrap());
    assert!(
        css.contains(r#"--font-title: "Stencil Std", "Impact", sans-serif;"#),
        "{css}"
    );
}

#[test]
fn takes_only_hex_colours() {
    for good in ["#fff", "#FFFFFF", "#0a1b2c", "#0a1b2c80"] {
        let mut t = user_theme("rsi", "theme-1", "Mine");
        t["colors"]["bg"] = json!(good);
        let theme = check_theme(&t).unwrap();
        assert_eq!(
            theme.colors.get("bg"),
            Some(good.to_ascii_lowercase().as_str())
        );
    }
    for bad in [
        json!("red"),
        json!("#ggg"),
        json!("#12345"),
        json!("#1234567"),
        json!(" #fff"),
        json!("#fff "),
        json!("red;background:url(x)"),
        json!("#fff;background:url(https://example.com/x)"),
        json!("</style><script>alert(1)</script>"),
        json!("expression(alert(1))"),
        json!("var(--bad)"),
        json!("rgb(1,2,3)"),
        json!(255),
        json!(null),
    ] {
        let mut t = user_theme("rsi", "theme-1", "Mine");
        t["colors"]["fg"] = bad.clone();
        let p = problems(&t);
        assert_eq!(p.len(), 1, "{bad}");
        assert!(
            p[0].starts_with("colour fg must be #rgb, #rrggbb or #rrggbbaa, not "),
            "{p:?}"
        );
    }
    let mut t = user_theme("rsi", "theme-1", "Mine");
    t["colors"].as_object_mut().unwrap().remove("bad");
    t["colors"]["background-image"] = json!("#fff");
    assert_eq!(
        problems(&t),
        [
            "colour \"background-image\" is not a theme colour",
            "colour bad is missing"
        ]
    );
    let mut t = user_theme("rsi", "theme-1", "Mine");
    t["colors"] = json!("#fff");
    assert_eq!(problems(&t), ["it has no colours"]);
}

#[test]
fn takes_choices_from_the_fixed_sets_only() {
    let mut t = user_theme("rsi", "theme-1", "Mine");
    t["base"] = json!("cig");
    t["bars"] = json!("glow");
    t["leadingZeros"] = json!("yes");
    t["css"] = json!("body{display:none}");
    t["skin"] = json!("<svg onload=alert(1)>");
    assert_eq!(
        problems(&t),
        [
            "field \"css\" is not allowed",
            "field \"skin\" is not allowed",
            "the base must be one of rsi, drake",
            "bars must be one of segmented, solid",
            "leading zeros must be true or false",
        ]
    );
    let mut t = user_theme("drake", "theme-2", "Mine");
    t["bars"] = json!("solid");
    assert!(check_theme(&t).is_ok());
    assert_eq!(problems(&json!([])), ["it is not a theme"]);
}

#[test]
fn takes_plain_text_names_and_user_ids() {
    let name = |n: Value| {
        let mut t = user_theme("rsi", "theme-1", "x");
        t["name"] = n;
        problems(&t)
    };
    assert_eq!(name(json!("  Night ops  ")), Vec::<String>::new());
    assert_eq!(
        check_theme(&user_theme("rsi", "theme-1", "  Night ops  "))
            .unwrap()
            .name,
        "Night ops"
    );
    let too_long = "x".repeat(MAX_THEME_NAME + 1);
    for bad in [json!(""), json!("   "), json!(too_long), json!(7)] {
        assert_eq!(name(bad), ["the theme name must be 1 to 40 characters"]);
    }
    for bad in ["<b>x</b>", "</style>", "a\u{7}b", "line\nbreak"] {
        assert_eq!(
            name(json!(bad)),
            ["the theme name must be plain text (no < or >)"],
            "{bad:?}"
        );
    }
    let id = |id: Value| {
        let mut t = user_theme("rsi", "x", "Mine");
        t["id"] = id;
        problems(&t)
    };
    assert_eq!(
        id(json!("rsi")),
        ["\"rsi\" is a built-in theme and cannot be changed"]
    );
    for bad in [json!("Theme 1"), json!("a\"]{}"), json!(""), json!(1)] {
        assert_eq!(
            id(bad),
            ["the theme id must be 1 to 40 lower-case letters, digits, - or _"]
        );
    }
}

#[test]
fn css_is_built_from_tokens_and_hex_only() {
    let mut t = user_theme("drake", "theme-1", "Mine");
    t["colors"]["bg"] = json!("#ABC");
    let css = theme_css(&check_theme(&t).unwrap());
    assert!(css.starts_with("[data-theme=\"theme-1\"] { --bg: #abc; --panel: "));
    let t = check_theme(&t).unwrap();
    let type_tokens = 1 + t.fonts.len() + t.sizes.values().map(|s| s.len()).sum::<usize>();
    assert_eq!(css.matches(';').count(), COLOR_TOKENS.len() + type_tokens);
    assert!(!css.contains('<') && !css.contains("url("));
    let all = built_in_css();
    assert!(all.contains("[data-theme=\"rsi\"]") && all.contains("[data-theme=\"drake\"]"));
}

#[test]
fn duplicates_saves_renames_and_removes_and_keeps_them_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cfg").join("themes.json");
    let store = ThemeStore::new(Some(file.clone()));
    assert!(store.user().is_empty());

    let a = store.duplicate("rsi", None).unwrap().theme.unwrap();
    assert_eq!(
        (a.id.as_str(), a.name.as_str(), a.base),
        ("theme-1", "RSI copy", "rsi")
    );
    let b = store.duplicate("rsi", None).unwrap().theme.unwrap();
    assert_eq!((b.id.as_str(), b.name.as_str()), ("theme-2", "RSI copy 2"));
    let c = store
        .duplicate("drake", Some(&json!(" Night amber ")))
        .unwrap()
        .theme
        .unwrap();
    assert_eq!(
        (c.id.as_str(), c.name.as_str(), c.base),
        ("theme-3", "Night amber", "drake")
    );
    assert_eq!(
        store
            .duplicate("drake", Some(&json!("night AMBER")))
            .unwrap()
            .problems,
        ["A theme is already named \"Night amber\""]
    );
    assert_eq!(
        store.duplicate("nope", None).unwrap().problems,
        ["No theme \"nope\""]
    );
    assert_eq!(
        store
            .duplicate("rsi", Some(&json!("<i>")))
            .unwrap()
            .problems,
        ["the theme name must be plain text (no < or >)"]
    );

    // Edit colours and choices, and rename.
    let mut edit = to_js_value(&a);
    edit["name"] = json!("Galaxy night");
    edit["colors"]["select"] = json!("#FF0000");
    edit["bars"] = json!("solid");
    edit["leadingZeros"] = json!(false);
    edit["fonts"]["text"] = json!("sans");
    let saved = store.save(&edit).unwrap();
    assert!(saved.problems.is_empty(), "{:?}", saved.problems);
    let saved = saved.theme.unwrap();
    assert_eq!(saved.colors.get("select"), Some("#ff0000"));
    assert_eq!(
        (
            saved.bars,
            saved.leading_zeros,
            saved.fonts["text"].as_str()
        ),
        ("solid", false, "sans")
    );

    let mut clash = to_js_value(&b);
    clash["name"] = json!("drake");
    assert_eq!(
        store.save(&clash).unwrap().problems,
        ["A theme is already named \"Drake\""]
    );
    let mut rebase = to_js_value(&b);
    rebase["base"] = json!("drake");
    assert_eq!(
        store.save(&rebase).unwrap().problems,
        ["The base cannot be changed; duplicate the other built-in instead"]
    );
    assert_eq!(
        store
            .save(&user_theme("rsi", "theme-9", "New"))
            .unwrap()
            .problems,
        ["No theme \"theme-9\"; duplicate one to make a new theme"]
    );
    assert_eq!(
        store
            .save(&user_theme("rsi", "rsi", "RSI"))
            .unwrap()
            .problems,
        ["\"rsi\" is a built-in theme and cannot be changed"]
    );

    // The file holds the user themes only, and a new store reads them back the same.
    let text = std::fs::read_to_string(&file).unwrap();
    let on_disk: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(on_disk["schemaVersion"], 1);
    assert_eq!(
        on_disk["themes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["theme-1", "theme-2", "theme-3"]
    );
    let again = ThemeStore::new(Some(file.clone()));
    assert_eq!(again.user(), store.user());
    assert_eq!(again.get("theme-1").unwrap(), saved);

    assert_eq!(
        store.remove("rsi").unwrap().problems,
        ["\"rsi\" is a built-in theme and cannot be removed"]
    );
    assert!(store.remove("theme-2").unwrap().problems.is_empty());
    assert_eq!(
        store.remove("theme-2").unwrap().problems,
        ["No theme \"theme-2\""]
    );
    // The freed id is used again.
    assert_eq!(
        store.duplicate("rsi", None).unwrap().theme.unwrap().id,
        "theme-2"
    );
    assert_eq!(
        ThemeStore::new(Some(file)).ids(),
        ["rsi", "drake", "theme-1", "theme-2", "theme-3"]
            .map(String::from)
            .into()
    );
}

#[test]
fn caps_the_user_themes() {
    let store = ThemeStore::default();
    for _ in 0..MAX_USER_THEMES {
        assert!(store.duplicate("drake", None).unwrap().problems.is_empty());
    }
    assert_eq!(
        store.duplicate("drake", None).unwrap().problems,
        ["At most 20 themes of your own"]
    );
}

#[test]
fn leaves_out_bad_or_twice_used_themes_from_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("themes.json");
    let mut evil = user_theme("rsi", "theme-2", "Evil");
    evil["colors"]["bg"] = json!("red;background:url(x)");
    let doc = json!({ "schemaVersion": 1, "themes": [
        user_theme("rsi", "theme-1", "Good"),
        evil,
        user_theme("drake", "theme-1", "Twice"),
        user_theme("drake", "rsi", "Shadow"),
        { "id": "theme-4", "name": "Bare" },
    ] });
    std::fs::write(&file, doc.to_string()).unwrap();
    let store = ThemeStore::new(Some(file.clone()));
    let names: Vec<String> = store.user().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["Good"]);

    std::fs::write(&file, "{not json").unwrap();
    assert!(ThemeStore::new(Some(file)).user().is_empty());
}

#[test]
fn falls_back_to_the_dashboard_theme_then_rsi() {
    let store = ThemeStore::default();
    let mine = store.duplicate("drake", None).unwrap().theme.unwrap();
    assert_eq!(store.resolve(Some(&mine.id), Some("rsi")).id, mine.id);
    assert_eq!(store.resolve(None, Some("drake")).id, "drake");
    assert_eq!(store.resolve(Some("gone"), Some("drake")).id, "drake");
    assert_eq!(store.resolve(Some("gone"), Some("gone-too")).id, "rsi");
    assert_eq!(store.resolve(None, None).id, "rsi");
    store.remove(&mine.id).unwrap();
    assert_eq!(store.resolve(Some(&mine.id), None).id, "rsi");
}

#[test]
fn a_tab_names_a_known_theme_only() {
    let known = known_themes(&["rsi", "drake", "theme-1"]);
    let strict = |extra: Value| check_tab(&tab_with(extra), &known, true);
    let ok = strict(json!({ "theme": "theme-1" }));
    assert!(ok.problems.is_empty());
    assert_eq!(ok.tab.unwrap().theme.as_deref(), Some("theme-1"));
    assert_eq!(
        strict(json!({ "theme": "neon" })).problems,
        ["Tab \"Test\": unknown theme \"neon\""]
    );
    let form =
        "Tab \"Test\": the theme must be a theme name (1 to 40 lower-case letters, digits, - or _)";
    for bad in [
        json!("Drake"),
        json!("drake;color:red"),
        json!("</style>"),
        json!(null),
        json!({ "id": "x", "colors": { "bg": "#000" } }),
    ] {
        assert_eq!(strict(json!({ "theme": bad })).problems, [form], "{bad}");
    }

    let lenient = check_tab(&tab_with(json!({ "theme": "neon" })), &known, false);
    assert_eq!(
        lenient.skipped,
        ["Tab \"Test\": theme left out, unknown theme \"neon\""]
    );
    assert_eq!(lenient.tab.unwrap().theme, None);

    // The service's own file is read before the user themes are listed: the form is checked,
    // the name is kept, and the page falls back if the theme is gone.
    let own = check_tab(
        &tab_with(json!({ "theme": "theme-7" })),
        &Known::default(),
        false,
    );
    assert_eq!(own.tab.unwrap().theme.as_deref(), Some("theme-7"));
}

#[test]
fn an_import_names_themes_but_cannot_bring_any() {
    let known = known_themes(&["rsi", "drake", "theme-1"]);
    let file = json!({
        "schemaVersion": 1,
        "theme": "drake",
        "themes": [user_theme("rsi", "theme-9", "Smuggled")],
        "tabs": [
            tab_with(json!({ "id": "a", "name": "A", "theme": "theme-1" })),
            tab_with(json!({ "id": "b", "name": "B", "theme": "theme-9" })),
            tab_with(json!({ "id": "c", "name": "C", "theme": { "id": "theme-9", "colors": {} }, "themes": [] })),
        ],
    });
    let (dash, summary) = read_dashboard(Some(&file), &known);
    assert_eq!(
        summary.skipped,
        [
            "Ignored field \"themes\"",
            "Tab \"B\": theme left out, unknown theme \"theme-9\"",
            "Tab \"C\": ignored field \"themes\"",
            "Tab \"C\": theme left out, the theme must be a theme name (1 to 40 lower-case letters, digits, - or _)",
        ]
    );
    let dash = dash.unwrap();
    assert_eq!(dash.theme.as_deref(), Some("drake"));
    let themes: Vec<Option<&str>> = dash.tabs.iter().map(|t| t.theme.as_deref()).collect();
    assert_eq!(themes, [Some("theme-1"), None, None]);
    let text = crate::json::to_text(&dash);
    assert!(!text.contains("Smuggled") && !text.contains("colors"));

    let (dash, summary) = read_dashboard(
        Some(&json!({ "schemaVersion": 1, "theme": "Neon<", "tabs": [tab_with(json!({}))] })),
        &known,
    );
    assert_eq!(
        summary.skipped,
        [
            "Dashboard theme left out, the theme must be a theme name (1 to 40 lower-case letters, digits, - or _)"
        ]
    );
    assert_eq!(dash.unwrap().theme, None);
}

#[test]
fn the_dashboard_keeps_its_theme_and_drops_a_removed_one() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    let store = super::tests::one_tab_store(Some(file.clone()));
    let known = known_themes(&["rsi", "drake", "theme-1"]);
    assert_eq!(
        store
            .set_theme(Some(&json!("neon")), &known)
            .unwrap()
            .problems,
        ["unknown theme \"neon\""]
    );
    assert!(
        store
            .set_theme(Some(&json!("theme-1")), &known)
            .unwrap()
            .problems
            .is_empty()
    );
    let mut main = crate::json::to_js_value(&store.get().tabs[0]);
    main["theme"] = json!("theme-1");
    assert!(store.save_tab(&main, &known).unwrap().is_empty());
    let mut other = tab_with(json!({ "id": "other", "name": "Other", "theme": "drake" }));
    assert!(store.save_tab(&other, &known).unwrap().is_empty());
    let copy = store.duplicate_tab("main").unwrap().tab.unwrap();
    assert_eq!(copy.theme.as_deref(), Some("theme-1"));

    let text = std::fs::read_to_string(&file).unwrap();
    let on_disk: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        on_disk.as_object().unwrap().keys().collect::<Vec<_>>(),
        [
            "schemaVersion",
            "active",
            "switchOnShipChange",
            "dashboards"
        ]
    );
    let generic = &on_disk["dashboards"][0];
    assert_eq!(
        generic.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["id", "name", "theme", "tabs"]
    );
    assert_eq!(generic["tabs"][0]["theme"], "theme-1");
    let again = DashboardStore::new(Some(file.clone()));
    assert_eq!(again.get(), store.get());

    store.drop_theme("theme-1").unwrap();
    let d = store.get();
    assert_eq!(d.theme, None);
    let themes: Vec<Option<&str>> = d.tabs.iter().map(|t| t.theme.as_deref()).collect();
    assert_eq!(themes, [None, None, Some("drake")]);

    // A saved tab without a theme follows the dashboard's again.
    other["theme"] = Value::Null;
    other.as_object_mut().unwrap().remove("theme");
    assert!(store.save_tab(&other, &known).unwrap().is_empty());
    assert_eq!(store.tab("other").unwrap().theme, None);
    assert!(
        store
            .set_theme(Some(&Value::Null), &known)
            .unwrap()
            .problems
            .is_empty()
    );
    assert_eq!(
        store.get().theme.as_deref(),
        Some(DEFAULT_THEME),
        "the default is written"
    );
}

#[test]
fn text_fields_are_readable_in_every_built_in_theme() {
    // WCAG 2: 4.5:1 for text, 3:1 for the placeholder and the focus ring (non-text contrast).
    for t in built_in_themes().iter() {
        let c = |token: &str| t.colors.get(token).unwrap();
        let ratio = |a, b| contrast(c(a), c(b)).unwrap();
        assert!(
            ratio("input-fg", "input-bg") >= 4.5,
            "{}: text {:.2}",
            t.id,
            ratio("input-fg", "input-bg")
        );
        assert!(
            ratio("input-placeholder", "input-bg") >= 3.0,
            "{}: placeholder {:.2}",
            t.id,
            ratio("input-placeholder", "input-bg")
        );
        assert!(
            ratio("input-focus", "input-bg") >= 3.0,
            "{}: focus {:.2}",
            t.id,
            ratio("input-focus", "input-bg")
        );
        // The field stands out from the panel it sits on, and from the page.
        assert!(
            ratio("input-focus", "panel") >= 3.0,
            "{}: focus on panel",
            t.id
        );
    }
    assert!((contrast("#000", "#fff").unwrap() - 21.0).abs() < 1e-9);
    assert!((contrast("#777", "#777").unwrap() - 1.0).abs() < 1e-9);
}

#[test]
fn a_theme_saved_before_the_input_colours_takes_them_from_its_own() {
    let mut t = user_theme("drake", "theme-1", "Old");
    for (token, _) in INPUT_FALLBACKS {
        t["colors"].as_object_mut().unwrap().remove(*token);
    }
    let read = check_theme(&t).unwrap();
    for (token, from) in INPUT_FALLBACKS {
        assert_eq!(read.colors.get(token), read.colors.get(from), "{token}");
    }
}

#[test]
fn a_new_tab_follows_the_theme_in_use() {
    let store = super::tests::one_tab_store(None);
    let known = known_themes(&["rsi", "drake", "theme-1"]);
    assert!(
        store
            .set_theme(Some(&json!("drake")), &known)
            .unwrap()
            .problems
            .is_empty()
    );
    // The page shows RSI (the tab's own theme) over a Drake dashboard: the new tab is RSI too.
    let rsi = store
        .add_tab_in(None, Some(&json!("rsi")), &known)
        .unwrap()
        .tab
        .unwrap();
    assert_eq!(rsi.theme.as_deref(), Some("rsi"));
    // The theme in use is the dashboard's: the new tab follows the dashboard, as before.
    let same = store
        .add_tab_in(None, Some(&json!("drake")), &known)
        .unwrap()
        .tab
        .unwrap();
    assert_eq!(same.theme, None);
    assert_eq!(store.add_tab(None).unwrap().tab.unwrap().theme, None);
    assert_eq!(
        store
            .add_tab_in(None, Some(&json!("neon")), &known)
            .unwrap()
            .problems,
        ["unknown theme \"neon\""]
    );
    assert_eq!(store.get().tabs.len(), 4);
    // With no dashboard theme stored the default is the one in use.
    let fresh = super::tests::one_tab_store(None);
    assert_eq!(fresh.get().theme, None);
    let t = fresh
        .add_tab_in(None, Some(&json!(DEFAULT_THEME)), &known)
        .unwrap()
        .tab
        .unwrap();
    assert_eq!(t.theme, None);
}

#[test]
fn every_meaning_is_readable_in_every_built_in_theme() {
    for t in built_in_themes().iter() {
        for (meaning, bg, fg, least) in MEANINGS {
            let (b, f) = (t.colors.get(bg).unwrap(), t.colors.get(fg).unwrap());
            let ratio = contrast(f, b).unwrap();
            assert!(ratio >= *least, "{} {meaning}: {ratio:.2}", t.id);
        }
    }
}

#[test]
fn meanings_name_colour_tokens_and_rsi_lights_on_in_teal() {
    let mut seen = HashSet::new();
    for (meaning, bg, fg, _) in MEANINGS {
        assert!(seen.insert(*meaning), "{meaning} twice");
        assert!(
            COLOR_TOKENS.contains(bg) && COLOR_TOKENS.contains(fg),
            "{meaning}"
        );
    }
    // On is never a warning hue: it differs from every amber and red pair.
    for t in built_in_themes().iter() {
        let on = t.colors.get("lamp-on-fg").unwrap();
        for warm in ["warn", "bad", "lamp-minor-fg", "lamp-major-fg"] {
            assert_ne!(Some(on), t.colors.get(warm), "{}: {warm}", t.id);
        }
    }
    let rsi = built_in_theme("rsi").unwrap();
    assert_eq!(rsi.colors.get("lamp-on-bg"), Some("#0b4f49"));
    assert_eq!(rsi.colors.get("lamp-on-fg"), Some("#45f0d4"));
}

#[test]
fn the_dashboard_page_maps_every_meaning_to_its_pair() {
    let page = include_str!("../../../../pages/dash.html");
    for (meaning, bg, fg, _) in MEANINGS {
        for (side, token) in [("bg", bg), ("fg", fg)] {
            let decl = format!("--m-{meaning}-{side}: var(--{token});");
            assert!(page.contains(&decl), "dash.html lacks {decl}");
        }
    }
}

// ---------------------------------------------------------------- theme files

const RSI_FILE: &str = include_str!("../../../../pages/themes/rsi.json");

fn read_themes(
    shipped: &std::path::Path,
    settings: &std::path::Path,
    last: Option<&ThemeFiles>,
) -> (ThemeFiles, Vec<sc_core::shipped::Fallback>, Vec<String>) {
    let (mut fell, mut errors) = (Vec::new(), Vec::new());
    let files =
        super::themes::read_files(Some(shipped), Some(settings), last, &mut fell, &mut errors);
    let errors = errors
        .into_iter()
        .map(|e| format!("{}: {}", e.file, e.reason))
        .collect();
    (files, fell, errors)
}

fn bg_of(files: &ThemeFiles, id: &str) -> String {
    let (_, t) = files
        .shipped
        .iter()
        .chain(&files.player)
        .find(|(_, t)| t.id == id)
        .unwrap();
    t.colors.get("bg").unwrap().to_owned()
}

fn with_bg(text: &str, id: &str, bg: &str) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    v["id"] = json!(id);
    v["colors"]["bg"] = json!(bg);
    v.to_string()
}

#[test]
fn the_built_in_themes_are_the_repo_files_and_the_ship_list_names_them() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = std::fs::read_to_string(root.join("tools/shipped-files.txt")).unwrap();
    assert!(
        list.lines()
            .any(|l| l.split_whitespace().eq(["pages/themes/*.json", "themes/"])),
        "tools/shipped-files.txt does not ship pages/themes/*.json"
    );
    let dir = tempfile::tempdir().unwrap();
    let (files, fell, errors) = read_themes(dir.path(), dir.path(), None);
    assert!(fell.is_empty() && errors.is_empty());
    let names: Vec<(&str, &str)> = files
        .shipped
        .iter()
        .map(|(n, t)| (n.as_str(), t.id.as_str()))
        .collect();
    assert_eq!(names, [("rsi.json", "rsi"), ("drake.json", "drake")]);
    assert_eq!(bg_of(&files, "rsi"), "#0c1318");
}

#[test]
fn a_built_in_theme_edited_beside_the_exe_is_used_and_a_mistake_keeps_the_last_good() {
    let shipped = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    let file = shipped.path().join("themes/rsi.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, with_bg(RSI_FILE, "rsi", "#102030")).unwrap();
    let (good, fell, _) = read_themes(shipped.path(), settings.path(), None);
    assert!(fell.is_empty());
    assert_eq!(bg_of(&good, "rsi"), "#102030");

    // A typing mistake and a colour that is not one: the last good version, said in the report.
    for broken in [
        RSI_FILE.replacen('{', "{,", 1),
        with_bg(RSI_FILE, "rsi", "red"),
    ] {
        std::fs::write(&file, broken).unwrap();
        let (after, fell, _) = read_themes(shipped.path(), settings.path(), Some(&good));
        assert_eq!(bg_of(&after, "rsi"), "#102030");
        assert_eq!(fell.len(), 1, "{fell:?}");
        assert_eq!(fell[0].file, "shipped/themes/rsi.json");
        assert_eq!(fell[0].stood_in, sc_core::shipped::StoodIn::LastGood);
        // At start, with no last good version, the copy built in.
        let (fresh, fell, _) = read_themes(shipped.path(), settings.path(), None);
        assert_eq!(bg_of(&fresh, "rsi"), "#0c1318");
        assert_eq!(fell[0].stood_in, sc_core::shipped::StoodIn::BuiltIn);
    }
}

#[test]
fn a_players_theme_file_loads_keeps_its_last_good_and_never_takes_a_built_in_or_made_id() {
    let shipped = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    let dir = settings.path().join("themes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("night.json"),
        with_bg(RSI_FILE, "night", "#000000"),
    )
    .unwrap();
    std::fs::write(dir.join("rsi.json"), with_bg(RSI_FILE, "rsi", "#000000")).unwrap();
    std::fs::write(
        dir.join("theme-1.json"),
        with_bg(RSI_FILE, "theme-1", "#000000"),
    )
    .unwrap();
    std::fs::write(
        dir.join("other.json"),
        with_bg(RSI_FILE, "night", "#000000"),
    )
    .unwrap();
    std::fs::write(dir.join("gone.json"), "{").unwrap();
    let (good, _, errors) = read_themes(shipped.path(), settings.path(), None);
    assert_eq!(bg_of(&good, "night"), "#000000");
    assert_eq!(good.player.len(), 1);
    assert_eq!(good.player[0].0, "themes/night.json");
    assert_eq!(good.unread, ["gone", "other"]);
    let joined = errors.join("\n");
    assert!(
        joined.contains("themes/rsi.json: \"rsi\" is a built-in theme"),
        "{joined}"
    );
    assert!(
        joined.contains("themes/theme-1.json: a theme file is named for its id"),
        "{joined}"
    );
    assert!(
        joined.contains("themes/other.json: the id must be the file's name"),
        "{joined}"
    );
    assert!(joined.contains("themes/gone.json: is not JSON"), "{joined}");

    std::fs::write(dir.join("night.json"), "{").unwrap();
    let (after, _, errors) = read_themes(shipped.path(), settings.path(), Some(&good));
    assert_eq!(bg_of(&after, "night"), "#000000", "the last good version");
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("themes/night.json: is not JSON")
                && e.ends_with("the last good version is in use")),
        "{errors:?}"
    );
}

#[test]
fn a_players_theme_file_is_listed_and_drawn_but_changed_only_in_its_file() {
    let shipped = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(settings.path().join("themes")).unwrap();
    std::fs::write(
        settings.path().join("themes/night.json"),
        with_bg(RSI_FILE, "night", "#000000"),
    )
    .unwrap();
    let cat = crate::widgets::read_all(
        Some(shipped.path()),
        Some(&settings.path().join("widgets")),
        None,
        0,
    );
    sc_core::catalog::install_on_this_thread(cat);
    let store = ThemeStore::default();
    let model = store.model();
    assert_eq!(model["files"][0]["id"], "night");
    assert_eq!(model["files"][0]["file"], "themes/night.json");
    assert!(store.ids().contains("night"));
    assert_eq!(
        store.resolve(Some("night"), None).colors.get("bg"),
        Some("#000000")
    );
    let mut edit = model["files"][0].clone();
    edit.as_object_mut().unwrap().remove("file");
    let refused = store.save(&edit).unwrap().problems.join(" ");
    assert!(
        refused.contains("is read from themes/night.json"),
        "{refused}"
    );
    assert!(store.remove("night").unwrap().problems[0].contains("is read from"));
    let copy = store.duplicate("night", None).unwrap().theme.unwrap();
    assert_eq!(copy.colors.get("bg"), Some("#000000"));
}

/// The player's format 3 themes.json: each theme is read by the themes the board draws in,
/// merged by id with the shipped ones; a shipped id is refused, and its fonts come from the
/// shared font list, the shipped one and the player's own merged. A font not in the list leaves
/// that role to the base and is named. The theme editor never writes over the file.
#[test]
fn a_players_format_3_themes_json_is_read_merged_by_id_with_the_shared_font_list() {
    let shipped = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    let file: Value = serde_json::from_str(RSI_FILE).unwrap();
    let mut colours = file["colors"].clone();
    colours["bg"] = json!("#010203");
    let theme = |fonts: Value| {
        json!({ "name": "Dusk", "base": "rsi", "bars": "solid", "leadingZeros": false,
                "colours": colours, "fonts": fonts })
    };
    let themes = json!({ "format": 3,
        "fonts": { "my-serif": { "family": "'Georgia', serif" },
                   "mono": { "family": "'Comic Sans', cursive" } },
        "themes": {
            "dusk": theme(json!({ "text": "my-serif", "ui": "condensed", "label": "my-serif" })),
            "rsi": theme(json!({})),
            "fog": theme(json!({ "text": "no-such-font", "ui": "mono" })) } });
    std::fs::write(settings.path().join("themes.json"), themes.to_string()).unwrap();
    let cat = crate::widgets::read_all(
        Some(shipped.path()),
        Some(&settings.path().join("widgets")),
        None,
        0,
    );
    let loaded = crate::widgets::loaded_of(&cat).unwrap();
    sc_core::catalog::install_on_this_thread(cat);
    let store = ThemeStore::default();
    let dusk = store.get("dusk").expect("the player's theme is read");
    assert_eq!(dusk.colors.get("bg"), Some("#010203"));
    assert_eq!(dusk.bars, "solid");
    assert_eq!(dusk.family_css("text"), "\"Georgia\", serif");
    assert!(
        dusk.family_css("ui").contains("Barlow Semi Condensed"),
        "a shipped font from the shared list: {}",
        dusk.family_css("ui")
    );
    assert_eq!(
        store.resolve(Some("rsi"), None).colors.get("bg"),
        built_in_theme("rsi").unwrap().colors.get("bg"),
        "a shipped id is never replaced"
    );
    let report: Vec<String> = loaded.v3.report.iter().map(|f| f.line()).collect();
    assert!(
        report.iter().any(|l| l.contains("rsi is built in")),
        "{report:?}"
    );
    assert!(
        report.iter().any(|l| l.contains("mono is built in")),
        "a shipped font id is refused too: {report:?}"
    );
    let fog = store
        .get("fog")
        .expect("an unknown font leaves the theme loading");
    assert_eq!(
        fog.family_css("text"),
        built_in_theme("rsi").unwrap().family_css("text")
    );
    assert!(
        loaded
            .errors
            .iter()
            .any(|e| e.file == "themes.json" && e.key == "themes.fog.fonts.text"),
        "{:?}",
        loaded.errors
    );
    let ids = store.ids();
    assert!(ids.contains("dusk") && ids.contains("fog"));
    assert_eq!(
        store.model()["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["file"] == "themes.json")
            .count(),
        2
    );

    let editor = ThemeStore::new(Some(settings.path().join("themes.json")));
    assert!(
        editor.duplicate("dusk", None).is_err(),
        "never written over"
    );
    let kept: Value =
        serde_json::from_slice(&std::fs::read(settings.path().join("themes.json")).unwrap())
            .unwrap();
    assert_eq!(kept, themes);
}

/// The built-in themes are kept twice: pages/themes/<id>.json, which the board reads, and the
/// format 3 pages/format3/themes.json, which a player's themes.json extends. The two say the same:
/// each theme's colours, fonts and sizes, and each face a theme file keeps is the font list's.
#[test]
fn the_built_in_theme_files_match_the_format3_themes_file() {
    let pages = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pages");
    let read = |p: std::path::PathBuf| -> Value {
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
    };
    let format3 = read(pages.join("format3/themes.json"));
    let faces: serde_json::Map<String, Value> = format3["fonts"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, f)| {
            let stack = f["family"].as_str().unwrap().split(',');
            let names: Vec<&str> = stack.map(|n| n.trim().trim_matches('\'')).collect();
            (id.clone(), json!(names))
        })
        .collect();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(pages.join("themes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            files.push(read(path));
        }
    }
    let mut ids: Vec<&str> = files.iter().map(|t| t["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    let mut format3_ids: Vec<&str> = format3["themes"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    format3_ids.sort_unstable();
    assert_eq!(ids, format3_ids, "the same built-in themes in both");
    for file in &mut files {
        let id = file["id"].as_str().unwrap().to_owned();
        let t = format3["themes"][&id].as_object().unwrap();
        let own_faces = file.as_object_mut().unwrap().remove("faces").unwrap();
        for (font, family) in own_faces.as_object().unwrap() {
            assert_eq!(Some(family), faces.get(font), "{id}: the face of {font}");
        }
        for font in t["fonts"].as_object().unwrap().values() {
            assert!(
                own_faces.get(font.as_str().unwrap()).is_some(),
                "{id}: {font} has a face"
            );
        }
        let mut expected = json!({ "format": 1, "id": id });
        for (k, v) in t {
            let key = if k == "colours" { "colors" } else { k.as_str() };
            expected[key] = v.clone();
        }
        assert_eq!(file, &expected, "pages/themes/{id}.json");
    }
}
