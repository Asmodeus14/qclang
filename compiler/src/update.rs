//! What `qclang update` does, apart from talking to the user.
use crate::diagnostic::plural;
use crate::execution::{private_dir, write_new};
use reqwest::blocking::Client;
use reqwest::header::HeaderMap;
use reqwest::redirect::Policy;
use reqwest::{StatusCode, Url};
use self_update::Extract;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

const RELEASES: &str = "https://github.com/Asmodeus14/qclang/releases";

/// Why an update is not possible, and what helps.
#[derive(Debug)]
pub struct Failure {
    pub reason: String,
    pub hints: Vec<String>,
    /// The answer of GitHub, if it refused a request.
    status: Option<StatusCode>,
}

impl Failure {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            hints: Vec::new(),
            status: None,
        }
    }

    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hints.push(hint.into());
        self
    }
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self::new(reason)
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::new(e.to_string())
    }
}

impl From<self_update::errors::Error> for Failure {
    fn from(e: self_update::errors::Error) -> Self {
        Self::new(e.to_string())
    }
}

/// Stop if `program` belongs to a Python package: pip would not know about the new version, and
/// the program for GitHub needs a newer Linux than the one for pip.
pub fn check_not_from_pip(program: &Path) -> Result<(), Failure> {
    if python_package(program).is_none() {
        return Ok(());
    }
    Err(Failure::new(format!(
        "pip installed `{}`, and has to update it too",
        program.display()
    ))
    .hint("run `pip install --upgrade qclang`, or the same with the tool that you used, such as pipx or uv")
    .hint("if an older `qclang update` has replaced this program, repair it with `pip install --force-reinstall --no-deps qclang`"))
}

/// The metadata of the Python package that `program` belongs to, such as `qclang-0.4.0.dist-info`.
///
/// It has a list of all installed files, `RECORD`. Only that decides: a program that somebody
/// copied into the same folder does not belong to the package.
fn python_package(program: &Path) -> Option<PathBuf> {
    // A link, for example from pipx, leads to the installed file.
    let program = program.canonicalize().ok()?;
    let root = program.parent()?.parent()?;
    package_folders(root)
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| {
            let name = file_name(path);
            name.starts_with("qclang-") && name.ends_with(".dist-info")
        })
        .find(|metadata| lists(metadata, &program))
}

/// Where the packages can be if the programs are in `root/bin` or `root\Scripts`.
fn package_folders(root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![
        // Python and virtual environments on Windows, `pip install --user` there, and `--target`.
        root.join("Lib").join("site-packages"),
        root.join("site-packages"),
        root.to_path_buf(),
    ];
    // Linux and macOS: `lib/python3.12/site-packages`, and `dist-packages` on Debian.
    for lib in ["lib", "lib64"] {
        for python in entries(&root.join(lib)) {
            if file_name(&python).starts_with("python") {
                folders.push(python.join("site-packages"));
                folders.push(python.join("dist-packages"));
            }
        }
    }
    folders
}

/// What is in a folder; nothing if it does not exist.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Does the package with this metadata say that it installed `program`?
fn lists(metadata: &Path, program: &Path) -> bool {
    let Ok(record) = fs::read_to_string(metadata.join("RECORD")) else {
        // Some systems leave the list out. Then the package is theirs, and probably the program too.
        return true;
    };
    let folder = metadata.parent().unwrap_or(metadata);
    record.lines().any(|line| {
        // `../../Scripts/qclang.exe,sha256=...,6004736`, relative to the folder of the packages.
        let path = match line.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => line.split(',').next(),
        };
        let Some(path) = path.map(Path::new) else {
            return false;
        };
        if path.file_name() != program.file_name() {
            return false;
        }
        // For `--target`, pip lists `../../bin/qclang`, but puts `bin` next to the metadata.
        let below: PathBuf = path
            .components()
            .filter(|part| !matches!(part, Component::ParentDir))
            .collect();
        [folder.join(path), folder.join(below)]
            .iter()
            .any(|path| path.canonicalize().is_ok_and(|path| path == program))
    })
}

// ------------------------------------------------------------------ GitHub

/// The program for this system in a release, and its name in there. `None` if there is none.
const ARCHIVE: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("qclang-windows-x86_64.zip")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("qclang-linux-x86_64.tar.gz")
} else {
    None
};
const PROGRAM: &str = if cfg!(windows) {
    "qclang.exe"
} else {
    "qclang"
};

/// More than enough for a release, which has about 3 MB.
const MAX_SIZE: u64 = 100 << 20;

/// Where the releases are, and how to get them.
struct Site {
    api: String,
    downloads: String,
    /// Redirects to any other host are an error.
    hosts: &'static [&'static str],
    https: bool,
    connect: Duration,
    answer: Duration,
    /// How long to wait before each new attempt.
    pauses: [Duration; 2],
}

/// The releases of QCLang on GitHub.
pub struct GitHub {
    site: Site,
    client: Client,
    report: Box<dyn Fn(&str)>,
}

/// One of them.
#[derive(Debug)]
pub struct Release {
    pub tag: String,
    /// The name of each file, and its checksum as GitHub writes it.
    files: Vec<(String, Option<String>)>,
}

/// What went wrong with a request.
enum Problem {
    /// The connection broke, or the server has a problem. The next attempt may work.
    Passing(Failure),
    Lasting(Failure),
}

impl GitHub {
    /// `report` is told about each problem after which there is a new attempt.
    pub fn new(report: impl Fn(&str) + 'static) -> Result<Self, Failure> {
        let site = Site {
            api: "https://api.github.com/repos/Asmodeus14/qclang".to_string(),
            downloads: "https://github.com/Asmodeus14/qclang/releases/download".to_string(),
            // GitHub keeps the files of releases on the last two.
            hosts: &[
                "api.github.com",
                "github.com",
                "release-assets.githubusercontent.com",
                "objects.githubusercontent.com",
            ],
            https: true,
            connect: Duration::from_secs(15),
            answer: Duration::from_secs(60),
            pauses: [Duration::from_secs(1), Duration::from_secs(3)],
        };
        Self::at(site, report)
    }

    fn at(site: Site, report: impl Fn(&str) + 'static) -> Result<Self, Failure> {
        let (hosts, https) = (site.hosts, site.https);
        let redirects = Policy::custom(move |attempt| {
            if let Err(reason) = check_address(attempt.url(), hosts, https) {
                attempt.error(reason)
            } else if attempt.previous().len() > 5 {
                attempt.error("too many redirects")
            } else {
                attempt.follow()
            }
        });
        let client = Client::builder()
            .user_agent(concat!("qclang/", env!("CARGO_PKG_VERSION")))
            .https_only(https)
            .redirect(redirects)
            .connect_timeout(site.connect)
            .timeout(site.answer)
            .build()
            .map_err(|e| Failure::new(root_cause(&e)))?;
        Ok(Self {
            site,
            client,
            report: Box::new(report),
        })
    }

    /// All releases, latest first.
    pub fn releases(&self) -> Result<Vec<Release>, Failure> {
        let list = self.get(&format!("{}/releases?per_page=100", self.site.api))?;
        match serde_json::from_slice(&list) {
            Ok(Value::Array(list)) => list.iter().map(Release::read).collect(),
            _ => Err(Failure::new("GitHub sent no list of releases")),
        }
    }

    /// The release with this tag, which [`version_tag`] has checked.
    pub fn release(&self, tag: &str) -> Result<Release, Failure> {
        let url = format!("{}/releases/tags/{tag}", self.site.api);
        let data = self.get(&url).map_err(|failure| match failure.status {
            Some(StatusCode::NOT_FOUND) => Failure::new(format!("there is no release {tag}"))
                .hint("`qclang update` lists all releases"),
            _ => failure,
        })?;
        let data: Value = serde_json::from_slice(&data).unwrap_or_default();
        let release = Release::read(&data)?;
        if release.tag != tag {
            let found = release.tag;
            return Err(Failure::new(format!(
                "GitHub sent {found} instead of {tag}"
            )));
        }
        Ok(release)
    }

    /// Download the program of a release to a folder of its own, which exists as long as the
    /// returned value. Nothing is written before the checksum is right.
    pub fn download(&self, release: &Release) -> Result<(TempDir, PathBuf), Failure> {
        let archive = archive()?;
        let expected = release.checksum(archive)?;
        let url = format!("{}/{}/{archive}", self.site.downloads, release.tag);
        let bytes = self.get(&url)?;
        let actual = format!("{:x}", Sha256::digest(&bytes));
        if actual != expected {
            return Err(Failure::new(format!(
                "the download of {archive} is damaged: its SHA-256 checksum is not the one of {}",
                release.tag
            ))
            .hint(format!("expected {expected}, got {actual}")));
        }
        let dir = private_dir()?;
        let program = extract(archive, &bytes, dir.path())?;
        Ok((dir, program))
    }

    fn get(&self, url: &str) -> Result<Vec<u8>, Failure> {
        for pause in self.site.pauses {
            match self.try_to_get(url) {
                Ok(body) => return Ok(body),
                Err(Problem::Lasting(failure)) => return Err(failure),
                Err(Problem::Passing(failure)) => (self.report)(&failure.reason),
            }
            std::thread::sleep(pause);
        }
        self.try_to_get(url).map_err(|problem| match problem {
            Problem::Passing(failure) | Problem::Lasting(failure) => failure,
        })
    }

    fn try_to_get(&self, url: &str) -> Result<Vec<u8>, Problem> {
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|e| self.connection_problem(&e, e.is_connect(), e.is_timeout()))?;
        let status = response.status();
        if status.is_server_error() {
            let failure = Failure::new(format!("GitHub has a problem at the moment ({status})"));
            return Err(Problem::Passing(failure.hint("try again later")));
        }
        if !status.is_success() {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            let now = now.unwrap_or_default().as_secs();
            return Err(Problem::Lasting(refused(status, response.headers(), now)));
        }
        let mut body = Vec::new();
        response
            .take(MAX_SIZE + 1)
            .read_to_end(&mut body)
            .map_err(|e| self.connection_problem(&e, false, e.kind() == ErrorKind::TimedOut))?;
        if body.len() as u64 > MAX_SIZE {
            return Err(Problem::Lasting(Failure::new("GitHub sent too much data")));
        }
        Ok(body)
    }

    fn connection_problem(
        &self,
        e: &(dyn Error + 'static),
        connecting: bool,
        timeout: bool,
    ) -> Problem {
        let hint = "check the network connection, and the settings of a proxy or firewall";
        let broken = causes(e).any(|cause| {
            let kind = cause.downcast_ref::<io::Error>().map(io::Error::kind);
            matches!(
                kind,
                Some(
                    ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionAborted
                        | ErrorKind::BrokenPipe
                        | ErrorKind::UnexpectedEof
                )
            ) || cause
                .to_string()
                .contains("connection closed before message completed")
        });
        if connecting && timeout {
            let seconds = self.site.connect.as_secs();
            let reason = format!("no connection to GitHub within {seconds} seconds");
            Problem::Passing(Failure::new(reason).hint(hint))
        } else if timeout {
            let seconds = self.site.answer.as_secs();
            let reason = format!("no answer from GitHub within {seconds} seconds");
            Problem::Lasting(Failure::new(reason).hint(hint))
        } else if broken {
            let reason = "the connection to GitHub was interrupted";
            Problem::Passing(Failure::new(reason).hint(hint))
        } else {
            let reason = format!("cannot reach GitHub: {}", root_cause(e));
            Problem::Lasting(Failure::new(reason).hint(hint))
        }
    }
}

impl Release {
    fn read(data: &Value) -> Result<Self, Failure> {
        let (Some(tag), Some(files)) = (data["tag_name"].as_str(), data["assets"].as_array())
        else {
            return Err(Failure::new(
                "GitHub sent an incomplete description of a release",
            ));
        };
        let text = |value: &Value| value.as_str().map(String::from);
        Ok(Self {
            tag: tag.to_string(),
            files: files
                .iter()
                .map(|file| {
                    (
                        text(&file["name"]).unwrap_or_default(),
                        text(&file["digest"]),
                    )
                })
                .collect(),
        })
    }

    /// Stop if there is no program for this system, or no checksum to compare it with.
    pub fn check(&self) -> Result<(), Failure> {
        self.checksum(archive()?).map(drop)
    }

    /// The SHA-256 checksum of a file: 64 hexadecimal digits. GitHub calculates it when the file is
    /// uploaded, and lists it as `sha256:<digits>`.
    fn checksum(&self, name: &str) -> Result<&str, Failure> {
        let tag = &self.tag;
        let found: Vec<_> = self.files.iter().filter(|(file, _)| file == name).collect();
        let digest = match found[..] {
            [(_, digest)] => digest.as_deref(),
            [] => return Err(Failure::new(format!("release {tag} has no file {name}"))),
            _ => {
                return Err(Failure::new(format!(
                    "release {tag} has several files {name}"
                )))
            }
        };
        let is_digit = |c: char| matches!(c, '0'..='9' | 'a'..='f');
        digest
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .filter(|digits| digits.len() == 64 && digits.chars().all(is_digit))
            .ok_or_else(|| {
                Failure::new(format!(
                    "GitHub has no SHA-256 checksum for {name} of {tag}"
                ))
                .hint("without one, `qclang update` installs nothing. Choose another release")
            })
    }
}

/// `0.4.0` and `v0.4.0` are the tag `v0.4.0`. Anything else never becomes a part of an address.
pub fn version_tag(version: &str) -> Result<String, Failure> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let (numbers, suffix) = version.split_once('-').unwrap_or((version, "x"));
    let is_number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let is_suffix = |b: u8| b.is_ascii_alphanumeric() || b == b'.';
    if numbers.split('.').count() == 3
        && numbers.split('.').all(is_number)
        && !suffix.is_empty()
        && suffix.bytes().all(is_suffix)
    {
        return Ok(format!("v{version}"));
    }
    Err(
        Failure::new(format!("`{version}` is not a version such as v0.4.0"))
            .hint("`qclang update` lists all releases"),
    )
}

fn archive() -> Result<&'static str, Failure> {
    ARCHIVE.ok_or_else(|| {
        use std::env::consts::{ARCH, OS};
        Failure::new(format!("there are no releases for {OS} on {ARCH}"))
            .hint("build QCLang from source instead")
    })
}

/// Only HTTPS, and only the hosts of GitHub.
fn check_address(url: &Url, hosts: &[&str], https: bool) -> Result<(), String> {
    let host = url.host_str().unwrap_or_default();
    let secure = url.scheme() == "https" && url.port().is_none();
    if (secure || !https) && hosts.contains(&host) {
        return Ok(());
    }
    let address = url.origin().ascii_serialization();
    Err(format!("it redirected to an unexpected address, {address}"))
}

/// Why GitHub did not send what we asked for.
fn refused(status: StatusCode, headers: &HeaderMap, now: u64) -> Failure {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok();
    let used_up = number("x-ratelimit-remaining") == Some(0);
    let reset = number("x-ratelimit-reset").filter(|_| used_up);
    let wait = number("retry-after").or(reset.map(|time| time.saturating_sub(now)));
    let limited = status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::FORBIDDEN && (used_up || wait.is_some());
    let mut failure = if limited {
        let time = match wait {
            Some(seconds) => format!(
                "in {}",
                plural(seconds.div_ceil(60).max(1) as usize, "minute")
            ),
            None => "later".to_string(),
        };
        Failure::new(format!(
            "GitHub allows only a few requests per hour from one network ({status})"
        ))
        .hint(format!("try again {time}, or download it from {RELEASES}"))
    } else {
        Failure::new(format!("GitHub refused the request ({status})"))
    };
    failure.status = Some(status);
    failure
}

fn causes<'a>(e: &'a (dyn Error + 'static)) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    std::iter::successors(Some(e), |e| (*e).source())
}

/// The last cause says what happened; the others only say during what.
fn root_cause(e: &(dyn Error + 'static)) -> String {
    causes(e).last().unwrap_or(e).to_string()
}

/// Write the archive to `dir`, and only the program from it.
fn extract(archive: &str, bytes: &[u8], dir: &Path) -> Result<PathBuf, Failure> {
    let path = dir.join(archive);
    write_new(&path, bytes)?;
    Extract::from_source(&path).extract_file(dir, PROGRAM)?;
    let program = dir.join(PROGRAM);
    // The program itself, not a link to another file.
    if !fs::symlink_metadata(&program)?.is_file() {
        return Err(Failure::new(format!("{archive} has no program")));
    }
    Ok(program)
}

// ------------------------------------------------------------- replacing it

/// Replace `program`, which is the one that runs now.
pub fn replace(program: &Path, new: &Path) -> Result<(), Failure> {
    let mut result = self_update::self_replace::self_replace(new);
    // Windows moves the old file away first. If the next step fails, do not leave it at that.
    if result.is_err() && !program.exists() {
        result = fs::copy(new, program).map(drop);
    }
    result.map_err(|e| {
        let failure = Failure::new(format!("cannot replace `{}`: {e}", program.display()));
        match e.kind() {
            ErrorKind::PermissionDenied if cfg!(windows) => failure.hint("qclang is installed in a protected folder. Run `qclang update` in a terminal that was started with 'Run as administrator'"),
            ErrorKind::PermissionDenied => failure.hint("run it as `sudo qclang update`"),
            _ => failure,
        }
    })
}

/// On Windows, the old program moves to the folder for temporary files, and a copy of it deletes
/// both when the update ends. If another `qclang` still runs from the old file, that fails, and both
/// stay. Remove such files from earlier updates, unless they are still in use.
pub fn remove_leftovers(program: &Path) {
    if cfg!(windows) {
        let name = program.file_stem().unwrap_or_default().to_string_lossy();
        remove_old_programs(&std::env::temp_dir(), &name);
        // Another drive cannot be moved to, so there they are next to the program.
        program
            .parent()
            .inspect(|dir| remove_old_programs(dir, &name));
    }
}

fn remove_old_programs(folder: &Path, name: &str) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        // Only files: `file_type` does not follow links.
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && is_old_program(&entry.file_name().to_string_lossy(), name)
        {
            // Windows refuses if it is in use. The next update tries again.
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// `.qclang.<32 letters>.__relocated__.exe` or the same with `__selfdelete__`.
fn is_old_program(file: &str, name: &str) -> bool {
    let random = file.strip_prefix(&format!(".{name}.")).and_then(|rest| {
        rest.strip_suffix(".__relocated__.exe")
            .or_else(|| rest.strip_suffix(".__selfdelete__.exe"))
    });
    random.is_some_and(|r| r.len() == 32 && r.bytes().all(|b| b.is_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A folder with a program and the metadata of a package.
    fn installation(program: &str, metadata: &str, record: Option<&str>) -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(program);
        let metadata = dir.path().join(metadata);
        assert!(program.starts_with(&dir) && metadata.starts_with(&dir));
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::create_dir_all(&metadata).unwrap();
        fs::write(&program, "a program").unwrap();
        if let Some(record) = record {
            fs::write(metadata.join("RECORD"), record).unwrap();
        }
        (dir, program)
    }

    #[test]
    fn a_program_from_pip_is_recognized_in_every_layout() {
        for (layout, program, packages, record) in [
            (
                "virtual environment on Windows, or Python itself",
                "Scripts/qclang.exe",
                "Lib/site-packages",
                "../../Scripts/qclang.exe",
            ),
            (
                "pip install --user on Windows",
                "Python312/Scripts/qclang.exe",
                "Python312/site-packages",
                "../Scripts/qclang.exe",
            ),
            (
                "virtual environment on Linux or macOS, Homebrew, conda",
                "bin/qclang",
                "lib/python3.12/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --user on Linux",
                ".local/bin/qclang",
                ".local/lib/python3.8/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --user on macOS",
                "Library/Python/3.12/bin/qclang",
                "Library/Python/3.12/lib/python/site-packages",
                "../../../bin/qclang",
            ),
            (
                "Debian and Ubuntu, as root",
                "local/bin/qclang",
                "local/lib/python3.12/dist-packages",
                "../../../bin/qclang",
            ),
            (
                "Fedora",
                "bin/qclang",
                "lib64/python3.13/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --target",
                "bin/qclang",
                ".",
                "../../bin/qclang",
            ),
            ("uv pip install --target", "bin/qclang", ".", "bin/qclang"),
        ] {
            let metadata = format!("{packages}/qclang-0.4.0.dist-info");
            let record =
                format!("qclang-0.4.0.dist-info/METADATA,sha256=x,1\n{record},sha256=x,9\n");
            let (_dir, program) = installation(program, &metadata, Some(&record));
            let found = python_package(&program).unwrap_or_else(|| panic!("{layout}"));
            assert_eq!(file_name(&found), "qclang-0.4.0.dist-info");

            let failure = check_not_from_pip(&program).unwrap_err();
            assert!(failure.reason.contains("pip installed"));
            assert!(failure.hints[0].contains("`pip install --upgrade qclang`"));
            assert!(failure.hints[1].contains("--force-reinstall"));
        }
    }

    #[test]
    fn a_program_that_pip_did_not_install_is_not() {
        let metadata = "lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        // Next to a package that has its program elsewhere, or that has none.
        for record in ["../../../other/qclang,sha256=x,9\n", "qclang/x.py,,\n", ""] {
            let (_dir, program) = installation("bin/qclang", metadata, Some(record));
            assert_eq!(python_package(&program), None, "{record:?}");
        }
        // Next to other packages.
        let other = "lib/python3.12/site-packages/qclang_tools-1.0.dist-info";
        let record = "../../../bin/qclang,,\n";
        let (_dir, program) = installation("bin/qclang", other, Some(record));
        assert_eq!(python_package(&program), None);
        // In ordinary folders.
        for program in ["qclang", "bin/qclang", "Scripts/qclang.exe", "a/b/c/qclang"] {
            let (_dir, program) = installation(program, "empty", None);
            assert_eq!(python_package(&program), None);
            assert!(check_not_from_pip(&program).is_ok());
        }
    }

    #[test]
    fn a_package_without_a_list_counts() {
        let metadata = "lib/python3/dist-packages/qclang-0.4.0.dist-info";
        let (_dir, program) = installation("bin/qclang", metadata, None);
        assert!(python_package(&program).is_some());
    }

    #[test]
    fn a_name_in_quotes_is_understood() {
        let metadata = "lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        let record = "\"../../../bin/qclang\",sha256=x,9\n";
        let (_dir, program) = installation("bin/qclang", metadata, Some(record));
        assert!(python_package(&program).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_program_from_pip_counts() {
        let metadata = "venv/lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        let record = "../../../bin/qclang,sha256=x,9\n";
        let (dir, program) = installation("venv/bin/qclang", metadata, Some(record));
        let link = dir.path().join("qclang");
        std::os::unix::fs::symlink(program, &link).unwrap();
        assert!(python_package(&link).is_some());
    }

    // -------------------------------------------------------------- GitHub

    /// A local server that gives one answer to each connection, in this order.
    struct Server {
        address: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    /// Close the connection without an answer.
    const BROKEN: &[u8] = b"";
    /// Say nothing for a while.
    const SILENT: &[u8] = b"silent";

    fn server(answers: Vec<Vec<u8>>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) > 0 {
                    request.push(byte[0]);
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let line = request.lines().next().unwrap_or_default().to_string();
                seen.lock().unwrap().push(line);
                if answer == SILENT {
                    std::thread::sleep(Duration::from_millis(900));
                } else {
                    let _ = stream.write_all(&answer);
                }
            }
        });
        Server { address, requests }
    }

    impl Server {
        fn github(&self) -> GitHub {
            let site = Site {
                api: self.address.clone(),
                downloads: format!("{}/download", self.address),
                hosts: &["127.0.0.1"],
                https: false,
                connect: Duration::from_secs(5),
                answer: Duration::from_millis(400),
                pauses: [Duration::from_millis(5); 2],
            };
            GitHub::at(site, |_| ()).unwrap()
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    fn answer(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let length = body.len();
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n"
        );
        [head.as_bytes(), body].concat()
    }

    fn ok(body: impl AsRef<[u8]>) -> Vec<u8> {
        answer("200 OK", "", body.as_ref())
    }

    fn sha256(bytes: &[u8]) -> String {
        format!("sha256:{:x}", Sha256::digest(bytes))
    }

    fn release(name: &str, digest: Option<String>) -> Release {
        Release {
            tag: "v9.9.9".to_string(),
            files: vec![(name.to_string(), digest)],
        }
    }

    // Archives with the text "new program" in `qclang.exe` or `qclang`; in `../qclang.exe` or
    // `../qclang`; and with a link `qclang` to `../other`.
    const ZIP: &str = "\
        504b03041400000000000000215c56a7de3c0b0000000b0000000a00000071636c616e672e6578656e65\
        772070726f6772616d504b010214001400000000000000215c56a7de3c0b0000000b0000000a00000000\
        0000000000000080010000000071636c616e672e657865504b0506000000000100010038000000330000\
        000000";
    const ZIP_OUTSIDE: &str = "\
        504b03041400000000000000215c56a7de3c0b0000000b0000000d0000002e2e2f71636c616e672e6578\
        656e65772070726f6772616d504b010214001400000000000000215c56a7de3c0b0000000b0000000d00\
        000000000000000000008001000000002e2e2f71636c616e672e657865504b050600000000010001003b\
        000000360000000000";
    const TAR: &str = "\
        1f8b080000000000020a2b4cce49cc4b67a029300002735353300d04e8b48181a131820d163737343662\
        503060a003282d2e492c025ac93032415e6ab94241517e7a51622ec3281805a360148c829103007b3bc7\
        5500080000";
    const TAR_OUTSIDE: &str = "\
        1f8b080000000000020ad3d3d32f4cce49cc4b67a01d300002735353300d04e8b48181a131820d163737\
        363165503060a003282d2e492c025ac93032415e6ab94241517e7a51622ec3281805a360148c82910300\
        519dd59600080000";
    const TAR_LINK: &str = "\
        1f8b080000000000020a2b4cce49cc4b67a029300002735353300d04e83426dbd0c0c4c09441c1484f4f\
        3fbf2423b588968e2b2d2e492c025acf300a46c1281805230b000057e8f3cb00060000";
    fn bytes(hex: &str) -> Vec<u8> {
        let digits = hex.as_bytes().chunks(2);
        digits
            .map(|d| u8::from_str_radix(std::str::from_utf8(d).unwrap(), 16).unwrap())
            .collect()
    }

    fn good_archive() -> Vec<u8> {
        bytes(if cfg!(windows) { ZIP } else { TAR })
    }

    #[test]
    fn a_release_is_downloaded_and_checked() {
        let Some(name) = ARCHIVE else { return };
        let archive = good_archive();
        let digest = sha256(&archive);
        let data = json!({ "tag_name": "v9.9.9", "assets": [
            { "name": "another file", "digest": null },
            { "name": name, "digest": digest },
        ]});
        let server = server(vec![ok(data.to_string()), ok(&archive)]);
        let github = server.github();
        let release = github.release("v9.9.9").unwrap();
        release.check().unwrap();
        let (dir, program) = github.download(&release).unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"new program");
        assert_eq!(program.file_name().unwrap(), PROGRAM);
        assert_eq!(
            server.requests(),
            [
                "GET /releases/tags/v9.9.9 HTTP/1.1".to_string(),
                format!("GET /download/v9.9.9/{name} HTTP/1.1"),
            ]
        );
        drop(dir);
        assert!(!program.parent().unwrap().exists());
    }

    #[test]
    fn a_wrong_checksum_stops_the_update_at_once() {
        let Some(name) = ARCHIVE else { return };
        let mut archive = good_archive();
        let digest = sha256(&archive);
        *archive.last_mut().unwrap() ^= 1;
        let server = server(vec![ok(&archive), ok(good_archive())]);
        let failure = server.github().download(&release(name, Some(digest)));
        let failure = failure.unwrap_err();
        assert!(failure.reason.contains("is damaged"), "{failure:?}");
        assert!(failure.hints[0].starts_with("expected "), "{failure:?}");
        // The second answer is right, but a wrong file is never a reason to try again.
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn a_release_without_a_clear_checksum_is_never_downloaded() {
        let Some(name) = ARCHIVE else { return };
        let digits = "0123456789abcdef".repeat(4);
        let server = server(vec![ok(good_archive())]);
        let github = server.github();
        for digest in [
            None,
            Some(String::new()),
            Some(digits.clone()),
            Some(format!("md5:{digits}")),
            Some("sha256:".to_string()),
            Some(format!("sha256:{}", &digits[1..])),
            Some(format!("sha256:{digits}0")),
            Some(format!("sha256:{}", digits.replace('f', "g"))),
            Some(format!("sha256: {}", &digits[1..])),
        ] {
            let release = release(name, digest);
            for failure in [
                release.check().unwrap_err(),
                github.download(&release).unwrap_err(),
            ] {
                let reason = format!("GitHub has no SHA-256 checksum for {name} of v9.9.9");
                assert_eq!(failure.reason, reason);
            }
        }
        let mut release = release(name, Some(format!("sha256:{digits}")));
        assert_eq!(release.checksum(name).unwrap(), digits);
        release.files.push((name.to_string(), None));
        let failure = github.download(&release).unwrap_err();
        assert!(failure.reason.contains("several files"), "{failure:?}");
        release.files.clear();
        let failure = github.download(&release).unwrap_err();
        assert!(failure.reason.contains("has no file"), "{failure:?}");
        assert!(server.requests().is_empty());
    }

    /// The same from the answer of GitHub on: the only request is the one for the release.
    #[test]
    fn github_has_to_list_a_checksum() {
        let Some(name) = ARCHIVE else { return };
        let digits = "0123456789abcdef".repeat(4);
        for file in [
            json!({ "name": name }),
            json!({ "name": name, "digest": null }),
            json!({ "name": name, "digest": 256 }),
            json!({ "name": name, "digest": [format!("sha256:{digits}")] }),
            json!({ "name": name, "digest": "" }),
            json!({ "name": name, "digest": digits }),
            json!({ "name": name, "digest": format!("sha512:{digits}{digits}") }),
            json!({ "name": name, "digest": format!("sha256:{}", &digits[1..]) }),
        ] {
            let data = json!({ "tag_name": "v9.9.9", "assets": [file] });
            let server = server(vec![ok(data.to_string()), ok(good_archive())]);
            let github = server.github();
            let release = github.release("v9.9.9").unwrap();
            for failure in [
                release.check().unwrap_err(),
                github.download(&release).unwrap_err(),
            ] {
                let reason = "GitHub has no SHA-256 checksum for ";
                assert!(failure.reason.starts_with(reason), "{file}: {failure:?}");
            }
            assert_eq!(server.requests(), ["GET /releases/tags/v9.9.9 HTTP/1.1"]);
        }
    }

    #[test]
    fn a_short_problem_gets_two_more_attempts() {
        let busy = || answer("503 Service Unavailable", "", b"");
        let half = || {
            let mut half = ok("[1, 2, 3]");
            half.truncate(half.len() - 4);
            half
        };
        for problem in [BROKEN.to_vec(), busy(), half()] {
            let text = String::from_utf8_lossy(&problem).into_owned();
            let first = server(vec![problem.clone(), problem.clone(), ok("[]")]);
            let found = first.github().releases();
            assert!(found.is_ok_and(|r| r.is_empty()), "{text}");
            assert_eq!(first.requests().len(), 3);

            let second = server(vec![problem.clone(), problem.clone(), problem, ok("[]")]);
            let failure = second.github().releases().unwrap_err();
            let known = ["was interrupted", "has a problem at the moment (503"];
            assert!(
                known.iter().any(|k| failure.reason.contains(k)),
                "{failure:?}"
            );
            assert_eq!(second.requests().len(), 3);
        }
    }

    #[test]
    fn other_problems_do_not() {
        for (problem, reason) in [
            (
                answer("404 Not Found", "", b""),
                "there is no release v9.9.9",
            ),
            (
                answer("403 Forbidden", "", b""),
                "refused the request (403 Forbidden)",
            ),
            (
                answer("429 Too Many Requests", "", b""),
                "only a few requests per hour",
            ),
            (SILENT.to_vec(), "no answer from GitHub within"),
            (ok("{}"), "incomplete description"),
            (ok("no JSON"), "incomplete description"),
            (
                ok(r#"{"tag_name": "v1.0.0", "assets": []}"#),
                "sent v1.0.0 instead of v9.9.9",
            ),
        ] {
            let server = server(vec![problem, ok("{}")]);
            let failure = server.github().release("v9.9.9").unwrap_err();
            assert!(failure.reason.contains(reason), "{failure:?}");
            assert_eq!(server.requests().len(), 1, "{reason}");
        }
        let server = server(vec![ok("{}")]);
        let failure = server.github().releases().unwrap_err();
        assert_eq!(failure.reason, "GitHub sent no list of releases");
    }

    #[test]
    fn the_limit_of_github_says_how_long_to_wait() {
        let refused = |status, headers: &[(&'static str, &str)]| {
            let headers = headers
                .iter()
                .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()));
            refused(status, &headers.collect(), 1_000)
        };
        let (forbidden, too_many) = (StatusCode::FORBIDDEN, StatusCode::TOO_MANY_REQUESTS);
        let used_up = ("x-ratelimit-remaining", "0");
        let failure = refused(forbidden, &[used_up, ("x-ratelimit-reset", "2500")]);
        assert!(failure.reason.contains("only a few requests per hour"));
        assert!(failure.hints[0].starts_with("try again in 25 minutes, or download it from https"));
        let failure = refused(too_many, &[("retry-after", "60")]);
        assert!(failure.hints[0].starts_with("try again in 1 minute,"));
        // A time that is over, and none at all.
        let failure = refused(forbidden, &[used_up, ("x-ratelimit-reset", "1")]);
        assert!(failure.hints[0].starts_with("try again in 1 minute,"));
        let failure = refused(too_many, &[]);
        assert!(failure.hints[0].starts_with("try again later,"));
        // Refused for another reason.
        let other = [
            ("x-ratelimit-remaining", "12"),
            ("x-ratelimit-reset", "2500"),
        ];
        let failure = refused(forbidden, &other);
        assert_eq!(failure.reason, "GitHub refused the request (403 Forbidden)");
        assert!(failure.hints.is_empty());
    }

    #[test]
    fn redirects_only_lead_to_github() {
        let target = server(vec![ok("[]")]);
        let to = |address: &str| {
            let location = format!("Location: {address}/there\r\n");
            server(vec![answer("302 Found", &location, b"")])
        };
        assert!(to(&target.address).github().releases().is_ok());
        assert_eq!(target.requests(), ["GET /there HTTP/1.1"]);

        // The same computer, but not one of the known names.
        let target = server(vec![ok("[]")]);
        let address = target.address.replace("127.0.0.1", "localhost");
        let failure = to(&address).github().releases().unwrap_err();
        assert!(
            failure.reason.contains("an unexpected address"),
            "{failure:?}"
        );
        assert!(failure.reason.contains(&address), "{failure:?}");
        assert!(target.requests().is_empty());
    }

    #[test]
    fn only_https_addresses_of_github_are_allowed() {
        let github = GitHub::new(|_| ()).unwrap();
        let allowed = |address: &str| {
            check_address(
                &Url::parse(address).unwrap(),
                github.site.hosts,
                github.site.https,
            )
            .is_ok()
        };
        assert!(allowed(&github.site.api) && allowed(&github.site.downloads));
        assert!(allowed(
            "https://release-assets.githubusercontent.com/a?b=c"
        ));
        assert!(allowed("https://github.com:443/a"));
        for address in [
            "http://github.com/a",
            "https://github.com:444/a",
            "https://github.com.example.org/a",
            "https://example.org/github.com",
            "https://github.com@example.org/a",
            "https://raw.githubusercontent.com/a",
            "https://140.82.121.4/a",
            "file:///github.com/a",
            "ftp://github.com/a",
        ] {
            assert!(!allowed(address), "{address}");
        }
        // Without HTTPS there is not even a connection.
        let server = server(vec![ok("[]")]);
        assert!(github.get(&server.address).is_err());
        assert!(server.requests().is_empty());
    }

    #[test]
    fn only_versions_become_a_part_of_an_address() {
        assert_eq!(version_tag("0.4.0").unwrap(), "v0.4.0");
        assert_eq!(version_tag("v10.20.30").unwrap(), "v10.20.30");
        assert_eq!(version_tag("v1.0.0-rc.1").unwrap(), "v1.0.0-rc.1");
        for version in [
            "",
            "v",
            "latest",
            "1.0",
            "1.0.0.0",
            "1..0",
            "vv1.0.0",
            "1.0.0-",
            "1.0.0/..",
            "../../x",
            "1.0.0-a/b",
            "1.0.0-a?b",
            "1.0.0-a%2f",
            "1.0.0 ",
            "-1.0.0",
            "1.0.x",
        ] {
            let failure = version_tag(version).unwrap_err();
            assert!(failure.reason.contains("is not a version"), "{version}");
        }
    }

    #[test]
    fn only_the_program_leaves_the_archive() {
        let outer = tempfile::tempdir().unwrap();
        let other = outer.path().join("other");
        fs::write(&other, "another file").unwrap();
        let mut archives = vec![
            ("a.zip", "qclang.exe", ZIP_OUTSIDE),
            ("a.tar.gz", "qclang", TAR_OUTSIDE),
        ];
        archives.retain(|(_, program, _)| *program == PROGRAM);
        if cfg!(unix) {
            archives.push(("b.tar.gz", PROGRAM, TAR_LINK));
        }
        for (i, (name, _, hex)) in archives.into_iter().enumerate() {
            let dir = outer.path().join(format!("{i}"));
            fs::create_dir(&dir).unwrap();
            assert!(extract(name, &bytes(hex), &dir).is_err());
            assert!(!outer.path().join(PROGRAM).exists());
            assert_eq!(fs::read_to_string(&other).unwrap(), "another file");
        }
    }

    #[test]
    fn old_programs_are_recognized_by_their_whole_name() {
        let random = "abcdefghijklmnopqrstuvwxyzabcdef";
        let old = |file: &str| is_old_program(file, "qclang");
        assert!(old(&format!(".qclang.{random}.__relocated__.exe")));
        assert!(old(&format!(".qclang.{random}.__selfdelete__.exe")));
        for file in [
            // This one becomes the new program.
            format!(".qclang.{random}.__temp__.exe"),
            format!(".other.{random}.__relocated__.exe"),
            format!("qclang.{random}.__relocated__.exe"),
            format!(".qclang.{random}.__relocated__.exe.txt"),
            format!(".qclang.{}.__relocated__.exe", &random[1..]),
            format!(".qclang.{}.__relocated__.exe", random.to_uppercase()),
            ".qclang.__relocated__.exe".to_string(),
            "qclang.exe".to_string(),
        ] {
            assert!(!old(&file), "{file}");
        }
    }

    #[test]
    fn only_old_programs_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        let random = "abcdefghijklmnopqrstuvwxyzabcdef";
        let old = path(&format!(".qclang.{random}.__relocated__.exe"));
        let folder = path(&format!(".qclang.{random}.__selfdelete__.exe"));
        fs::write(&old, "old").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("file"), "x").unwrap();
        fs::write(path("qclang.exe"), "current").unwrap();
        remove_old_programs(dir.path(), "qclang");
        assert!(!old.exists());
        assert!(folder.join("file").exists() && path("qclang.exe").exists());
        remove_old_programs(&path("no such folder"), "qclang");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(path("qclang.exe"), &old).unwrap();
            remove_old_programs(dir.path(), "qclang");
            assert!(fs::symlink_metadata(&old).is_ok() && path("qclang.exe").exists());
        }
    }
}
