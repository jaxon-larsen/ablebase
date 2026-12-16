// These platforms support redirecting the host state and model cache to the test directory.
#![cfg(any(windows, target_os = "linux"))]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use ablebase_core::App;
use serde_json::{json, Value};

const JOB: &str = "job/demo-data-engineer";
const SNAPSHOT: &str = "models--jinaai--jina-reranker-v1-turbo-en/snapshots/test";

struct Cli {
    root: tempfile::TempDir,
}

impl Cli {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn seed(&self) {
        let mut app = App::open(Some(&self.root.path().join("library.db"))).unwrap();
        for line in include_str!("../../../fixtures/demo/seed.jsonl").lines() {
            if !line.trim().is_empty() {
                app.handle(serde_json::from_str(line).unwrap()).unwrap();
            }
        }
    }

    fn cache(&self) -> std::path::PathBuf {
        self.root.path().join("ablebase/models/fastembed")
    }

    fn start(&self, command: &str, params: Value, env: &[(&str, &str)]) -> Child {
        let root = self.root.path();
        let mut child = Command::new(env!("CARGO_BIN_EXE_ablebase"));
        for key in [
            "HF_HOME",
            "ABLEBASE_SEMANTIC",
            "ABLEBASE_LEXICAL_ONLY",
            "ABLEBASE_MODEL_CACHE",
            "FASTEMBED_CACHE_DIR",
            "HF_TOKEN",
        ] {
            child.env_remove(key);
        }
        let mut child = child
            .env("LOCALAPPDATA", root)
            .env("XDG_DATA_HOME", root)
            .env("HF_ENDPOINT", "http://127.0.0.1:9")
            .env("NO_PROXY", "127.0.0.1")
            .envs(env.iter().copied())
            .arg("--db")
            .arg(root.join("library.db"))
            .arg("json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        serde_json::to_writer(
            child.stdin.take().unwrap(),
            &json!({
                "schema_version": 2,
                "command": command,
                "params": params,
            }),
        )
        .unwrap();
        child
    }

    fn call(&self, command: &str) -> Value {
        success(self.start(command, json!({}), &[]))
    }

    fn score(&self, env: &[(&str, &str)]) -> Value {
        success(self.start("score", json!({"job_id": JOB, "accept_matches": true}), env))
    }
}

fn response(child: Child) -> Value {
    let output = child.wait_with_output().unwrap();
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)))
}

fn success(child: Child) -> Value {
    let response = response(child);
    assert_eq!(response["ok"], true, "{response}");
    response["result"].clone()
}

fn error(child: Child) -> String {
    let response = response(child);
    assert_eq!(response["ok"], false, "{response}");
    response["error"]["message"].as_str().unwrap().to_owned()
}

fn assert_quiet_lexical(score: &Value) {
    assert_eq!(score["engine"], "local-heuristic", "{score}");
    assert!(!score["fit_summary"]
        .as_str()
        .unwrap()
        .contains("Lexical-only fallback"));
    assert!(
        score["warnings"].as_array().is_none_or(Vec::is_empty),
        "{score}"
    );
}

fn corrupt_snapshot(cache: &Path) -> std::path::PathBuf {
    let snapshot = cache.join(SNAPSHOT);
    fs::create_dir_all(snapshot.join("onnx")).unwrap();
    let weights = snapshot.join("onnx/model_uint8.onnx");
    fs::write(&weights, b"corrupt cached weights").unwrap();
    for name in [
        "tokenizer.json",
        "config.json",
        "special_tokens_map.json",
        "tokenizer_config.json",
    ] {
        fs::write(snapshot.join(name), b"{}").unwrap();
    }
    weights
}

/// Hold one Hub request until the test changes host state, then simulate an outage.
fn offline_hub() -> (String, Receiver<()>, Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (requested, received) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        for line in BufReader::new(&stream).lines() {
            if line.unwrap().is_empty() {
                break;
            }
        }
        requested.send(()).unwrap();
        let _ = resume.recv_timeout(Duration::from_secs(15));
        stream
            .write_all(
                b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
    });
    (url, received, release)
}

#[test]
fn default_off_is_quiet_and_overrides_have_precedence() {
    let cli = Cli::new();
    cli.seed();
    assert_eq!(cli.call("embed.status")["enabled"], false);
    assert_quiet_lexical(&cli.score(&[]));
    let pack = success(cli.start("pack", json!({"job_id": JOB, "accept_matches": true}), &[]));
    assert!(!pack.to_string().contains("Lexical-only fallback"));
    assert!(error(cli.start("embed.preflight", json!({}), &[])).contains("disabled"));
    assert!(!cli.cache().exists());

    let semantic = [("ABLEBASE_SEMANTIC", "1")];
    let forced = success(cli.start("embed.status", json!({}), &semantic));
    assert_eq!(forced["enabled"], true);
    assert_eq!(forced["saved_enabled"], false);
    assert_eq!(forced["override_reason"], "ABLEBASE_SEMANTIC");
    assert!(cli
        .score(&semantic)
        .to_string()
        .contains("not completely cached"));

    let both = [("ABLEBASE_SEMANTIC", "1"), ("ABLEBASE_LEXICAL_ONLY", "1")];
    let forced = success(cli.start("embed.status", json!({}), &both));
    assert_eq!(forced["enabled"], false);
    assert_eq!(forced["override_reason"], "ABLEBASE_LEXICAL_ONLY");
    assert_quiet_lexical(&cli.score(&both));
    assert_eq!(cli.call("embed.status")["saved_enabled"], false);
    assert!(!cli.cache().exists());
}

#[test]
fn retry_attempts_a_fresh_download_without_discarding_a_bad_snapshot_on_failure() {
    let cli = Cli::new();
    cli.seed();
    assert!(
        error(cli.start("embed.enable", json!({"tier": "medium"}), &[]))
            .contains("not yet available")
    );
    let enabled = success(cli.start("embed.enable", json!({"tier": "lightweight"}), &[]));
    assert_eq!(enabled["saved_enabled"], true);
    assert_eq!(enabled["tier"], "lightweight");
    assert!(
        error(cli.start("embed.preflight", json!({"tier": "lightweight"}), &[]))
            .contains("download")
    );
    let weights = corrupt_snapshot(&cli.cache());
    assert!(cli.score(&[]).to_string().contains("checksum mismatch"));

    let (url, request, release) = offline_hub();
    let worker = cli.start("embed.preflight", json!({}), &[("HF_ENDPOINT", &url)]);
    request
        .recv_timeout(Duration::from_secs(15))
        .expect("Retry requests fresh files");
    release.send(()).unwrap();
    let failure = error(worker);
    assert!(
        failure.contains("checksum mismatch") && failure.contains("Repair failed"),
        "{failure}"
    );
    assert_eq!(fs::read(weights).unwrap(), b"corrupt cached weights");
    assert_eq!(cli.call("embed.status")["saved_enabled"], true);
}

#[test]
fn disable_invalidates_an_inflight_worker_and_delete_respects_the_cache_lock() {
    let cli = Cli::new();
    cli.seed();
    cli.call("embed.enable");
    let (url, request, release) = offline_hub();
    let worker = cli.start("embed.preflight", json!({}), &[("HF_ENDPOINT", &url)]);
    request.recv_timeout(Duration::from_secs(15)).unwrap();
    let weights = corrupt_snapshot(&cli.cache());
    let score = cli.score(&[]);
    assert!(score.to_string().contains("checksum mismatch"), "{score}");
    assert_eq!(cli.call("embed.disable")["enabled"], false);
    assert!(error(cli.start("embed.delete", json!({}), &[])).contains("in progress"));
    assert!(weights.is_file());
    cli.call("embed.enable");
    release.send(()).unwrap();
    let msg = error(worker);
    assert!(
        msg.contains("during model preparation"),
        "expected invalidation during model preparation, got: {msg}"
    );
    assert_eq!(cli.call("embed.status")["ready"], false);
    cli.call("embed.disable");
    assert_eq!(cli.call("embed.delete")["cached"], false);
    assert!(!weights.exists());
}

#[test]
fn cache_only_score_and_delete_leave_custom_cache_untouched() {
    let cli = Cli::new();
    cli.seed();
    let cache = cli.root.path().join("custom");
    let weights = corrupt_snapshot(&cache);
    for key in ["ABLEBASE_MODEL_CACHE", "FASTEMBED_CACHE_DIR"] {
        let custom = [(key, cache.to_str().unwrap())];
        let score = cli.score(&[custom[0], ("ABLEBASE_SEMANTIC", "1")]);
        assert!(score.to_string().contains("checksum mismatch"), "{score}");
        assert!(error(cli.start("embed.delete", json!({}), &custom)).contains("custom model cache"));
        assert!(!cache.join(".ablebase.lock").exists());
        assert_eq!(fs::read(&weights).unwrap(), b"corrupt cached weights");
    }
}
