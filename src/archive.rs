//! ZIP 생성

use crate::i18n;
use crate::naming::{cp949_safe, nfc, should_skip, to_cp949, utf16_len, win_part, NameTable};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// 이미 압축된 형식: 다시 압축해도 거의 줄지 않으므로 저장(Stored)만 한다.
const STORED_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "jxl",
    "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv",
    "mp3", "m4a", "aac", "ogg", "opus", "flac", "wma",
    "zip", "7z", "rar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "cab", "dmg", "pkg", "iso",
    "jar", "apk", "ipa", "docx", "xlsx", "pptx", "hwpx", "odt", "ods", "odp",
    "epub", "pdf", "woff", "woff2",
];

pub struct Opts {
    /// 0 = 모두 저장만, 1~9 = Deflate 수준
    pub level: u8,
    /// 이름을 CP949로 기록 (UTF-8 플래그 없음)
    pub cp949: bool,
    /// 이 길이(UTF-16)를 넘는 경로를 경고. 0이면 검사 안 함
    pub path_limit: usize,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { level: 6, cp949: false, path_limit: 200 }
    }
}

pub enum Warn {
    /// Windows에서 풀 때 경로가 너무 길 수 있음
    LongPath { path: String, len: usize },
    /// 이름이 255자를 넘어 잘림
    Truncated { from: String, to: String },
    /// CP949로 표현할 수 없는 문자를 '_'로 바꿈
    Unencodable { from: String, to: String },
}

pub struct Report {
    pub zip_path: PathBuf,
    pub files: usize,
    /// NFC 정규화 이외의 이유로 바뀐 이름 (원래, 바뀐)
    pub renamed: Vec<(String, String)>,
    pub warnings: Vec<Warn>,
}

struct Ctx<'o> {
    zw: ZipWriter<BufWriter<File>>,
    names: NameTable,
    renamed: Vec<(String, String)>,
    warnings: Vec<Warn>,
    files: usize,
    opts: &'o Opts,
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 파일 수정 시각을 로컬 시간 DOS 날짜로 (ZIP 기본 타임스탬프는 로컬 시간)
fn dos_time(t: Option<SystemTime>) -> DateTime {
    let secs = t
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as libc::time_t);
    let Some(secs) = secs else { return DateTime::default() };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return DateTime::default();
    }
    let year = (tm.tm_year + 1900).clamp(1980, 2107) as u16;
    DateTime::from_date_and_time(
        year,
        (tm.tm_mon + 1) as u8,
        tm.tm_mday as u8,
        tm.tm_hour as u8,
        tm.tm_min as u8,
        tm.tm_sec.min(59) as u8,
    )
    .unwrap_or_default()
}

fn options(meta: &fs::Metadata, method: CompressionMethod, level: u8) -> SimpleFileOptions {
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o7777
    };
    #[cfg(not(unix))]
    let mode = if meta.is_dir() { 0o755 } else { 0o644 };
    SimpleFileOptions::default()
        .compression_method(method)
        .compression_level(if method == CompressionMethod::Stored { None } else { Some(level as i64) })
        .last_modified_time(dos_time(meta.modified().ok()))
        .unix_permissions(mode)
        .large_file(meta.len() >= 0xFFFF_FFFF)
}

impl Ctx<'_> {
    fn arc_name(&mut self, parent: &str, name: &str, is_dir: bool) -> String {
        let mut part = win_part(name);
        let mut lossy = false;
        if self.opts.cp949 {
            (part, lossy) = cp949_safe(&part);
        }
        let (new, cut) = self.names.claim(parent, &part, is_dir);
        let orig = nfc(name);
        if new != orig {
            self.renamed.push((orig.clone(), new.clone()));
        }
        if cut {
            self.warnings.push(Warn::Truncated { from: orig.clone(), to: new.clone() });
        }
        if lossy {
            self.warnings.push(Warn::Unencodable { from: orig, to: new.clone() });
        }
        if parent.is_empty() { new } else { format!("{parent}/{new}") }
    }

    fn method_for(&self, arc: &str) -> CompressionMethod {
        let ext = arc.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        if self.opts.level == 0 || STORED_EXT.contains(&ext.as_str()) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        }
    }

    /// 이름 기록: 기본은 UTF-8(플래그 자동), --encoding cp949면 CP949 바이트
    fn start(&mut self, arc: &str, opts: SimpleFileOptions) -> io::Result<()> {
        let r = if self.opts.cp949 {
            let bytes = to_cp949(arc);
            self.zw.start_file_with_options(opts.name(&bytes))
        } else {
            self.zw.start_file(arc, opts)
        };
        r.map_err(io::Error::other)
    }

    fn add_file(&mut self, path: &Path, arc: &str, meta: &fs::Metadata) -> io::Result<()> {
        let len = utf16_len(arc);
        if self.opts.path_limit > 0 && len > self.opts.path_limit {
            self.warnings.push(Warn::LongPath { path: arc.to_owned(), len });
        }
        let opts = options(meta, self.method_for(arc), self.opts.level);
        self.start(arc, opts)?;
        let mut r = BufReader::with_capacity(1 << 20, File::open(path)?);
        io::copy(&mut r, &mut self.zw)?;
        self.files += 1;
        Ok(())
    }

    fn add_dir_entry(&mut self, arc: &str, meta: &fs::Metadata) -> io::Result<()> {
        let opts = options(meta, CompressionMethod::Stored, 0);
        if self.opts.cp949 {
            // 디렉터리 항목: 이름 끝 '/' + Unix 디렉터리 모드(상위 16비트) + MS-DOS 디렉터리 속성(0x10)
            let bytes = to_cp949(&format!("{arc}/"));
            #[cfg(unix)]
            let mode = {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o7777
            };
            #[cfg(not(unix))]
            let mode = 0o755;
            let opts = opts.external_attributes(((0o040000 | mode) << 16) | 0x10);
            self.zw.start_file_with_options(opts.name(&bytes)).map_err(io::Error::other)
        } else {
            self.zw.add_directory(format!("{arc}/"), opts).map_err(io::Error::other)
        }
    }

    fn add_dir(&mut self, path: &Path, arc: &str) -> io::Result<()> {
        let meta = fs::metadata(path)?;
        self.add_dir_entry(arc, &meta)?;
        let mut entries: Vec<_> = fs::read_dir(path)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| nfc(&e.file_name().to_string_lossy()));
        for e in entries {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let ft = e.file_type()?;
            if ft.is_dir() {
                if should_skip(&name, true) {
                    continue;
                }
                let a = self.arc_name(arc, &name, true);
                self.add_dir(&p, &a)?;
            } else {
                if should_skip(&name, false) {
                    continue;
                }
                // 파일 심볼릭 링크는 대상 내용을 넣고, 폴더 링크·끊긴 링크·소켓 등은 건너뜀
                let Ok(m) = fs::metadata(&p) else { continue };
                if !m.is_file() {
                    continue;
                }
                let a = self.arc_name(arc, &name, false);
                self.add_file(&p, &a, &m)?;
            }
        }
        Ok(())
    }
}

fn default_output(inputs: &[PathBuf]) -> PathBuf {
    let first = &inputs[0];
    let dir = first.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let base = if inputs.len() == 1 { win_part(&file_name(first)) } else { i18n::archive_name(i18n::system_lang()).to_owned() };
    let mut p = dir.join(format!("{base}.zip"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base} {n}.zip"));
        n += 1;
    }
    p
}

pub fn build(inputs: &[PathBuf], output: Option<&Path>, opts: &Opts) -> Result<Report, String> {
    let inputs: Vec<PathBuf> = inputs
        .iter()
        .map(|p| fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display())))
        .collect::<Result<_, _>>()?;

    let zip_path = match output {
        Some(o) => {
            // 지정 경로의 파일 이름도 NFC로
            let name = nfc(&file_name(o));
            o.with_file_name(name)
        }
        None => default_output(&inputs),
    };
    let tmp = zip_path.with_file_name(format!(".{}.part", file_name(&zip_path)));

    type Out = (usize, Vec<(String, String)>, Vec<Warn>);
    let result = (|| -> io::Result<Out> {
        let f = File::create(&tmp)?;
        let mut ctx = Ctx {
            zw: ZipWriter::new(BufWriter::with_capacity(1 << 20, f)),
            names: NameTable::default(),
            renamed: vec![],
            warnings: vec![],
            files: 0,
            opts,
        };
        for item in &inputs {
            let name = file_name(item);
            let meta = fs::metadata(item)?;
            if meta.is_dir() {
                if should_skip(&name, true) {
                    continue;
                }
                let a = ctx.arc_name("", &name, true);
                ctx.add_dir(item, &a)?;
            } else if meta.is_file() && !should_skip(&name, false) {
                if item == &zip_path {
                    continue;
                }
                let a = ctx.arc_name("", &name, false);
                ctx.add_file(item, &a, &meta)?;
            }
        }
        let mut w = ctx.zw.finish().map_err(io::Error::other)?;
        io::Write::flush(&mut w)?;
        Ok((ctx.files, ctx.renamed, ctx.warnings))
    })();

    match result {
        Ok((files, renamed, warnings)) => {
            fs::rename(&tmp, &zip_path).map_err(|e| e.to_string())?;
            Ok(Report { zip_path, files, renamed, warnings })
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e.to_string())
        }
    }
}
