//! 파일명 → Windows에서 유효한 NFC 이름 변환, 충돌 처리

use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
const SKIP_FILES: &[&str] = &[".DS_Store", ".localized", "Icon\r", ".apdisk"];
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
        SKIP_FILES.contains(&name) || name.starts_with("._")
    }
}

/// 폴더별로 이미 쓴 이름을 기억해 Windows 기준(대소문자 무시) 충돌을 피한다.
#[derive(Default)]
pub struct NameTable {
    used: HashMap<String, HashSet<String>>,
}

impl NameTable {
    pub fn claim(&mut self, parent: &str, name: &str, is_dir: bool) -> String {
        let used = self.used.entry(parent.to_owned()).or_default();
        let key = |s: &str| s.to_lowercase();
        let mut cand = name.to_owned();
        if used.contains(&key(&cand)) {
            let (base, ext) = match (is_dir, name.rfind('.')) {
                (false, Some(i)) if i > 0 => (&name[..i], &name[i..]),
                _ => (name, ""),
            };
            let mut n = 2;
            loop {
                cand = format!("{base} ({n}){ext}");
                if !used.contains(&key(&cand)) {
                    break;
                }
                n += 1;
            }
        }
        used.insert(key(&cand));
        cand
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
        assert_eq!(t.claim("", "A.txt", false), "A.txt");
        assert_eq!(t.claim("", "a.txt", false), "a (2).txt");
        assert_eq!(t.claim("", "a.TXT", false), "a (3).TXT");
        assert_eq!(t.claim("x", "a.txt", false), "a.txt");
        assert_eq!(t.claim("", "dir.v1", true), "dir.v1");
        assert_eq!(t.claim("", "DIR.v1", true), "DIR.v1 (2)");
    }

    #[test]
    fn skip_rules() {
        assert!(should_skip(".DS_Store", false));
        assert!(should_skip("._문서.hwp", false));
        assert!(should_skip("__MACOSX", true));
        assert!(!should_skip(".gitignore", false));
    }
}
