use super::*;
use crate::block::{BackdropSize, Block, Boxed, Content, Inline, Look, Rise, Role};
use crate::flow::{Flow, PAGE_HEIGHT, PAGE_WIDTH, Typography};
use crate::fonts::Fonts;
use crate::picture::tests::png;

fn designed_look() -> Arc<Look> {
    Arc::new(Look {
        designed: true,
        ..Look::default()
    })
}

fn colour_picture(w: u32, h: u32) -> Option<Arc<Picture>> {
    Picture::probe(png(w, h)).ok().map(Arc::new)
}

#[test]
fn hidden_block_and_veiled_inline_images_leave_pictures_empty() {
    let pic = colour_picture(120, 60);
    assert!(pic.is_some(), "probe failed");
    let Some(pic) = pic else {
        return;
    };
    let mut hidden_img = Block::new(Content::Image {
        picture: Arc::clone(&pic),
        cover: false,
        width: None,
        links: Vec::new(),
    });
    hidden_img.frame.hidden = true;
    let mut para = Block::text(Role::Paragraph, "Inline hidden");
    if let Content::Text(t) = &mut para.content {
        t.inlines.push(Inline {
            at: 6,
            picture: pic,
            width: 24.0,
            height: 24.0,
            rise: Rise::Baseline,
            link: None,
            hidden: true,
        });
    }
    let flow = Flow::new(
        Arc::new(vec![hidden_img, para]),
        &Typography::default(),
        Fonts::bundled(),
    );
    assert!(flow.pictures(0).is_empty(), "{:?}", flow.pictures(0));
}

#[test]
fn transformed_image_picture_rect_follows_css_transform() {
    let pic = colour_picture(120, 60);
    assert!(pic.is_some(), "probe failed");
    let Some(pic) = pic else {
        return;
    };
    let make = |shifted: bool| {
        let mut b = Block::new(Content::Image {
            picture: Arc::clone(&pic),
            cover: false,
            width: None,
            links: Vec::new(),
        });
        b.frame.look = Some(designed_look());
        if shifted {
            b.frame.extra_mut().transform = Some(Transform2d {
                translate_em: [4.0, 2.0],
                ..Transform2d::IDENTITY
            });
        }
        Flow::new(Arc::new(vec![b]), &Typography::default(), Fonts::bundled())
    };
    let base = make(false);
    let moved = make(true);
    let pair = base
        .pictures(0)
        .first()
        .copied()
        .zip(moved.pictures(0).first().copied());
    assert!(pair.is_some(), "missing picture rect");
    let Some((b_rect, m_rect)) = pair else {
        return;
    };
    let em = moved.blocks.first().map_or(0.0, |b| b.em);
    assert!(em > 0.0, "expected block em");
    assert!(
        ((m_rect[0] - b_rect[0]) - 4.0 * em).abs() < 1.0,
        "dx mismatch: base={b_rect:?} moved={m_rect:?}"
    );
    assert!(
        ((m_rect[1] - b_rect[1]) - 2.0 * em).abs() < 1.0,
        "dy mismatch: base={b_rect:?} moved={m_rect:?}"
    );
    let px = moved.render(0, 1.0, [0, 0, PAGE_WIDTH as u32, PAGE_HEIGHT as u32]);
    let (cx, cy) = (
        (m_rect[0] + m_rect[2] / 2.0) as usize,
        (m_rect[1] + m_rect[3] / 2.0) as usize,
    );
    let sample = px.as_ref().and_then(|p| {
        let i = (cy * p.width as usize + cx) * 4;
        p.rgba.get(i..i + 3).map(<[u8]>::to_vec)
    });
    assert!(
        sample.as_ref().is_some_and(|rgb| rgb != &[255, 255, 255]),
        "transformed rect should cover rendered pixels: {sample:?}"
    );
}

#[test]
fn empty_full_page_background_image_is_kept_unless_text_overlaps() {
    let pic = colour_picture(120, 120);
    assert!(pic.is_some(), "probe failed");
    let Some(pic) = pic else {
        return;
    };
    let big_box = Arc::new(Boxed {
        height: Some(36.0),
        backdrop: Some(Arc::new(Backdrop {
            picture: pic,
            size: BackdropSize::Cover,
            at: [0.5, 0.5],
            repeat: false,
            repeat_axis: None,
        })),
        ..Boxed::default()
    });
    let mut cover = Block::new(Content::Space(0.0));
    cover.frame.look = Some(designed_look());
    cover.frame.boxes.push(Arc::clone(&big_box));
    let empty = Flow::new(
        Arc::new(vec![cover]),
        &Typography::default(),
        Fonts::bundled(),
    );
    assert!(
        !empty.pictures(0).is_empty(),
        "empty full-page background-image cover should be preserved"
    );

    let mut prose = Block::text(Role::Paragraph, "Prose over full-page wallpaper.");
    prose.frame.look = Some(designed_look());
    prose.frame.boxes.push(big_box);
    let with_text = Flow::new(
        Arc::new(vec![prose]),
        &Typography::default(),
        Fonts::bundled(),
    );
    assert!(
        with_text.pictures(0).is_empty(),
        "full-page background-image behind prose should stay themed as paper"
    );
}
