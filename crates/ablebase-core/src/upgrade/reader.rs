//! Only the exact, published v0.2.2 executable and runtime may run.
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(super) const VERSION: &str = "0.2.2";
#[cfg(windows)]
const FILES: [&str; 4] = [
    "ablebase.exe",
    "0d587ab6676279d538dc10e40a1c83b92bdbdf405ee4be9c269acebae7e2105b",
    "onnxruntime.dll",
    "b95efb2113b603bbbf3f191061c5516a871ed546893c820e4f3b7b6c358dbf2a",
];
#[cfg(target_os = "macos")]
const FILES: [&str; 4] = [
    "ablebase",
    "2cc1648c2bf9dfa89a357715708bfecb6f8be7840d9bf576f3fc9fc9385ec59a",
    "libonnxruntime.dylib",
    "0db33e160224e480c17932799d1dfaea59853b8e722b57bf61932c87e03586f0",
];
#[cfg(not(any(windows, target_os = "macos")))]
const FILES: [&str; 4] = [
    "ablebase",
    "8344bfe6b0e2a1af5528da3ebf672762d17527d6923e21dedb093d1f52f8d474",
    "libonnxruntime.so",
    "d132535d051344ff5c64c9c200004150559049a81ed330eb4422c1962fb6b7e4",
];

pub(super) fn retained() -> PathBuf {
    crate::app_state_path()
        .with_file_name("recovery")
        .join(VERSION)
        .join(FILES[0])
}
pub(super) fn manifest() -> Value {
    json!({"version":VERSION,"executable":FILES[0],"sha256":FILES[1],"runtime":FILES[2],"runtime_sha256":FILES[3]})
}

fn verify_files(bin: &Path) -> Result<()> {
    for (file, hash) in [
        (bin.to_owned(), FILES[1]),
        (bin.with_file_name(FILES[2]), FILES[3]),
    ] {
        if !file.is_file() || checksum(&file)? != hash {
            return Err(invalid(format!(
                "missing or incorrect v{VERSION} file: {}",
                file.display()
            )));
        }
    }
    Ok(())
}
fn stage(src: &Path, dir: &Path) -> Result<PathBuf> {
    verify_files(src)?;
    let exe = dir.join(FILES[0]);
    fs::copy(src, &exe).map_err(io)?;
    fs::copy(src.with_file_name(FILES[2]), dir.join(FILES[2])).map_err(io)?;
    verify_files(&exe)?;
    Ok(exe)
}

/// Preserve only the last compatible version. Never overwrite an existing recovery kit.
pub fn retain_reader(path: &Path) -> Result<Option<PathBuf>> {
    if !path.is_file() || checksum(path)? != FILES[1] {
        return Ok(None);
    }
    let target = retained();
    let dir = target.parent().unwrap();
    if !dir.try_exists().map_err(io)? {
        let parent = dir.parent().unwrap();
        fs::create_dir_all(parent).map_err(io)?;
        let temp = private_dir(parent)?;
        stage(path, temp.path())?;
        fs::rename(temp.path(), dir).map_err(io)?;
    }
    verify_files(&target)?;
    Ok(Some(target))
}

pub(super) fn exercise(src: &Path, file: &Path, work: &Path) -> Result<PathBuf> {
    let dir = work.join("reader");
    fs::create_dir(&dir).map_err(io)?;
    let bin = stage(src, &dir)?;
    let test = private_dir(work)?;
    let copy = test.path().join("disposable.db");
    fs::copy(file, &copy).map_err(io)?;
    let command = || {
        let mut cmd = Command::new(&bin);
        cmd.current_dir(&dir)
            .env("ABLEBASE_LEXICAL_ONLY", "1")
            .env_remove("ABLEBASE_DB");
        for key in [
            "HOME",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "USERPROFILE",
        ] {
            cmd.env(key, test.path());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd
    };
    let version = command().arg("--version").output().map_err(io)?;
    if !version.status.success()
        || String::from_utf8_lossy(&version.stdout).trim() != "ablebase 0.2.2"
    {
        return Err(invalid("previous CLI version check failed"));
    }
    let mut child = command()
        .arg("--db")
        .arg(&copy)
        .arg("json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(io)?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"schema_version":2,"command":"entity.list","params":{"kind":"experience"}}"#,
        )
        .map_err(io)?;
    let output = child.wait_with_output().map_err(io)?;
    if !output.status.success() || serde_json::from_slice::<Value>(&output.stdout)?["ok"] != true {
        return Err(invalid("previous CLI cannot open a copy of the snapshot"));
    }
    Ok(bin)
}
