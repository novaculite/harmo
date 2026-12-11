//! 시스템 언어 감지와 Finder 메뉴 이름 / 알림 문구 번역

use std::process::Command;

/// (lproj 이름, 빠른 동작 메뉴 이름)
pub const MENU_NAMES: &[(&str, &str)] = &[
    ("en", "Windows-Compatible Zip"),
    ("ko", "Windows 호환 압축"),
    ("ja", "Windows互換で圧縮"),
    ("zh-Hans", "Windows 兼容压缩"),
    ("zh-Hant", "Windows 相容壓縮"),
    ("de", "Windows-kompatibel komprimieren"),
    ("fr", "Compresser pour Windows"),
    ("es", "Comprimir para Windows"),
    ("it", "Comprimi per Windows"),
    ("pt", "Comprimir para Windows"),
    ("ru", "Сжать для Windows"),
];

/// macOS 언어 설정(AppleLanguages 첫 항목) → lproj 이름. 실패하면 LANG, 그래도 없으면 en.
pub fn system_lang() -> &'static str {
    let raw = apple_language().or_else(|| std::env::var("LANG").ok()).unwrap_or_default();
    normalize(&raw)
}

fn apple_language() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let out = Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    // 출력 예: (\n    "ko-KR",\n    "en-US"\n)
    s.split(['"', '\n', ',', '('])
        .map(str::trim)
        .find(|t| !t.is_empty() && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        .map(str::to_owned)
}

pub fn normalize(tag: &str) -> &'static str {
    let t = tag.replace('_', "-");
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("zh") {
        let trad = lower.contains("hant") || lower.contains("-tw") || lower.contains("-hk") || lower.contains("-mo");
        return if trad { "zh-Hant" } else { "zh-Hans" };
    }
    let primary = lower.split(['-', '.']).next().unwrap_or("");
    MENU_NAMES.iter().map(|(l, _)| *l).find(|l| *l == primary).unwrap_or("en")
}

pub fn menu_name(lang: &str) -> &'static str {
    MENU_NAMES.iter().find(|(l, _)| *l == lang).map(|(_, n)| *n).unwrap_or(MENU_NAMES[0].1)
}

/// 여러 항목을 묶을 때 ZIP 기본 이름 (Finder 기본 압축의 "Archive.zip"에 대응)
pub fn archive_name(lang: &str) -> &'static str {
    match lang {
        "ko" => "보관",
        "ja" => "アーカイブ",
        "zh-Hans" => "归档",
        "zh-Hant" => "封存",
        "de" => "Archiv",
        "es" => "Archivo",
        "it" => "Archivio",
        "pt" => "Arquivo",
        "ru" => "Архив",
        _ => "Archive",
    }
}

/// 명령행 출력 문구 (한국어 / 그 외는 영어)
pub struct Cli {
    pub need_path: &'static str,
    pub need_value: &'static str,
    pub bad_value: &'static str,
    pub unknown_option: &'static str,
    pub no_input: &'static str,
    pub renamed_header: &'static str,
}

pub fn cli() -> Cli {
    if system_lang() == "ko" {
        Cli {
            need_path: "-o 뒤에 경로가 필요합니다",
            need_value: "옵션 뒤에 값이 필요합니다",
            bad_value: "잘못된 값",
            unknown_option: "알 수 없는 옵션",
            no_input: "압축할 파일이나 폴더를 지정하세요 (harmo --help)",
            renamed_header: "이름 변경:",
        }
    } else {
        Cli {
            need_path: "-o requires a path",
            need_value: "option requires a value",
            bad_value: "invalid value",
            unknown_option: "unknown option",
            no_input: "specify files or folders to zip (harmo --help)",
            renamed_header: "Renamed:",
        }
    }
}

/// 경고 목록을 사람이 읽을 문장으로. max_items개까지만 나열하고 나머지는 개수로.
pub fn warnings_text(warns: &[crate::archive::Warn], max_items: usize) -> String {
    use crate::archive::Warn;
    let ko = system_lang() == "ko";
    let mut long = vec![];
    let mut cut = vec![];
    let mut enc = vec![];
    for w in warns {
        match w {
            Warn::LongPath { path, len } => {
                long.push(if ko { format!("{path}  ({len}자)") } else { format!("{path}  ({len} chars)") })
            }
            Warn::Truncated { from, to } => cut.push(format!("{from}  →  {to}")),
            Warn::Unencodable { from, to } => enc.push(format!("{from}  →  {to}")),
        }
    }
    let sections: [(&str, &Vec<String>); 3] = if ko {
        [
            ("Windows에서 경로가 너무 길어 압축을 풀지 못할 수 있는 항목", &long),
            ("Windows 이름 길이 제한(255자)에 맞춰 줄인 이름", &cut),
            ("CP949로 표현할 수 없어 '_'로 바꾼 이름", &enc),
        ]
    } else {
        [
            ("Paths that may be too long to extract on Windows", &long),
            ("Names shortened to Windows' 255-character limit", &cut),
            ("Characters not available in CP949, replaced with '_'", &enc),
        ]
    };
    let mut out = vec![];
    for (title, items) in sections {
        if items.is_empty() {
            continue;
        }
        let mut block = format!("{title} ({}):", items.len());
        for it in items.iter().take(max_items) {
            block.push_str(&format!("\n  {it}"));
        }
        if items.len() > max_items {
            let more = items.len() - max_items;
            block.push_str(&if ko { format!("\n  …외 {more}개") } else { format!("\n  …and {more} more") });
        }
        out.push(block);
    }
    out.join("\n\n")
}

/// 알림 문구 (한국어 / 그 외는 영어)
pub struct Msgs {
    pub files: &'static str,
    pub renamed: &'static str,
    pub failed: &'static str,
}

pub fn msgs(lang: &str) -> Msgs {
    if lang == "ko" {
        Msgs { files: "파일 {n}개", renamed: "이름 {n}개 변경(Windows 금지 문자 등)", failed: "압축 실패" }
    } else {
        Msgs { files: "{n} files", renamed: "{n} names changed for Windows", failed: "Compression failed" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_tags() {
        assert_eq!(normalize("ko-KR"), "ko");
        assert_eq!(normalize("ko_KR.UTF-8"), "ko");
        assert_eq!(normalize("zh-Hans-CN"), "zh-Hans");
        assert_eq!(normalize("zh-Hant-TW"), "zh-Hant");
        assert_eq!(normalize("zh-HK"), "zh-Hant");
        assert_eq!(normalize("pt-BR"), "pt");
        assert_eq!(normalize("sv-SE"), "en");
        assert_eq!(normalize(""), "en");
        assert_eq!(menu_name("ko"), "Windows 호환 압축");
        assert_eq!(menu_name("xx"), "Windows-Compatible Zip");
        assert_eq!(archive_name("ko"), "보관");
        assert_eq!(archive_name("fr"), "Archive");
    }
}
