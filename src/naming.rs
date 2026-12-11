//! 파일명 → Windows에서 유효한 NFC 이름 변환, 충돌 처리

use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
const SKIP_FILES: &[&str] = &[".DS_Store", ".localized", "Icon\r", ".apdisk"];
/// Windows/Office가 만드는 임시·캐시 파일 (대소문자 무시)
const SKIP_FILES_CI: &[&str] = &["thumbs.db", "desktop.ini", "ehthumbs.db"];

/// Windows(NTFS) 파일 이름 한 개의 최대 길이 (UTF-16 코드 단위)
pub const MAX_NAME_UTF16: usize = 255;
const SKIP_DIRS: &[&str] = &[
    "__MACOSX", ".Spotlight-V100", ".Trashes", ".fseventsd", ".TemporaryItems",
    ".DocumentRevisions-V100",
];

pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// 경로 한 조각을 Windows에서 쓸 수 있는 NFC 이름으로 바꾼다.
pub fn win_part(name: &str) -> String {
    let mut s: String = nfc(name)
        .chars()
        .map(|c| if FORBIDDEN.contains(&c) || (c as u32) < 32 { '_' } else { c })
        .collect();
    while s.ends_with(' ') || s.ends_with('.') {
        s.pop();
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        s.insert(0, '_');
    }
    if s.is_empty() { "_".into() } else { s }
}

pub fn should_skip(name: &str, is_dir: bool) -> bool {
    if is_dir {
        SKIP_DIRS.contains(&name)
    } else {
        SKIP_FILES.contains(&name)
            || name.starts_with("._")
            || name.starts_with("~$") // Office 잠금 파일
            || (name.starts_with(".~lock.") && name.ends_with('#')) // LibreOffice 잠금 파일
            || SKIP_FILES_CI.contains(&name.to_lowercase().as_str())
    }
}

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// CP949로 표현할 수 없는 문자를 '_'로 바꾼다. (바뀐 이름, 바뀐 것이 있는지)
pub fn cp949_safe(s: &str) -> (String, bool) {
    let mut changed = false;
    let out = s
        .chars()
        .map(|c| {
            let mut buf = [0u8; 4];
            let (_, _, bad) = encoding_rs::EUC_KR.encode(c.encode_utf8(&mut buf));
            if bad {
                changed = true;
                '_'
            } else {
                c
            }
        })
        .collect();
    (out, changed)
}

/// CP949 바이트로 변환 (cp949_safe를 거친 이름만 넘길 것)
pub fn to_cp949(s: &str) -> Vec<u8> {
    encoding_rs::EUC_KR.encode(s).0.into_owned()
}

/// base + suffix + ext가 limit(UTF-16)를 넘지 않도록 base 끝을 문자 단위로 자른다.
fn fit(base: &str, suffix: &str, ext: &str, limit: usize) -> (String, bool) {
    let fixed = utf16_len(suffix) + utf16_len(ext);
    let mut b = base.to_owned();
    let mut cut = false;
    while !b.is_empty() && utf16_len(&b) + fixed > limit {
        b.pop();
        cut = true;
    }
    if cut {
        // 자른 끝이 공백·마침표면 Windows에서 문제가 되므로 정리
        while b.ends_with(' ') || b.ends_with('.') {
            b.pop();
        }
        if b.is_empty() {
            b.push('_');
        }
    }
    (format!("{b}{suffix}{ext}"), cut)
}

/// 폴더별로 이미 쓴 이름을 기억해 Windows 기준(대소문자 무시) 충돌을 피한다.
#[derive(Default)]
pub struct NameTable {
    used: HashMap<String, HashSet<String>>,
}

impl NameTable {
    /// 같은 폴더 안에서 고유한 최종 이름을 정한다. (이름, 길이 때문에 잘렸는지)
    /// 길이 맞추기를 충돌 검사 안에서 하므로, 잘라서 생긴 중복도 번호로 구분된다.
    pub fn claim(&mut self, parent: &str, name: &str, is_dir: bool) -> (String, bool) {
        let used = self.used.entry(parent.to_owned()).or_default();
        let key = |s: &str| s.to_lowercase();
        let (base, ext) = match (is_dir, name.rfind('.')) {
            // 확장자는 짧을 때만 보존 (아주 긴 '.' 뒤 부분은 확장자로 보지 않음)
            (false, Some(i)) if i > 0 && utf16_len(&name[i..]) <= 16 => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        let mut n = 1;
        loop {
            let suffix = if n == 1 { String::new() } else { format!(" ({n})") };
            let (cand, cut) = fit(base, &suffix, ext, MAX_NAME_UTF16);
            if !used.contains(&key(&cand)) {
                used.insert(key(&cand));
                return (cand, cut);
            }
            n += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfd_to_nfc() {
        let nfd = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}"; // 한글 (NFD)
        assert_eq!(win_part(nfd), "한글");
        assert_eq!(win_part(nfd).chars().count(), 2);
    }

    #[test]
    fn forbidden_and_trailing() {
        assert_eq!(win_part("a:b?c*.txt"), "a_b_c_.txt");
        assert_eq!(win_part("보고서. "), "보고서");
        assert_eq!(win_part("..."), "_");
    }

    #[test]
    fn reserved() {
        assert_eq!(win_part("con.txt"), "_con.txt");
        assert_eq!(win_part("COM1"), "_COM1");
        assert_eq!(win_part("console.txt"), "console.txt");
    }

    #[test]
    fn collisions() {
        let mut t = NameTable::default();
        let mut c = |p: &str, n: &str, d: bool| t.claim(p, n, d).0;
        assert_eq!(c("", "A.txt", false), "A.txt");
        assert_eq!(c("", "a.txt", false), "a (2).txt");
        assert_eq!(c("", "a.TXT", false), "a (3).TXT");
        assert_eq!(c("x", "a.txt", false), "a.txt");
        assert_eq!(c("", "dir.v1", true), "dir.v1");
        assert_eq!(c("", "DIR.v1", true), "DIR.v1 (2)");
    }

    #[test]
    fn skip_rules() {
        assert!(should_skip(".DS_Store", false));
        assert!(should_skip("._문서.hwp", false));
        assert!(should_skip("__MACOSX", true));
        assert!(!should_skip(".gitignore", false));
        assert!(should_skip("~$보고서.docx", false));
        assert!(should_skip("Thumbs.db", false));
        assert!(should_skip("Desktop.ini", false));
        assert!(should_skip(".~lock.a.odt#", false));
        assert!(!should_skip("~backup.txt", false));
    }

    #[test]
    fn truncate_without_duplicates() {
        let mut t = NameTable::default();
        let a = format!("{}가나.hwp", "가".repeat(260));
        let b = format!("{}가다.hwp", "가".repeat(260));
        let (ra, ca) = t.claim("", &a, false);
        let (rb, cb) = t.claim("", &b, false);
        assert!(ca && cb);
        assert_ne!(ra, rb);
        assert!(utf16_len(&ra) <= 255 && utf16_len(&rb) <= 255);
        assert!(ra.ends_with(".hwp") && rb.ends_with(" (2).hwp"));
        // 짧은 이름은 그대로
        assert_eq!(t.claim("", "보고서.hwp", false), ("보고서.hwp".into(), false));
    }

    #[test]
    fn cp949() {
        assert_eq!(cp949_safe("보고서 2026.hwp"), ("보고서 2026.hwp".into(), false));
        let (s, changed) = cp949_safe("사진😀.jpg");
        assert!(changed);
        assert_eq!(s, "사진_.jpg");
        assert_eq!(to_cp949("가"), vec![0xB0, 0xA1]);
        // UHC 확장 한글 (EUC-KR 2350자 밖)
        assert_eq!(cp949_safe("똠방각하").1, false);
    }
}
