use super::*;

#[test]
fn woff_table_bytes_share_the_sfnt_budget() {
    assert_eq!(bounded_sum(0, MAX_SFNT), Some(MAX_SFNT));
    assert_eq!(bounded_sum(MAX_SFNT - 1, 2), None);
    assert_eq!(bounded_sum(usize::MAX, 1), None);
}

#[test]
fn packed_numbers_read_as_woff2_writes_them() {
    assert_eq!(Cursor::new(&[0x3F]).base128(), Some(63));
    let max = [0x8F, 0xFF, 0xFF, 0xFF, 0x7F];
    assert_eq!(Cursor::new(&max).base128(), Some(u32::MAX as usize));
    assert_eq!(Cursor::new(&[0x80, 0x3F]).base128(), None);
    assert_eq!(Cursor::new(&[0x90, 0x80, 0x80, 0x80, 0x00]).base128(), None);
    assert_eq!(Cursor::new(&[0xFF; 6]).base128(), None);
    for bytes in [&[254, 0][..], &[255, 253], &[253, 1, 250]] {
        assert_eq!(Cursor::new(bytes).u255(), Some(506));
    }
    assert_eq!(Cursor::new(&[252]).u255(), Some(252));
    assert_eq!(Cursor::new(&[253, 1]).u255(), None);
}

#[test]
fn point_moves_unpack_in_every_width() {
    let mv = |flag: u8, bytes: &[u8]| triplet(flag, &mut Cursor::new(bytes));
    assert_eq!(mv(1, &[5]), Some((0, 5)));
    assert_eq!(mv(0, &[5]), Some((0, -5)));
    assert_eq!(mv(11, &[7]), Some((7, 0)));
    // One byte, two nibbles, each one more than stored.
    assert_eq!(mv(23, &[0x12]), Some((2, 3)));
    assert_eq!(mv(84, &[1, 2]), Some((-2, -3)));
    assert_eq!(mv(123, &[0x12, 0x34, 0x56]), Some((0x123, 0x456)));
    assert_eq!(mv(127, &[1, 0, 2, 0]), Some((256, 512)));
    assert_eq!(mv(127, &[1, 0]), None);
}

#[test]
fn obfuscated_font_lists_are_read_from_the_container() {
    let xml = r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
        xmlns:enc="http://www.w3.org/2001/04/xmlenc#">
      <enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/>
        <enc:CipherData><enc:CipherReference URI="OEBPS/fonts/A%20B.otf"/></enc:CipherData>
      </enc:EncryptedData>
      <enc:EncryptedData><enc:EncryptionMethod Algorithm="http://ns.adobe.com/pdf/enc#RC"/>
        <enc:CipherData><enc:CipherReference URI="OEBPS/fonts/c.ttf"/></enc:CipherData>
      </enc:EncryptedData>
      <enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/>
        <enc:CipherData><enc:CipherReference URI="OEBPS/locked.xhtml"/></enc:CipherData>
      </enc:EncryptedData>
    </encryption>"#;
    let found = hidden(xml);
    assert_eq!(found.len(), 2);
    assert_eq!(found.get("/OEBPS/fonts/A B.otf"), Some(&Hidden::Idpf));
    assert_eq!(found.get("/OEBPS/fonts/c.ttf"), Some(&Hidden::Adobe));
    assert!(hidden("<broken").is_empty());
}

#[test]
fn hidden_fonts_come_back_with_the_right_key_only() {
    let mut font = vec![0u8, 1, 0, 0];
    font.extend((0..2000u32).map(|i| (i % 251) as u8));
    let id = " urn:uuid:12345678-9abc-def0-1234-56789abcdef0\n";
    let keys = Keys::new(["other", id].into_iter());
    assert_eq!(keys.adobe.len(), 1);
    let hide = |key: &[u8], span: usize| {
        let mut out = font.clone();
        for (b, k) in out.iter_mut().take(span).zip(key.iter().cycle()) {
            *b ^= k;
        }
        out
    };
    let idpf: [u8; 20] = Sha1::digest(id.trim().as_bytes()).into();
    let hidden = hide(&idpf, IDPF_SPAN);
    assert_eq!(reveal(&hidden, Hidden::Idpf, &keys).as_ref(), Some(&font));
    let uuid = uuid(id.trim()).unwrap_or_default();
    assert_eq!(uuid.first(), Some(&0x12));
    let hidden = hide(&uuid, ADOBE_SPAN);
    assert_eq!(reveal(&hidden, Hidden::Adobe, &keys).as_ref(), Some(&font));
    // The wrong scheme's keys find nothing.
    assert_eq!(reveal(&hidden, Hidden::Idpf, &keys), None);
}

#[test]
fn plain_fonts_pass_and_others_do_not() {
    assert_eq!(sfnt(b"OTTO1234".to_vec()), Some(b"OTTO1234".to_vec()));
    assert_eq!(sfnt(b"wOFFjunk".to_vec()), None);
    assert_eq!(sfnt(b"wOF2junk".to_vec()), None);
    assert_eq!(sfnt(b"GIF89a".to_vec()), None);
    assert_eq!(sfnt(Vec::new()), None);
}

/// A file from the fonts test book.
fn shipped(name: &str) -> Option<Vec<u8>> {
    let book = include_bytes!("../../tests/books/fonts.epub");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&book[..])).ok()?;
    let mut file = zip.by_name(&format!("OEBPS/fonts/{name}")).ok()?;
    let mut out = Vec::new();
    file.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Each glyph's outline, advance and side bearing, as skrifa reads them.
fn glyphs(font: &[u8]) -> Vec<(String, Option<f32>, Option<f32>)> {
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::{DrawSettings, pen::SvgPen};
    use skrifa::raw::TableProvider;
    use skrifa::{FontRef, GlyphId, MetadataProvider};
    let Ok(font) = FontRef::new(font) else {
        return Vec::new();
    };
    let count = font.maxp().map_or(0, |m| m.num_glyphs());
    let outlines = font.outline_glyphs();
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    (0..count)
        .map(|g| {
            let (id, mut pen) = (GlyphId::new(u32::from(g)), SvgPen::new());
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            let drawn = outlines.get(id).map(|o| o.draw(settings, &mut pen).is_ok());
            let (adv, lsb) = (metrics.advance_width(id), metrics.left_side_bearing(id));
            (format!("{drawn:?} {pen}"), adv, lsb)
        })
        .collect()
}

#[test]
fn packed_and_hidden_fonts_unpack_to_the_same_glyphs() {
    let ids = [
        "urn:isbn:9780000000002",
        "urn:uuid:5c0ffee0-1234-4abc-9def-0123456789ab",
    ];
    let keys = Keys::new(ids.into_iter());
    let open = |name: &str, how: Option<Hidden>| {
        let bytes = shipped(name)?;
        match how {
            Some(how) => reveal(&bytes, how, &keys),
            None => sfnt(bytes),
        }
    };
    let sans = open("hidden-sans.ttf", Some(Hidden::Idpf)).unwrap_or_default();
    let mono = open("hidden-mono.ttf", Some(Hidden::Adobe)).unwrap_or_default();
    let (sans, mono) = (glyphs(&sans), glyphs(&mono));
    // Composites, programs and overlap flags are among them.
    assert_eq!((sans.len(), mono.len()), (191, 245));
    assert!(
        sans.iter()
            .all(|g| g.1.is_some() && !g.0.starts_with("None"))
    );
    // Each font's glyph count and first differing glyph, all reported.
    let mut found = Vec::new();
    for (name, original) in [
        ("packed-sans.woff", &sans),
        ("packed-sans.woff2", &sans),
        ("packed-mono.woff2", &mono),
    ] {
        let unpacked = glyphs(&open(name, None).unwrap_or_default());
        let differs = unpacked
            .iter()
            .zip(original.iter())
            .position(|(a, b)| a != b);
        let first = differs.and_then(|g| Some((g, unpacked.get(g)?, original.get(g)?)));
        found.push((name, unpacked.len(), format!("{first:?}")));
    }
    let none = "None".to_owned();
    let expected = [
        ("packed-sans.woff", 191, none.clone()),
        ("packed-sans.woff2", 191, none.clone()),
        ("packed-mono.woff2", 245, none),
    ];
    assert_eq!(found, expected);
    // Hidden fonts read without their key are not fonts.
    assert_eq!(shipped("hidden-sans.ttf").and_then(sfnt), None);
}

#[test]
fn tables_assemble_sorted_with_checksums() {
    let font = assemble(
        0x0001_0000,
        vec![(*b"name", vec![1, 2, 3]), (*b"cmap", vec![0; 8])],
    );
    assert_eq!(font.get(4..6), Some(&[0, 2][..]));
    assert_eq!(font.get(12..16), Some(&b"cmap"[..]));
    assert_eq!(font.get(28..32), Some(&b"name"[..]));
    assert_eq!(checksum(&[1, 2, 3]), 0x0102_0300);
    assert_eq!(font.len(), 12 + 32 + 8 + 4);
}
