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

const HELP: &str = "\
harmo — Windows 호환 ZIP 압축 (macOS NFD 파일명 → NFC)

사용법:
  harmo [옵션] <파일 또는 폴더>...
  harmo --install-service      Finder 빠른 동작 설치 (메뉴 이름은 시스템 언어로)
  harmo --uninstall-service    빠른 동작만 제거
  harmo --uninstall            빠른 동작 + harmo 실행 파일 제거 (brew 설치는 brew로 안내)

옵션:
  -o, --output <경로>   만들 ZIP 경로 (기본: 첫 항목 옆에 <이름>.zip, 여러 개면 보관.zip/Archive.zip 등 시스템 언어)
      --notify          완료/오류를 macOS 알림으로 표시 (빠른 동작에서 사용)
  -q, --quiet           이름 변경 내역을 출력하지 않음
  -h, --help            도움말
  -V, --version         버전

처리 내용:
  · 모든 경로를 NFC로 정규화, ZIP 파일 이름도 NFC
  · 비ASCII 이름에 UTF-8 플래그(general purpose bit 11) 설정
  · Windows 금지 문자 < > : \" / \\ | ? * 와 제어문자 → '_'
  · 끝의 공백·마침표 제거, 예약 이름(CON, NUL, COM1 …) 앞에 '_'
  · .DS_Store, ._*, __MACOSX 등 macOS 전용 파일 제외
  · 대소문자만 다른 이름 충돌 시 ' (2)' 등 번호 부여
";

struct Args {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    notify: bool,
    quiet: bool,
}

enum Cmd {
    Zip(Args),
    InstallService,
    UninstallService,
    Uninstall,
    Help,
    Version,
}

fn parse() -> Result<Cmd, String> {
    let mut it = std::env::args_os().skip(1);
    let mut a = Args { inputs: vec![], output: None, notify: false, quiet: false };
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
            "-q" | "--quiet" => a.quiet = true,
            "-o" | "--output" => {
                a.output = Some(PathBuf::from(it.next().ok_or("-o 뒤에 경로가 필요합니다")?));
            }
            other => return Err(format!("알 수 없는 옵션: {other}")),
        }
    }
    if a.inputs.is_empty() {
        return Err("압축할 파일이나 폴더를 지정하세요 (harmo --help)".into());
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
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Cmd::Version => {
            println!("harmo {VERSION}");
            ExitCode::SUCCESS
        }
        Cmd::InstallService => report(service::install()),
        Cmd::UninstallService => report(service::uninstall()),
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
    match archive::build(&a.inputs, a.output.as_deref()) {
        Ok(rep) => {
            let name = rep.zip_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let m = i18n::msgs(i18n::system_lang());
            let mut msg = format!("{name} — {}", m.files.replace("{n}", &rep.files.to_string()));
            if !rep.renamed.is_empty() {
                msg.push_str(&format!(", {}", m.renamed.replace("{n}", &rep.renamed.len().to_string())));
                if !a.quiet {
                    eprintln!("이름 변경:");
                    for (from, to) in &rep.renamed {
                        eprintln!("  {from}  →  {to}");
                    }
                }
            }
            if a.notify {
                service::notify(&msg, false);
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
