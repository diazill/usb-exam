use seb_config::{seal, Envelope, ExamConfig, Sealed, SebError, UrlFilterAction};

const PLIST: &[u8] = include_bytes!("fixtures/contoh.plist");

#[test]
fn opens_every_supported_envelope() {
    for (envelope, password) in [
        (Envelope::Plain, None),
        (Envelope::Password, Some("masuk-contoh")),
        (Envelope::PasswordConfigureClient, Some("masuk-contoh")),
    ] {
        let file = seal(PLIST, envelope, password).unwrap();
        let sealed = Sealed::parse(&file).unwrap();
        assert_eq!(sealed.envelope(), envelope);
        assert_eq!(sealed.envelope().needs_password(), password.is_some());
        let exam = ExamConfig::open(&sealed, password).unwrap();
        assert_eq!(exam.settings.start_url, "https://siakad.contoh.ac.id");
    }
}

#[test]
fn plain_xml_without_gzip_is_accepted() {
    let exam = ExamConfig::from_bytes(PLIST, None).unwrap();
    assert_eq!(exam.settings.start_url, "https://siakad.contoh.ac.id");
}

#[test]
fn wrong_or_missing_password() {
    let file = seal(PLIST, Envelope::PasswordConfigureClient, Some("benar")).unwrap();
    assert!(matches!(
        ExamConfig::from_bytes(&file, Some("salah")),
        Err(SebError::WrongPassword)
    ));
    assert!(matches!(
        ExamConfig::from_bytes(&file, None),
        Err(SebError::PasswordRequired)
    ));
}

#[test]
fn pwcc_uses_hashed_password_not_raw() {
    // Config pwcc dienkripsi dengan SHA-256 hex dari password. Isi terenkripsinya
    // harus terbuka dengan hash, dan TIDAK terbuka dengan password mentah.
    use std::io::Read;
    let file = seal(PLIST, Envelope::PasswordConfigureClient, Some("masuk")).unwrap();
    let mut inner = Vec::new();
    flate2::read::GzDecoder::new(&file[..])
        .read_to_end(&mut inner)
        .unwrap();
    assert_eq!(&inner[..4], b"pwcc");
    let encrypted = &inner[4..];

    assert!(matches!(
        seb_config::rncryptor::decrypt(encrypted, b"masuk"),
        Err(SebError::WrongPassword)
    ));
    let hashed = seb_config::sha256_hex(b"masuk");
    assert!(seb_config::rncryptor::decrypt(encrypted, hashed.as_bytes()).is_ok());
}

#[test]
fn garbage_is_rejected() {
    assert!(matches!(
        Sealed::parse(b"bukan config"),
        Err(SebError::Corrupt)
    ));
    assert!(matches!(
        Sealed::parse(&[0x1f, 0x8b, 0, 0]),
        Err(SebError::Corrupt)
    ));
}

#[test]
fn unknown_prefix_is_rejected() {
    let mut fake = Vec::new();
    {
        use std::io::Write;
        let mut enc = flate2::write::GzEncoder::new(&mut fake, flate2::Compression::default());
        enc.write_all(b"abcdxxxxxxxx").unwrap();
        enc.finish().unwrap();
    }
    assert!(matches!(Sealed::parse(&fake), Err(SebError::UnknownPrefix(p)) if &p == b"abcd"));
}

#[test]
fn settings_are_read_correctly() {
    let s = ExamConfig::from_bytes(PLIST, None).unwrap().settings;

    assert!(s.url_filter_enabled);
    assert_eq!(s.url_filter_rules.len(), 3);
    assert_eq!(s.url_filter_rules[0].action, UrlFilterAction::Allow);
    assert!(s.url_filter_rules[1].regex);
    assert!(!s.url_filter_rules[2].active);

    assert!(s.allow_quit);
    assert_eq!(s.quit_url, None, "quitURL kosong dianggap tidak ada");
    assert!(s.verify_quit_password("keluar123"));
    assert!(!s.verify_quit_password("keluar124"));

    assert!(!s.keys.alt_tab);
    assert!(!s.keys.alt_f4);
    assert!(s.keys.right_mouse);
    assert!(s.keys.function_keys[4], "F5 diizinkan");
    assert!(
        !s.keys.function_keys[0],
        "F1 tidak ada di config → diblokir"
    );
    assert!(!s.keys.esc, "kunci tidak ada → nilai paling aman");

    assert!(!s.secure_attention.task_manager);
    assert!(!s.allow_screen_capture);
    assert_eq!(s.allowed_displays_max, 1);
    assert!(!s.allow_virtual_machine);
    assert!(!s.send_browser_exam_key);

    let names: Vec<_> = s
        .prohibited_processes
        .iter()
        .map(|p| p.executable.as_str())
        .collect();
    assert_eq!(names, ["AnyDesk.exe"], "hanya entri Windows yang aktif");
}

#[test]
fn start_url_must_be_https() {
    let xml = String::from_utf8_lossy(PLIST).replace("https://siakad", "http://siakad");
    assert!(matches!(
        ExamConfig::from_bytes(xml.as_bytes(), None),
        Err(SebError::InvalidSetting(_))
    ));
}

/// Tes dengan config ujian ASLI di folder `private/` (tidak ada di git).
/// Jalankan manual:
/// `USB_EXAM_REAL_SEB=path/ke/file.seb USB_EXAM_REAL_PASSWORD=... cargo test -p seb-config -- --ignored`
#[test]
#[ignore]
fn opens_real_exam_config() {
    let path = std::env::var("USB_EXAM_REAL_SEB").expect("set USB_EXAM_REAL_SEB");
    let password = std::env::var("USB_EXAM_REAL_PASSWORD").ok();
    let bytes = std::fs::read(path).unwrap();
    let exam = ExamConfig::from_bytes(&bytes, password.as_deref()).unwrap();
    assert!(exam.settings.start_url.starts_with("https://"));
    eprintln!("startURL = {}", exam.settings.start_url);
    eprintln!(
        "aplikasi terlarang (Windows) = {}",
        exam.settings.prohibited_processes.len()
    );
}
