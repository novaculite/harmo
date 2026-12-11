//! harmo (ἁρμός, "이음매") — Windows 호환 ZIP 압축기
//!
//! macOS 파일명(NFD, 자모 분리)을 NFC로 정규화하고 ZIP 헤더에 UTF-8 플래그를
//! 넣어 Windows 탐색기/압축 프로그램에서 한글 파일명이 깨지지 않게 압축합니다.

mod i18n;
mod naming;
mod service;
mod archive;

use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_EN: &str = "\
harmo - zip files with Windows-compatible names (macOS NFD -> NFC)

Usage:
  harmo [options] <file or folder>...
  harmo --install-service      Register the Finder Quick Action (menu name follows system language)
  harmo --uninstall-service    Remove the Finder Quick Action only
  harmo --uninstall            Remove the Quick Action and the harmo executable

Options:
  -o, --output <path>   ZIP to create (default: <name>.zip next to the first item,
                        or Archive.zip (localized) for multiple items)
      --notify          Show completion and errors as macOS notifications
      --reveal          Select the created ZIP in Finder
  -0 ... -9             Compression level: 0 = store only, 6 = default, 9 = smallest
                        (already-compressed files such as JPG, MP4, ZIP, PDF are always stored)
      --encoding <enc>  File name encoding: utf-8 (default) or cp949 for old Windows tools
      --path-limit <n>  Warn about paths longer than n characters (default 200, 0 = off)
  -q, --quiet           Do not print renamed entries and warnings
  -h, --help            Show this help
  -V, --version         Show version

What it does:
  - Normalizes every path, and the ZIP file name, to Unicode NFC
  - Sets the UTF-8 flag (general purpose bit 11) for non-ASCII names
  - Replaces Windows-forbidden characters < > : \" / \\ | ? * and control characters with '_'
  - Strips trailing spaces and dots; prefixes reserved names (CON, NUL, COM1 ...) with '_'
  - Skips macOS-only files such as .DS_Store, ._* and __MACOSX,
    and lock/cache files such as ~$*.docx, Thumbs.db and desktop.ini
  - Shortens names longer than Windows' 255-character limit, keeping the extension
  - Numbers names that differ only in case, e.g. 'name (2).ext'
";

const HELP_KO: &str = "\
harmo - Windows 호환 ZIP 압축 (macOS NFD 파일명 -> NFC)

사용법:
  harmo [옵션] <파일 또는 폴더>...
  harmo --install-service      Finder 빠른 동작 등록 (메뉴 이름은 시스템 언어로)
  harmo --uninstall-service    빠른 동작만 제거
  harmo --uninstall            빠른 동작과 harmo 실행 파일 제거

옵션:
  -o, --output <경로>   만들 ZIP 경로 (기본: 첫 항목 옆에 <이름>.zip, 여러 개면 보관.zip)
      --notify          완료·오류를 macOS 알림으로 표시
      --reveal          만든 ZIP을 Finder에서 선택해 보여 줌
  -0 ... -9             압축 수준: 0 = 저장만, 6 = 기본, 9 = 최대 압축
                        (JPG, MP4, ZIP, PDF 등 이미 압축된 파일은 항상 저장만)
      --encoding <인코딩> 파일 이름 인코딩: utf-8(기본) 또는 구형 Windows용 cp949
      --path-limit <n>  n자를 넘는 경로 경고 (기본 200, 0 = 끔)
  -q, --quiet           이름 변경 내역과 경고를 출력하지 않음
  -h, --help            도움말
  -V, --version         버전

처리 내용:
  - 모든 경로와 ZIP 파일 이름을 NFC로 정규화
  - 비ASCII 이름에 UTF-8 플래그(general purpose bit 11) 설정
  - Windows 금지 문자 < > : \" / \\ | ? * 와 제어문자를 '_'로 치환
  - 끝의 공백·마침표 제거, 예약 이름(CON, NUL, COM1 ...) 앞에 '_'
  - .DS_Store, ._*, __MACOSX 등 macOS 전용 파일과
    ~$*.docx, Thumbs.db, desktop.ini 등 잠금·캐시 파일 제외
  - Windows 이름 길이 제한(255자)을 넘는 이름은 확장자를 살려 줄임
  - 대소문자만 다른 이름은 'name (2).ext'처럼 번호 부여
";

struct Args {
    inputs: Vec<PathBuf>,
    opts: archive::Opts,
    output: Option<PathBuf>,
    notify: bool,
    reveal: bool,
    quiet: bool,
}

enum Cmd {
    Zip(Args),
    InstallService,
    UninstallService,
    ExportService(PathBuf),
    Uninstall,
    Help,
    Version,
}

fn parse() -> Result<Cmd, String> {
    let mut it = std::env::args_os().skip(1);
    let mut a = Args { inputs: vec![], opts: archive::Opts::default(), output: None, notify: false, reveal: false, quiet: false };
    let mut only_paths = false;
    while let Some(arg) = it.next() {
        let s = arg.to_string_lossy();
        if only_paths || !s.starts_with('-') || s == "-" {
            a.inputs.push(PathBuf::from(arg));
            continue;
        }
        match s.as_ref() {
            "--" => only_paths = true,
            "-h" | "--help" => return Ok(Cmd::Help),
            "-V" | "--version" => return Ok(Cmd::Version),
            "--install-service" => return Ok(Cmd::InstallService),
            "--uninstall-service" => return Ok(Cmd::UninstallService),
            "--uninstall" => return Ok(Cmd::Uninstall),
            "--notify" => a.notify = true,
            "--reveal" => a.reveal = true,
            "--export-service" => {
                let dir = it.next().ok_or(i18n::cli().need_path)?;
                return Ok(Cmd::ExportService(PathBuf::from(dir)));
            }
            "-q" | "--quiet" => a.quiet = true,
            lv if lv.len() == 2 && lv.as_bytes()[1].is_ascii_digit() => {
                a.opts.level = lv.as_bytes()[1] - b'0';
            }
            "--encoding" => {
                let v = it.next().ok_or(i18n::cli().need_value)?.to_string_lossy().to_lowercase();
                a.opts.cp949 = match v.as_str() {
                    "utf-8" | "utf8" => false,
                    "cp949" | "euc-kr" | "uhc" => true,
                    _ => return Err(format!("{}: {v} (utf-8, cp949)", i18n::cli().bad_value)),
                };
            }
            "--path-limit" => {
                let v = it.next().ok_or(i18n::cli().need_value)?.to_string_lossy().into_owned();
                a.opts.path_limit = v.parse().map_err(|_| format!("{}: {v}", i18n::cli().bad_value))?;
            }
            "-o" | "--output" => {
                a.output = Some(PathBuf::from(it.next().ok_or(i18n::cli().need_path)?));
            }
            other => return Err(format!("{}: {other}", i18n::cli().unknown_option)),
        }
    }
    if a.inputs.is_empty() {
        return Err(i18n::cli().no_input.into());
    }
    Ok(Cmd::Zip(a))
}

fn main() -> ExitCode {
    let cmd = match parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("harmo: {e}");
            return ExitCode::from(2);
        }
    };
    match cmd {
        Cmd::Help => {
            print!("{}", if i18n::system_lang() == "ko" { HELP_KO } else { HELP_EN });
            ExitCode::SUCCESS
        }
        Cmd::Version => {
            println!("harmo {VERSION}");
            ExitCode::SUCCESS
        }
        Cmd::InstallService => report(service::install()),
        Cmd::UninstallService => report(service::uninstall()),
        Cmd::ExportService(dir) => report(service::export(&dir)),
        Cmd::Uninstall => report(service::uninstall_all()),
        Cmd::Zip(a) => run_zip(a),
    }
}

fn report(r: Result<String, String>) -> ExitCode {
    match r {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("harmo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_zip(a: Args) -> ExitCode {
    match archive::build(&a.inputs, a.output.as_deref(), &a.opts) {
        Ok(rep) => {
            let name = rep.zip_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let m = i18n::msgs(i18n::system_lang());
            let mut msg = format!("{name} — {}", m.files.replace("{n}", &rep.files.to_string()));
            if !rep.renamed.is_empty() {
                msg.push_str(&format!(", {}", m.renamed.replace("{n}", &rep.renamed.len().to_string())));
                if !a.quiet {
                    eprintln!("{}", i18n::cli().renamed_header);
                    for (from, to) in &rep.renamed {
                        eprintln!("  {from}  →  {to}");
                    }
                }
            }
            let warn_text = i18n::warnings_text(&rep.warnings, if a.notify { 5 } else { usize::MAX });
            if !warn_text.is_empty() && !a.quiet {
                eprintln!("{warn_text}");
            }
            if a.reveal {
                service::reveal(&rep.zip_path);
            }
            if a.notify {
                service::notify(&msg, false);
                // 경고는 알림 설정과 상관없이 보이도록 대화상자로
                if !warn_text.is_empty() {
                    service::alert(&format!("{msg}\n\n{warn_text}"));
                }
            }
            println!("{}", rep.zip_path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            if a.notify {
                let m = i18n::msgs(i18n::system_lang());
                service::notify(&format!("{}: {e}", m.failed), true);
            }
            eprintln!("harmo: {e}");
            ExitCode::FAILURE
        }
    }
}
