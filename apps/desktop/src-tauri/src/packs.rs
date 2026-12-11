use crate::{process_guard, runtime, with_store, AppStore};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tauri::{AppHandle, Manager};

#[derive(Deserialize, Serialize)]
struct Pack {
    id: String,
    name: String,
    bytes: u64,
    sha256: String,
    url: String,
    license: String,
}
#[derive(Deserialize)]
struct Catalog {
    packs: Vec<Pack>,
}

fn catalog() -> Result<Catalog, String> {
    serde_json::from_str(include_str!("../../../../models/catalog.json")).map_err(|e| e.to_string())
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("model-packs");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn check(pack: &Pack, dir: &Path) -> Result<(), String> {
    if pack.id != "smollm2-360m-instruct" {
        return Err("Awaiting engine qualification".into());
    }
    if std::mem::size_of::<usize>() < 8 {
        return Err("Requires a 64-bit computer".into());
    }
    let (_, available) = process_guard::memory_status()?;
    if available < pack.bytes + (768 << 20) {
        return Err("Insufficient available memory".into());
    }
    let retained = fs::metadata(dir.join(format!("{}.partial", pack.sha256)))
        .map(|m| m.len())
        .unwrap_or(0);
    if !dir.join(format!("{}.gguf", pack.sha256)).is_file()
        && fs2::available_space(dir).map_err(|e| e.to_string())?
            < pack.bytes.saturating_sub(retained) + (64 << 20)
    {
        return Err("Insufficient free disk space".into());
    }
    Ok(())
}

#[tauri::command]
pub fn model_catalog(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    let dir = root(&app)?;
    Ok(catalog()?
        .packs
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id, "name": p.name, "bytes": p.bytes, "reason": check(p, &dir).err()
            })
        })
        .collect())
}

#[tauri::command]
pub async fn install_pack(app: AppHandle, id: String) -> Result<i64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<runtime::Runtime>();
        let lease = runtime.acquire()?;
        let p = catalog()?.packs.into_iter().find(|p| p.id == id).ok_or("Unknown model")?;
        let dir = root(&app)?;
        check(&p, &dir)?;
        let partial = dir.join(format!("{}.partial", p.sha256));
        let target = dir.join(format!("{}.gguf", p.sha256));
        if !target.is_file() {
            let curl = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?)
                .join("System32").join("curl.exe");
            let status = Command::new(curl).args(["--disable", "--fail", "--location", "--proto", "=https",
                "--proto-redir", "=https", "--connect-timeout", "20", "--speed-time", "60", "--speed-limit", "1",
                "--continue-at", "-", "--max-filesize", &p.bytes.to_string(), "--output"])
                .arg(&partial).arg(&p.url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .status().map_err(|e| e.to_string())?;
            if !status.success() { return Err("Download interrupted. Retry to resume.".into()); }
            let (bytes, sha) = runtime::fingerprint(&partial)?;
            if bytes as u64 != p.bytes || sha != p.sha256 {
                fs::remove_file(&partial).map_err(|e|e.to_string())?;
                return Err("Model checksum mismatch".into());
            }
            fs::rename(&partial, &target).map_err(|e|e.to_string())?;
        }
        let path = target.to_str().ok_or("Invalid model path")?.to_string();
        let model = localmind_storage::runtime::Model { id:0, name:p.name, bytes:p.bytes as i64, sha256:p.sha256, path };
        let response = runtime::generate(&app, &model, "<|im_start|>user\nWhat is two plus two? Answer with a numeral.<|im_end|>\n<|im_start|>assistant\n", &lease.flag)?;
        if !response.split(|c:char| !c.is_alphanumeric()).any(|s|s=="4") {
            return Err("Model trial failed. Previous selection retained.".into());
        }
        with_store(app.state::<AppStore>(), |db|db.register_model(&model.name,&model.path,model.bytes,&model.sha256))
    }).await.map_err(|e|e.to_string())?
}
