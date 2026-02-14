use exif::{In, Tag};
use std::io::Cursor;

pub fn extract_exif_datetime(data: &[u8]) -> Option<String> {
    let mut cursor = Cursor::new(data);
    let exif = exif::Reader::new().read_from_container(&mut cursor).ok()?;

    // 優先順位に従って検索
    [Tag::DateTimeOriginal, Tag::DateTime, Tag::DateTimeDigitized]
        .iter()
        .find_map(|&tag| {
            let field = exif.get_field(tag, In::PRIMARY)?;
            format_exif_datetime(field)
        })
}

fn format_exif_datetime(field: &exif::Field) -> Option<String> {
    // Value::Ascii(Vec<Vec<u8>>) から最初のバイト列を取り出す
    if let exif::Value::Ascii(ref vec) = field.value {
        if let Some(first_vec) = vec.get(0) {
            let s = std::str::from_utf8(first_vec).ok()?;
            return parse_exif_datetime_str(s);
        }
    }
    None
}

fn parse_exif_datetime_str(s: &str) -> Option<String> {
    // Exif規格のDateTime形式: "YYYY:MM:DD HH:MM:SS" (19文字以上)
    if s.len() < 19 {
        return None;
    }

    let bytes = s.as_bytes();
    if bytes.get(4) != Some(&b':')
        || bytes.get(7) != Some(&b':')
        || bytes.get(10) != Some(&b' ')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }

    let year = &s[0..4];
    let month = &s[5..7];
    let day = &s[8..10];
    let hour = &s[11..13];
    let min = &s[14..16];
    let sec = &s[17..19];

    if !year.chars().all(|c| c.is_ascii_digit())
        || !month.chars().all(|c| c.is_ascii_digit())
        || !day.chars().all(|c| c.is_ascii_digit())
        || !hour.chars().all(|c| c.is_ascii_digit())
        || !min.chars().all(|c| c.is_ascii_digit())
        || !sec.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }

    Some(format!("{year}{month}{day}_{hour}{min}{sec}"))
}

pub fn unique_filename_with_ext(dir: &str, base: &str, ext: &str) -> String {
    let mut candidate = format!("{}/{}.{}", dir, base, ext);
    if !std::path::Path::new(&candidate).exists() {
        return candidate;
    }

    for i in 1..=999 {
        candidate = format!("{}/{}_{:03}.{}", dir, base, i, ext);
        if !std::path::Path::new(&candidate).exists() {
            return candidate;
        }
    }

    format!("{}/{}_overflow.{}", dir, base, ext)
}

pub fn unique_filename(dir: &str, base: &str) -> String {
    unique_filename_with_ext(dir, base, "jpg")
}

#[cfg(test)]
mod tests {
    use super::{parse_exif_datetime_str, unique_filename, unique_filename_with_ext};

    #[test]
    fn parse_exif_datetime_str_valid() {
        let s = "2024:02:14 10:15:30";
        assert_eq!(
            parse_exif_datetime_str(s),
            Some("20240214_101530".to_string())
        );
    }

    #[test]
    fn parse_exif_datetime_str_invalid() {
        let s = "2024/02/14 10:15:30";
        assert_eq!(parse_exif_datetime_str(s), None);
    }

    #[test]
    fn unique_filename_adds_suffix_on_collision() {
        let base_dir = std::env::temp_dir().join(format!(
            "repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&base_dir).unwrap();

        let base = "20240214_101530";
        let first = base_dir.join(format!("{base}.jpg"));
        std::fs::write(&first, b"x").unwrap();

        let generated = unique_filename(base_dir.to_str().unwrap(), base);
        assert!(generated.ends_with("20240214_101530_001.jpg"));

        let _ = std::fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn unique_filename_with_ext_uses_extension() {
        let base_dir = std::env::temp_dir().join(format!(
            "repair_test_ext_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&base_dir).unwrap();

        let generated = unique_filename_with_ext(base_dir.to_str().unwrap(), "name", "mov");
        assert!(generated.ends_with("name.mov"));

        let _ = std::fs::remove_dir_all(&base_dir);
    }
}
