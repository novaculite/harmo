//! ZIP 생성

use crate::i18n;
use crate::naming::{nfc, should_skip, win_part, NameTable};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

pub struct Report {
    pub zip_path: PathBuf,
    pub files: usize,
    /// NFC 정규화 이외의 이유로 바뀐 이름 (원래, 바뀐)
    pub renamed: Vec<(String, String)>,
}

struct Ctx {
    zw: ZipWriter<BufWriter<File>>,
    names: NameTable,
    renamed: Vec<(String, String)>,
    files: usize,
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

fn options(meta: &fs::Metadata) -> SimpleFileOptions {
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o7777
    };
    #[cfg(not(unix))]
    let mode = if meta.is_dir() { 0o755 } else { 0o644 };
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(dos_time(meta.modified().ok()))
        .unix_permissions(mode)
        .large_file(meta.len() >= 0xFFFF_FFFF)
}

impl Ctx {
    fn arc_name(&mut self, parent: &str, name: &str, is_dir: bool) -> String {
        let new = self.names.claim(parent, &win_part(name), is_dir);
        let orig = nfc(name);
        if new != orig {
            self.renamed.push((orig, new.clone()));
        }
        if parent.is_empty() { new } else { format!("{parent}/{new}") }
    }

    fn add_file(&mut self, path: &Path, arc: &str, meta: &fs::Metadata) -> io::Result<()> {
        self.zw.start_file(arc, options(meta)).map_err(io::Error::other)?;
        let mut r = BufReader::with_capacity(1 << 20, File::open(path)?);
        io::copy(&mut r, &mut self.zw)?;
        self.files += 1;
        Ok(())
    }

    fn add_dir(&mut self, path: &Path, arc: &str) -> io::Result<()> {
        let meta = fs::metadata(path)?;
        self.zw.add_directory(format!("{arc}/"), options(&meta)).map_err(io::Error::other)?;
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

pub fn build(inputs: &[PathBuf], output: Option<&Path>) -> Result<Report, String> {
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

    let result = (|| -> io::Result<(usize, Vec<(String, String)>)> {
        let f = File::create(&tmp)?;
        let mut ctx = Ctx {
            zw: ZipWriter::new(BufWriter::with_capacity(1 << 20, f)),
            names: NameTable::default(),
            renamed: vec![],
            files: 0,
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
        Ok((ctx.files, ctx.renamed))
    })();

    match result {
        Ok((files, renamed)) => {
            fs::rename(&tmp, &zip_path).map_err(|e| e.to_string())?;
            Ok(Report { zip_path, files, renamed })
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e.to_string())
        }
    }
}
