//! Finder 빠른 동작(Automator Quick Action) 설치/제거, macOS 알림

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::i18n::{self, MENU_NAMES};

/// harmo가 만든 빠른 동작을 이름과 상관없이 찾아내기 위한 표식
const MARKER: &str = "# harmo-quick-action";

/// 빠른 동작이 실행할 셸 스크립트. Finder에서 선택한 항목이 인자로 전달된다.
/// brew 업그레이드로 Caskroom 경로가 바뀌어도 동작하도록 링크 경로를 찾는다.
const COMMAND: &str = r#"# harmo-quick-action
export LC_ALL=en_US.UTF-8
for H in __SELF__ /opt/homebrew/bin/harmo /usr/local/bin/harmo "$HOME/.cargo/bin/harmo"; do
  [ -x "$H" ] && exec "$H" --notify --reveal -q "$@"
done
osascript -e 'display alert "harmo" message "harmo executable not found. Run: harmo --install-service (or brew reinstall --cask harmo)" as critical'
exit 1
"#;

/// --install-service를 실행한 harmo의 경로 (셸 인용 처리).
/// brew Caskroom 경로는 버전이 바뀌면 사라지므로 넣지 않고 링크 경로(/opt/homebrew/bin)에 맡긴다.
fn self_path() -> String {
    let p = std::env::current_exe().and_then(|p| p.canonicalize());
    match p {
        Ok(p) if !p.to_string_lossy().contains("/Caskroom/") => {
            format!("'{}'", p.to_string_lossy().replace('\'', r"'\''"))
        }
        _ => String::new(),
    }
}

fn services_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(PathBuf::from(home).join("Library/Services"))
}

/// 이전에 설치한 harmo 빠른 동작들 (언어가 바뀌어 이름이 달라졌어도 표식으로 찾음)
fn installed_workflows() -> Vec<PathBuf> {
    let Ok(dir) = services_dir() else { return vec![] };
    let Ok(rd) = fs::read_dir(&dir) else { return vec![] };
    rd.filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "workflow"))
        .filter(|p| {
            fs::read_to_string(p.join("Contents/document.wflow")).is_ok_and(|s| s.contains(MARKER) || s.contains("/opt/homebrew/bin/harmo"))
        })
        .collect()
}

/// ServicesMenu.strings — 키는 Info.plist의 기본 메뉴 이름
fn services_menu_strings(default_name: &str, localized: &str) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\" = \"{}\";\n", esc(default_name), esc(localized))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn pseudo_uuid(salt: u64) -> String {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
    let mut x = n ^ (std::process::id() as u64).rotate_left(32) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = || {
        // splitmix64
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let (a, b) = (next(), next());
    format!(
        "{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}",
        a >> 32,
        (a >> 16) & 0xFFFF,
        a & 0xFFF,
        ((b >> 48) & 0x3FFF) | 0x8000,
        b & 0xFFFF_FFFF_FFFF
    )
}

const PLIST_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
"#;

pub fn info_plist(name: &str) -> String {
    format!(
        r#"{PLIST_HEAD}<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSBackgroundColorName</key>
			<string>background</string>
			<key>NSIconName</key>
			<string>NSActionTemplate</string>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>{name}</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#,
        name = xml_escape(name)
    )
}

pub fn document_wflow(self_path: &str) -> String {
    let finder = "/System/Library/CoreServices/Finder.app";
    format!(
        r#"{PLIST_HEAD}<dict>
	<key>AMApplicationBuild</key>
	<string>528</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{cmd}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/bash</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>{u1}</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
					<string>Command</string>
					<string>Run</string>
					<string>Unix</string>
				</array>
				<key>OutputUUID</key>
				<string>{u2}</string>
				<key>UUID</key>
				<string>{u3}</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>isViewVisible</key>
				<integer>1</integer>
				<key>location</key>
				<string>309.000000:253.000000</string>
				<key>nibPath</key>
				<string>/System/Library/Automator/Run Shell Script.action/Contents/Resources/Base.lproj/main.nib</string>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>applicationBundleID</key>
		<string>com.apple.finder</string>
		<key>applicationBundleIDsByPath</key>
		<dict>
			<key>{finder}</key>
			<string>com.apple.finder</string>
		</dict>
		<key>applicationPath</key>
		<string>{finder}</string>
		<key>applicationPaths</key>
		<array>
			<string>{finder}</string>
		</array>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceApplicationBundleID</key>
		<string>com.apple.finder</string>
		<key>serviceApplicationPath</key>
		<string>{finder}</string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#,
        cmd = xml_escape(&COMMAND.replace("__SELF__", self_path)),
        u1 = pseudo_uuid(1),
        u2 = pseudo_uuid(2),
        u3 = pseudo_uuid(3),
    )
}

fn refresh_services() {
    let pbs = "/System/Library/CoreServices/pbs";
    if std::path::Path::new(pbs).exists() {
        for arg in ["-flush", "-update"] {
            let _ = Command::new(pbs).arg(arg).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
}

/// 빠른 동작 번들(<dir>/<name>.workflow)을 만든다. 언어별 메뉴 이름 파일 포함.
fn write_workflow(dir: &Path, name: &str, self_path: &str) -> Result<PathBuf, String> {
    let wf = dir.join(format!("{name}.workflow"));
    let contents = wf.join("Contents");
    let io = |e: std::io::Error| format!("{}: {e}", wf.display());
    if wf.exists() {
        fs::remove_dir_all(&wf).map_err(io)?;
    }
    fs::create_dir_all(&contents).map_err(io)?;
    fs::write(contents.join("Info.plist"), info_plist(name)).map_err(io)?;
    fs::write(contents.join("document.wflow"), document_wflow(self_path)).map_err(io)?;
    // 언어별 메뉴 이름: 시스템 언어를 바꿔도 Finder 메뉴가 따라감
    for (l, n) in MENU_NAMES {
        let d = contents.join("Resources").join(format!("{l}.lproj"));
        fs::create_dir_all(&d).map_err(io)?;
        fs::write(d.join("ServicesMenu.strings"), services_menu_strings(name, n)).map_err(io)?;
    }
    Ok(wf)
}

pub fn install() -> Result<String, String> {
    let name = i18n::menu_name(i18n::system_lang());
    for old in installed_workflows() {
        fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    let dir = services_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let wf = write_workflow(&dir, name, &self_path())?;
    refresh_services();
    Ok(format!("Installed Quick Action \"{name}\": {}", wf.display()))
}

/// 배포용 빠른 동작 번들을 dir에 만든다 (Homebrew Cask의 service 항목용).
/// 기본 이름은 영어, 다른 언어는 ServicesMenu.strings로 표시. 실행 파일은 brew 링크 경로에서 찾는다.
pub fn export(dir: &Path) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let wf = write_workflow(dir, i18n::menu_name("en"), "")?;
    Ok(format!("Exported Quick Action: {}", wf.display()))
}

/// 정보 대화상자 (알림 권한·집중 모드와 상관없이 표시됨)
pub fn alert(msg: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let title = i18n::menu_name(i18n::system_lang());
    let _ = Command::new("osascript")
        .args([
            "-e", "on run argv",
            "-e", "display alert (item 2 of argv) message (item 1 of argv) as warning",
            "-e", "end run",
            msg, title,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Finder에서 파일을 선택해 보여 준다.
pub fn reveal(path: &Path) {
    if cfg!(target_os = "macos") {
        let _ = Command::new("open").arg("-R").arg(path)
            .stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

pub fn uninstall() -> Result<String, String> {
    let found = installed_workflows();
    if found.is_empty() {
        return Ok("No harmo Quick Action installed".into());
    }
    for wf in &found {
        fs::remove_dir_all(wf).map_err(|e| format!("{}: {e}", wf.display()))?;
    }
    refresh_services();
    Ok(found.iter().map(|p| format!("Removed: {}", p.display())).collect::<Vec<_>>().join("\n"))
}

/// 빠른 동작과 실행 파일을 모두 제거.
/// - brew(Caskroom)로 설치된 경우: 직접 지우면 brew 기록이 꼬이므로 brew 명령을 안내
/// - 그 외(cargo install, 직접 복사): 빠른 동작 제거 후 실행 파일 삭제
/// - cargo 빌드 폴더(target/)에서 실행한 경우: 빌드 산출물은 남겨 둠
pub fn uninstall_all() -> Result<String, String> {
    let exe = std::env::current_exe().and_then(|p| p.canonicalize()).map_err(|e| e.to_string())?;
    let exe_s = exe.to_string_lossy();
    if exe_s.contains("/Caskroom/") {
        return Ok("Installed with Homebrew. Run: brew uninstall --cask --zap harmo".into());
    }
    let mut out = vec![uninstall()?];
    if exe_s.contains("/target/release/") || exe_s.contains("/target/debug/") {
        out.push(format!("Build output kept: {}", exe.display()));
    } else {
        fs::remove_file(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
        out.push(format!("Removed: {}", exe.display()));
    }
    Ok(out.join("\n"))
}

/// macOS 알림(성공) 또는 경고창(실패). 메시지는 argv로 넘겨 AppleScript 주입을 막는다.
pub fn notify(msg: &str, error: bool) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let title = i18n::menu_name(i18n::system_lang());
    let body = if error {
        r#"display alert (item 2 of argv) message (item 1 of argv) as critical"#
    } else {
        r#"display notification (item 1 of argv) with title (item 2 of argv)"#
    };
    let _ = Command::new("osascript")
        .args(["-e", "on run argv", "-e", body, "-e", "end run", msg, title])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
