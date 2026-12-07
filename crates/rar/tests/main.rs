mod common;

use std::io::Cursor;

use mareader_rar::{Archive, Error, Limits, Method, Version, sample, sniff, sniff_reader};

fn verify_quadratic_pattern(bytes: &[u8], magic: i32) {
    assert_eq!(bytes.len() % 4, 0);
    for (i, &chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let k = (i as i32) + 1;
        let val = (k * k - 3 * k + (1 + magic)).max(0) as u32;
        let actual = u32::from_le_bytes(chunk);
        assert_eq!(actual, val, "mismatch at word {i}");
    }
}

#[test]
fn sample_rar5_stored_round_trips_and_probes_prefix() {
    let raw = sample::rar5_stored(&[
        ("cover.png", b"\x89PNG\r\n\x1a\npayload-one"),
        ("sub/page2.jpg", b"\xFF\xD8\xFF\xE0payload-two"),
    ]);
    assert_eq!(sniff(&raw), Some(Version::Rar5));
    let mut cur = Cursor::new(raw);
    assert_eq!(sniff_reader(&mut cur), Some(Version::Rar5));

    let mut arch = Archive::new(cur).unwrap();
    assert_eq!(arch.version(), Version::Rar5);
    assert!(!arch.is_solid());
    assert_eq!(arch.entries().len(), 2);
    assert_eq!(arch.entries()[0].name, "cover.png");
    assert_eq!(arch.entries()[0].method, Method::Store);
    assert_eq!(arch.entries()[1].name, "sub/page2.jpg");

    assert_eq!(arch.read_entry_prefix(0, 4).unwrap(), b"\x89PNG");
    assert_eq!(arch.read_entry(0).unwrap(), b"\x89PNG\r\n\x1a\npayload-one");
    assert_eq!(arch.read_entry(1).unwrap(), b"\xFF\xD8\xFF\xE0payload-two");
    arch.rest();
    assert_eq!(arch.read_entry(0).unwrap(), b"\x89PNG\r\n\x1a\npayload-one");
    let inner = arch.into_inner();
    assert!(!inner.into_inner().is_empty());
}

#[test]
fn sfx_stub_detection_supports_pe_and_elf_prefixes() {
    let payload = sample::rar5_stored(&[("hello.txt", b"sfx-ok")]);
    let mut pe = vec![b'M', b'Z'];
    pe.resize(512, 0x90);
    pe.extend_from_slice(&payload);
    assert_eq!(sniff(&pe), Some(Version::Rar5));
    let mut arch = Archive::new(Cursor::new(pe)).unwrap();
    assert_eq!(arch.read_entry(0).unwrap(), b"sfx-ok");

    let mut elf = vec![0x7F, b'E', b'L', b'F'];
    elf.resize(1024, 0);
    elf.extend_from_slice(common::RAR4_BASIC);
    assert_eq!(sniff(&elf), Some(Version::Rar4));
    let mut arch4 = Archive::new(Cursor::new(elf)).unwrap();
    assert_eq!(arch4.version(), Version::Rar4);
    assert_eq!(arch4.read_entry(0).unwrap(), b"test text document\r\n");
}

#[test]
fn rar5_stored_compressed_blake2_and_fileattr_vectors() {
    let mut stored = Archive::new(Cursor::new(common::RAR5_STORED)).unwrap();
    assert_eq!(stored.entries().len(), 1);
    assert_eq!(stored.entries()[0].name, "helloworld.txt");
    assert_eq!(
        stored.read_entry(0).unwrap(),
        b"hello libarchive test suite!\n"
    );

    let mut comp = Archive::new(Cursor::new(common::RAR5_COMPRESSED)).unwrap();
    assert_eq!(comp.entries()[0].name, "test.bin");
    let data = comp.read_entry(0).unwrap();
    assert_eq!(data.len(), 1200);
    verify_quadratic_pattern(&data, 0);

    let mut blake = Archive::new(Cursor::new(common::RAR5_BLAKE2)).unwrap();
    let poem = blake.read_entry(0).unwrap();
    assert_eq!(poem.len(), 814);
    assert_eq!(crc32fast::hash(&poem), 0x7E5E_C49E);

    let mut attr = Archive::new(Cursor::new(common::RAR5_FILEATTR)).unwrap();
    assert_eq!(attr.entries()[0].name, "readonly.txt");
    assert_eq!(attr.entries()[1].name, "hidden.txt");
    let _ = attr.read_entry(0).unwrap();
    let _ = attr.read_entry(1).unwrap();
}

#[test]
fn rar5_solid_multi_file_supports_random_and_reverse_access() {
    let mut arch = Archive::new(Cursor::new(common::RAR5_MULTI_SOLID)).unwrap();
    assert!(arch.is_solid());
    assert!(arch.entries().len() >= 3);

    // Jump straight to member 2, then reverse to 0, then forward to 1.
    let b2 = arch.read_entry(2).unwrap();
    assert_eq!(b2.len(), 4096);
    verify_quadratic_pattern(&b2, 3);

    let b0 = arch.read_entry(0).unwrap();
    assert_eq!(b0.len(), 4096);
    verify_quadratic_pattern(&b0, 1);

    let b1 = arch.read_entry(1).unwrap();
    assert_eq!(b1.len(), 4096);
    verify_quadratic_pattern(&b1, 2);
}

#[test]
fn rar5_e8_filter_reconstructs_call_targets() {
    let mut arch = Archive::new(Cursor::new(common::RAR5_FILTER_E8)).unwrap();
    let out = arch.read_entry(0).unwrap();
    let mut expected = Vec::with_capacity(1506);
    for i in 0..50u32 {
        expected.extend_from_slice(&[0u8; 20]);
        expected.push(0xE8);
        expected.extend_from_slice(&(0x100u32 + i).to_le_bytes());
    }
    expected.extend_from_slice(&[0x90u8; 256]);
    assert_eq!(out, expected);
}

#[test]
fn rar5_malformed_solid_window_fuzz_vector_never_panics() {
    if let Ok(mut arch) = Archive::new(Cursor::new(common::RAR5_FUZZ_SOLID_WIN)) {
        for idx in 0..arch.entries().len() {
            let _ = arch.read_entry(idx);
        }
    }
}

#[test]
fn rar4_basic_lowdist_reset_and_unicode_filenames() {
    let mut basic = Archive::new(Cursor::new(common::RAR4_BASIC)).unwrap();
    assert_eq!(basic.version(), Version::Rar4);
    assert_eq!(basic.entries().len(), 5);
    assert_eq!(basic.entries()[0].name, "test.txt");
    assert_eq!(basic.read_entry(0).unwrap(), b"test text document\r\n");
    assert!(basic.entries()[1].is_symlink);
    assert_eq!(basic.entries()[2].name, "testdir/test.txt");
    assert_eq!(basic.read_entry(2).unwrap(), b"test text document\r\n");
    assert!(basic.entries()[3].is_dir);
    assert!(basic.entries()[4].is_dir);

    let mut low = Archive::new(Cursor::new(common::RAR4_LOWDIST_RESET)).unwrap();
    let out = low.read_entry(0).unwrap();
    assert_eq!(out.len(), 64);
    assert_eq!(crc32fast::hash(&out), 0x6FF8_38DC);

    let mut uni = Archive::new(Cursor::new(common::RAR4_UNICODE)).unwrap();
    assert_eq!(
        uni.entries()[0].name,
        "表だよ/新しいフォルダ/新規テキスト ドキュメント.txt"
    );
    assert_eq!(
        uni.entries()[1].name,
        "表だよ/漢字長いファイル名long-filename-in-漢字.txt"
    );
    assert_eq!(uni.read_entry(1).unwrap(), b"kanji");
}

#[test]
fn rar4_ppmd_and_standard_vm_filters_verify_crc() {
    let mut ppmd = Archive::new(Cursor::new(common::RAR4_PPMD_NOTES)).unwrap();
    let notes = ppmd.read_entry(0).unwrap();
    assert_eq!(notes.len(), 20001);
    assert_eq!(crc32fast::hash(&notes), 0x0E1A_EC07);

    let mut bmp_arch = Archive::new(Cursor::new(common::RAR4_FILTER_DELTA_BMP)).unwrap();
    let bmp = bmp_arch.read_entry(0).unwrap();
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(crc32fast::hash(&bmp), 0x2347_E5ED);

    let mut wav_arch = Archive::new(Cursor::new(common::RAR4_FILTER_DELTA_WAV)).unwrap();
    let wav = wav_arch.read_entry(0).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(crc32fast::hash(&wav), 0x0E8F_2810);

    let mut d12_arch = Archive::new(Cursor::new(common::RAR4_FILTER_DELTA12)).unwrap();
    let calls = d12_arch.read_entry(0).unwrap();
    assert_eq!(calls.len(), 6146);
    assert_eq!(crc32fast::hash(&calls), 0x6C08_D7DF);
}

#[test]
fn rar4_solid_six_member_group_handles_random_access_and_rest() {
    let mut arch = Archive::new(Cursor::new(common::RAR4_SOLID_GROUP)).unwrap();
    assert!(arch.is_solid());
    assert_eq!(arch.entries().len(), 6);

    // Jump straight to member 3 (JPEG), then 5, then 0, then 2 (BMP).
    let jpg = arch.read_entry(3).unwrap();
    assert_eq!(&jpg[..2], b"\xFF\xD8");
    assert_eq!(crc32fast::hash(&jpg), 0x8420_E285);

    let wav = arch.read_entry(5).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(crc32fast::hash(&wav), 0x0E8F_2810);

    arch.rest();
    let calls = arch.read_entry(0).unwrap();
    assert_eq!(crc32fast::hash(&calls), 0x6C08_D7DF);

    let bmp = arch.read_entry(2).unwrap();
    assert_eq!(&bmp[..2], b"BM");
    assert_eq!(crc32fast::hash(&bmp), 0x2347_E5ED);
}

#[test]
fn encrypted_headers_and_entries_report_encrypted_error() {
    assert!(matches!(
        Archive::new(Cursor::new(common::RAR4_ENC_HEADER)),
        Err(Error::Encrypted)
    ));

    let mut data_enc = Archive::new(Cursor::new(common::RAR4_ENC_DATA)).unwrap();
    assert!(data_enc.entries()[0].is_encrypted);
    assert_eq!(data_enc.read_entry(0), Err(Error::Encrypted));
    assert_eq!(data_enc.read_entry_prefix(0, 16), Err(Error::Encrypted));
}

#[test]
fn limits_crc_mismatch_and_invalid_inputs_fail_closed() {
    assert_eq!(sniff(b"PK\x03\x04not-a-rar"), None);
    assert!(matches!(
        Archive::new(Cursor::new(&b"not-a-rar"[..])),
        Err(Error::Invalid)
    ));

    let raw = sample::rar5_stored(&[("a.bin", b"0123456789"), ("b.bin", b"abcdef")]);
    assert!(matches!(
        Archive::with_limits(
            Cursor::new(&raw),
            Limits {
                max_entries: 1,
                ..Limits::default()
            }
        ),
        Err(Error::TooLarge)
    ));

    let mut capped = Archive::with_limits(
        Cursor::new(&raw),
        Limits {
            max_entry_bytes: 5,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(capped.read_entry(0), Err(Error::TooLarge));

    // Flip the final payload byte to trigger CRC-32 mismatch.
    let mut corrupted = sample::rar5_stored(&[("only.txt", b"immutable payload")]);
    let last = corrupted.len() - 14;
    corrupted[last] ^= 0xFF;
    let mut bad_crc = Archive::new(Cursor::new(corrupted)).unwrap();
    assert_eq!(bad_crc.read_entry(0), Err(Error::CrcMismatch));
}
