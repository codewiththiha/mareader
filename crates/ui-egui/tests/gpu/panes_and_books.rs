//! Split-pane paper, mode fades, and book picture theming on wgpu.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn film_grain_multiplies_light_and_screens_dark_as_the_reference() -> Out {
    for theme in ["light", "dark"] {
        let mut h = reader(&[("theme", theme)]);
        let plain = h.render()?;
        h.state_mut().set_option("grain", "static")?;
        h.state_mut().set_option("grain_intensity", "100")?;
        h.run_steps(2);
        let grained = h.render()?;
        let look = h.state().settings().appearance;
        let grain = FilmGrain::of(&look).ok_or("grain is on")?;
        assert_eq!(grain.screen, theme == "dark");
        let ppp = plain.width() as f32 / SIZE.x;
        let (x0, y0) = ((780.0 * ppp) as u32, (560.0 * ppp) as u32);
        let (mut worst, mut values) = (0, Vec::new());
        for y in y0..y0 + 40 {
            for x in x0..x0 + 40 {
                let want = grained_by_reference(&plain, grain, ppp, x, y);
                let [r, g, b, _] = grained.get_pixel(x, y).0;
                for (got, want) in [r, g, b].into_iter().zip(want) {
                    worst = worst.max((i32::from(got) - i32::from(want)).abs());
                }
                values.push(f64::from(g));
            }
        }
        let n = values.len() as f64;
        let avg = values.iter().sum::<f64>() / n;
        let spread = (values.iter().map(|v| (v - avg).powi(2)).sum::<f64>() / n).sqrt();
        assert!(worst <= 3, "{theme}: off the reference by {worst}");
        assert!(spread > 3.0, "{theme}: the grain varies, spread {spread}");
        let before = f64::from(plain.get_pixel(x0, y0).0[1]);
        let darker = avg < before;
        assert_eq!(darker, theme == "light", "{theme}: {before} became {avg}");
        h.state_mut().set_option("grain", "off")?;
        h.run_steps(2);
        let off = h.render()?;
        let same = (y0..y0 + 40)
            .all(|y| (x0..x0 + 40).all(|x| off.get_pixel(x, y) == plain.get_pixel(x, y)));
        assert!(same, "{theme}: grain off leaves the paper untouched");
    }
    Ok(())
}

#[test]
fn split_panes_fill_with_their_own_paper() -> Out {
    let mut h = reader(&[("panes", "2"), ("independent", "true")]);
    h.run_steps(2);
    let image = h.render()?;
    let ppp = image.width() as f32 / SIZE.x;
    let app = h.state();
    let mut papers = Vec::new();
    for (pane, x) in app.panes().into_iter().zip([0.25, 0.75]) {
        let want = mareader_ui_egui::theme::Tokens::new(&app.look(pane)).paper;
        let at = ((SIZE.x * x * ppp) as u32, (SIZE.y * 0.9 * ppp) as u32);
        let [r, g, b, _] = image.get_pixel(at.0, at.1).0;
        let off = [(r, want.r()), (g, want.g()), (b, want.b())]
            .map(|(got, want)| (i32::from(got) - i32::from(want)).abs());
        assert!(
            off.iter().all(|d| *d <= 2),
            "{pane:?}: {r} {g} {b} vs {want:?}"
        );
        papers.push(want);
    }
    assert_ne!(papers.first(), papers.last(), "each pane its own paper");
    Ok(())
}

#[test]
fn pages_keep_inside_a_split_pane_s_round_corners() -> Out {
    let options = [
        ("pdf", "sample"),
        ("panes", "2"),
        ("corners", "rounded"),
        ("pane_gap", "12"),
    ];
    let mut h = reader(&options);
    h.run_steps(2);
    let image = h.render()?;
    let ppp = image.width() as f32 / SIZE.x;
    let rects = h.state().pane_rects().to_vec();
    let Some(&(_, r)) = rects.first() else {
        return Err("no panes drawn".into());
    };
    let page = rgb_at(&image, ppp, r.left_bottom() + egui::vec2(40.0, -40.0));
    let gap = rgb_at(&image, ppp, egui::pos2(r.right() + 6.0, r.center().y));
    let corner = rgb_at(&image, ppp, r.left_bottom() + egui::vec2(1.0, -1.5));
    assert!(apart(page, gap) > 8, "page {page:?} vs gap {gap:?}");
    assert!(
        apart(corner, gap) < apart(corner, page),
        "corner {corner:?} shows the page {page:?}, not the gap {gap:?}"
    );
    Ok(())
}

#[test]
fn a_mode_click_fades_from_the_old_look() -> Out {
    use mareader_appearance::BaseMode;
    let mut h = reader(&[("pdf", "sample"), ("open", "appearance")]);
    let base = |h: &Harness<'static, MareaderApp>| h.state().look(h.state().active_pane()).base;
    let light = luma(&h.render()?, 80, 625);
    h.get_by_label("Dark").click();
    h.step();
    assert_eq!(base(&h), BaseMode::Dark, "state lands at once");
    assert!(h.state().fading(), "the old look fades out over the new");
    h.run_steps(4);
    let mid = luma(&h.render()?, 80, 625);
    h.run();
    assert!(!h.state().fading(), "the fade ends");
    let dark = luma(&h.render()?, 80, 625);
    assert!(light > mid + 15 && mid > dark + 15, "{light} {mid} {dark}");
    let mut look = h.state().look(h.state().active_pane());
    look.base = BaseMode::Dim;
    let cmd = Sent::Engine(Command::SetAppearance(look));
    h.state_mut().queue(cmd);
    h.step();
    assert_eq!(base(&h), BaseMode::Dim, "a queued change lands at once");
    assert!(!h.state().fading());
    Ok(())
}

#[test]
fn with_animations_off_a_mode_click_lands_at_once() -> Out {
    use mareader_appearance::BaseMode;
    let mut h = reader(&[
        ("pdf", "sample"),
        ("animations", "false"),
        ("open", "appearance"),
    ]);
    h.get_by_label("Dark").click();
    h.step();
    let app = h.state();
    assert_eq!(app.look(app.active_pane()).base, BaseMode::Dark);
    assert!(!app.fading());
    Ok(())
}

#[test]
fn texture_for_each_patterns_every_open_pane() -> Out {
    use mareader_appearance::OverlayMode;
    use mareader_engine::settings::Tab;
    let options = [
        ("pdf", "sample"),
        ("panes", "2"),
        ("focus", "2"),
        ("pdf", "sample"),
    ];
    let mut h = reader(&options);
    h.run_steps(4);
    let app = h.state();
    let panes = app.panes();
    let open = panes
        .iter()
        .filter(|p| app.documents().reading(**p).is_some());
    assert_eq!(open.count(), 2, "a book in each pane");
    for (lo, hi) in page_spread(&mut h)? {
        assert!(hi - lo < 6, "plain pages first: {lo}..{hi}");
    }
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Panes)));
    h.run();
    let switch = "Independent overlays for each pane";
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, switch)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, switch)
        .click();
    h.run();
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run();
    h.run_steps(4);
    let app = h.state();
    let textures: Vec<OverlayMode> = app
        .panes()
        .into_iter()
        .map(|p| app.look(p).overlay)
        .collect();
    assert!(!textures.contains(&OverlayMode::None), "{textures:?}");
    assert_ne!(textures.first(), textures.last(), "{textures:?}");
    for (lo, hi) in page_spread(&mut h)? {
        assert!(hi - lo >= 6, "a pattern on every page: {lo}..{hi}");
    }
    Ok(())
}

#[test]
fn the_palette_s_texture_for_each_patterns_every_open_pane() -> Out {
    use mareader_appearance::OverlayMode;
    let options = [
        ("pdf", "sample"),
        ("panes", "2"),
        ("focus", "2"),
        ("pdf", "sample"),
    ];
    let mut h = reader(&options);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run();
    let switch =
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Separate overlay per pane");
    switch.scroll_to_me();
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Separate overlay per pane")
        .click();
    h.run();
    h.run_steps(4);
    let app = h.state();
    assert!(
        app.settings().workspace.independent_overlays,
        "the switch took"
    );
    let textures: Vec<OverlayMode> = app
        .panes()
        .into_iter()
        .map(|p| app.look(p).overlay)
        .collect();
    assert!(!textures.contains(&OverlayMode::None), "{textures:?}");
    assert_ne!(textures.first(), textures.last(), "{textures:?}");
    for (lo, hi) in page_spread(&mut h)? {
        assert!(hi - lo >= 6, "a pattern on every page: {lo}..{hi}");
    }
    Ok(())
}

#[test]
fn a_book_page_takes_its_own_paper_not_the_pdf_filter() -> Out {
    for theme in ["light", "dark", "dim"] {
        let options = [
            ("epub", "sample:3"),
            ("view", "single"),
            ("animations", "false"),
            ("theme", theme),
        ];
        let mut h = reader(&options);
        let pane = h.state().active_pane();
        h.state_mut()
            .queue(mareader_ui_egui::ui_command::Sent::Engine(Command::GoTo {
                pane,
                page: 1,
            }));
        h.run();
        h.run_steps(2);
        let image = h.render()?;
        let (w, ht) = image.dimensions();
        let got = image.get_pixel(w / 20, ht * 3 / 7).0;
        let p = h.state().settings().appearance.text_palette().paper;
        let want = [p.0, p.1, p.2].map(i32::from);
        let off = (0..3).map(|i| (i32::from(got[i]) - want[i]).abs()).max();
        assert!(off <= Some(3), "{theme}: got {got:?}, want {want:?}");
    }
    Ok(())
}

#[test]
fn a_book_s_pictures_keep_their_colours_in_the_dark_unless_themed() -> Out {
    let options = [
        ("epub", "sample:3"),
        ("view", "single"),
        ("animations", "false"),
        ("pdf_mode", "mode1"),
    ];
    let mut h = reader(&options);
    let light = h.render()?;
    h.state_mut().set_option("theme", "dark")?;
    h.run();
    let dark = h.render()?;
    h.state_mut().set_option("theme_pictures", "true")?;
    h.run();
    let themed = h.render()?;
    let (w, ht) = light.dimensions();
    let points = [(w / 2, ht / 2), (w / 2, ht / 3), (w * 3 / 7, ht * 3 / 5)];
    let mut moved = 0;
    for (x, y) in points {
        let (a, b, c) = (luma(&light, x, y), luma(&dark, x, y), luma(&themed, x, y));
        assert!((a - b).abs() <= 3, "the cover kept its colours: {a} {b}");
        moved = moved.max((a - c).abs());
    }
    assert!(
        moved > 40,
        "themed, the cover follows the dark page: {moved}"
    );
    Ok(())
}

#[test]
fn the_ink_dial_lightens_a_book_s_text_and_leaves_its_pictures() -> Out {
    let options = [
        ("epub", "sample:3"),
        ("view", "single"),
        ("animations", "false"),
        ("pdf_mode", "mode1"),
    ];
    let mut h = reader(&options);
    let cover = h.render()?;
    h.state_mut().set_option("ink", "30")?;
    h.run();
    let faded = h.render()?;
    let (w, ht) = cover.dimensions();
    for (x, y) in [(w / 2, ht / 2), (w / 2, ht / 3), (w * 3 / 7, ht * 3 / 5)] {
        let (a, b) = (luma(&cover, x, y), luma(&faded, x, y));
        assert!((a - b).abs() <= 2, "the cover kept its colours: {a} {b}");
    }
    let pane = h.state().active_pane();
    h.state_mut().set_option("ink", "100")?;
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(Command::GoTo {
            pane,
            page: 1,
        }));
    h.run();
    h.run_steps(2);
    let full = dark(&h.render()?, 90);
    h.state_mut().set_option("ink", "30")?;
    h.run();
    let light = dark(&h.render()?, 90);
    assert!(full > 300, "{full} dark text pixels at full ink");
    assert!(light * 20 < full, "{light} still dark at 30 %, of {full}");
    Ok(())
}

#[test]
fn the_library_page_draws_under_a_glass_bar() -> Out {
    let mut h = reader(&[("pdf", "sample"), ("pinned", "true")]);
    h.state_mut().queue(mareader_ui_egui::ui_command::Sent::Ui(
        UiCommand::ShowLibrary,
    ));
    h.run();
    assert!(h.state().library_showing());
    let image = h.render()?;
    let (bar, page) = (luma(&image, 450, 10), luma(&image, 450, 600));
    assert!((bar - page).abs() < 40, "bar {bar}, page {page}");
    Ok(())
}

#[test]
fn preset_pills_are_filled_with_their_own_theme_colour() -> Out {
    let mut h = reader(&[("open", "appearance"), ("appearance_menu", "classic")]);
    h.run_steps(6);
    let image = h.render()?;
    let ppp = image.width() as f32 / SIZE.x;
    let presets = mareader_appearance::builtin_presets();
    let mut fills = Vec::new();
    for name in ["Sepia", "Green", "Night", "Parchment", "Cinema"] {
        let p = presets
            .iter()
            .find(|p| p.name == name)
            .ok_or("built-in preset")?;
        let soft = p.appearance.ui_tokens().accent_soft;
        let want = [i32::from(soft.0), i32::from(soft.1), i32::from(soft.2)];
        let rect = h.get_by_label(name).rect();
        // Inside the left padding, clear of the name's glyphs and the border.
        let at = egui::pos2(rect.left() + 3.0, rect.center().y);
        let got = rgb_at(&image, ppp, at);
        assert!(apart(got, want) <= 14, "{name}: {got:?} vs {want:?}");
        fills.push(want);
    }
    for (i, a) in fills.iter().enumerate() {
        for b in &fills[i + 1..] {
            assert!(apart(*a, *b) > 6, "each preset shows its own colour");
        }
    }
    Ok(())
}
