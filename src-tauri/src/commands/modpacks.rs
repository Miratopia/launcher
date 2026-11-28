use crate::commands::accounts::{display_account, display_active_account, get_active_account};
use crate::commands::settings::get_modpack_settings;
use crate::utils::vault::VaultState;
use lighty_launcher::loaders::Mods;
use lighty_launcher::prelude::*;
use lighty_launcher::Loader;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use tauri::{Emitter, State};
use super::launch_control::{relay_launch_events, LaunchRequest, LAUNCHES};
use crate::types::{LaunchStatus, LaunchStatusPayload};

#[cfg(target_os = "windows")]
const FOLDER_OPENER: &str = "explorer";
#[cfg(target_os = "macos")]
const FOLDER_OPENER: &str = "open";
#[cfg(target_os = "linux")]
const FOLDER_OPENER: &str = "xdg-open";

fn extract_sha1_mismatch_path(error: &str) -> Option<String> {
    const MARKER: &str = "SHA1 mismatch for downloaded file: ";
    let start = error.find(MARKER)? + MARKER.len();
    let tail = &error[start..];
    let end = tail.find('"').unwrap_or(tail.len());
    let path = tail[..end].trim();

    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

fn normalize_loader_version(loader: &Loader, version: &str, minecraft_version: &str) -> String {
    // Certains anciens modpacks stockent NeoForge comme "<mc_version>-<loader_version>".
    // Le backend lighty reconstruit déjà la partie MC, ce qui crée un doublon
    // ("1.20.1-1.20.1-47.1.79"). On retire donc ce préfixe pour NeoForge.
    if matches!(loader, Loader::NeoForge) {
        let prefix = format!("{minecraft_version}-");
        if let Some(stripped) = version.strip_prefix(&prefix) {
            return stripped.to_string();
        }
    }

    version.to_string()
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftModpackInfo {
    pub version: String,
    pub recommended_memory: u32,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LoaderModpackInfo {
    #[serde(rename = "type")]
    pub loader_type: String,
    pub version: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileModpackInfo {
    pub url: String,
    pub path: String,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, rename = "default")]
    pub default_enabled: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModpackInfo {
    pub id: String,
    pub name: String,
    #[serde(rename = "default")]
    pub default_modpack: bool,
    pub description: String,
    pub hidden: bool,

    #[serde(rename = "minecraft")]
    pub minecraft_info: MinecraftModpackInfo,

    #[serde(rename = "loaders")]
    pub modloader_info: Vec<LoaderModpackInfo>,

    #[serde(rename = "files")]
    pub files_info: Vec<FileModpackInfo>,

    #[serde(default)]
    pub whitelist: Option<Vec<String>>,

    #[serde(rename = "ignoredFiles", default)]
    pub ignored_files: Option<Vec<String>>,
}

#[tauri::command]
pub fn open_modpacks_folder() -> Result<(), String> {
    let launcher_dir = AppState::get_project_dirs();
    let data_path = launcher_dir.data_dir();

    // Créer le dossier s'il n'existe pas
    if !data_path.exists() {
        std::fs::create_dir_all(&data_path)
            .map_err(|e| format!("Failed to create data folder: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(FOLDER_OPENER)
            .arg(&data_path)
            .spawn()
            .map_err(|e| format!("Failed to open data folder: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new(FOLDER_OPENER)
            .arg(&data_path)
            .spawn()
            .map_err(|e| format!("Failed to open data folder: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new(FOLDER_OPENER)
            .arg(&data_path)
            .spawn()
            .map_err(|e| format!("Failed to open data folder: {}", e))?;
    }
    Ok(())
}

/// Remove the contents of each modpack directory, preserving entries listed in
/// `config.ignored_files` from the remote `launcher.json`, plus each modpack's
/// `ignoredFiles` from its `modpack.json` (instance folders are named after `id`).
#[tauri::command]
pub async fn delete_all_modpacks() -> Result<(), String> {
    let url = "https://raw.githubusercontent.com/tacxtv/miratopia-launcher/refs/heads/config/launcher.json";
    let json: Value = reqwest::get(url)
        .await
        .map_err(|e| format!("Failed to download launcher.json: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse launcher.json: {}", e))?;

    let config = json.get("config").ok_or("No config found")?;
    let global_ignored: Vec<String> = config
        .get("ignored_files")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let modpack_names: Vec<String> = config
        .get("modpacks")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let handles: Vec<_> = modpack_names
        .iter()
        .map(|name| {
            let name = name.clone();
            tokio::spawn(async move { fetch_modpack_info(&name).await })
        })
        .collect();

    let mut ignored_by_instance_id: HashMap<String, Vec<String>> = HashMap::new();
    for (handle, name) in handles.into_iter().zip(&modpack_names) {
        match handle.await {
            Ok(Ok(info)) => {
                if let Some(files) = info.ignored_files.filter(|f| !f.is_empty()) {
                    ignored_by_instance_id.insert(info.id, files);
                }
            }
            Ok(Err(e)) => tracing::warn!(
                modpack = %name,
                error = %e,
                "Could not fetch modpack.json for ignoredFiles merge"
            ),
            Err(e) => tracing::warn!(
                modpack = %name,
                error = %e,
                "Task failed while fetching modpack.json for ignoredFiles"
            ),
        }
    }

    let launcher_dir = AppState::get_project_dirs();
    let data_path = launcher_dir.data_dir();

    if !data_path.exists() {
        tracing::info!("Modpacks data directory does not exist, nothing to delete");
        return Ok(());
    }

    let entries = std::fs::read_dir(&data_path)
        .map_err(|e| format!("Failed to read data directory: {}", e))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            let instance_id = entry.file_name().to_string_lossy().into_owned();
            let mut merged = global_ignored.clone();
            if let Some(extra) = ignored_by_instance_id.get(&instance_id) {
                merged.extend(extra.iter().cloned());
            }
            clean_modpack_dir(&path, &merged)?;
            tracing::info!("Cleaned modpack directory: {:?}", path);
        }
    }

    tracing::info!("All modpacks cleaned from {:?}", data_path);
    Ok(())
}

fn clean_modpack_dir(
    modpack_path: &std::path::Path,
    ignored_files: &[String],
) -> Result<(), String> {
    let entries = std::fs::read_dir(modpack_path)
        .map_err(|e| format!("Failed to read '{}': {}", modpack_path.display(), e))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if ignored_files.iter().any(|f| f == name_str.as_ref()) {
            tracing::info!("Preserving: {:?}", entry.path());
            continue;
        }

        let path = entry.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| format!("Failed to delete '{}': {}", path.display(), e))?;
        } else {
            std::fs::remove_file(&path)
                .map_err(|e| format!("Failed to delete '{}': {}", path.display(), e))?;
        }
    }

    Ok(())
}

async fn fetch_modpack_info(name: &str) -> Result<ModpackInfo, String> {
    let url = format!(
        "https://raw.githubusercontent.com/tacxtv/miratopia-launcher/refs/heads/config/modpacks/{}/modpack.json",
        name,
    );
    let info = reqwest::get(&url)
        .await
        .map_err(|e| format!("Failed to download modpack info from {}: {}", url, e))?
        .json::<ModpackInfo>()
        .await
        .map_err(|e| format!("Failed to parse modpack JSON from {}: {}", url, e))?;
    Ok(info)
}

#[tauri::command]
pub async fn list_modpacks(state: State<'_, VaultState>) -> Result<Vec<ModpackInfo>, String> {
    let profile_name = display_active_account(state.clone())
        .await
        .map_err(|e| format!("Failed to get active account: {}", e))?
        .ok_or_else(|| "No active profile".to_string())?
        .username;

    let url = "https://raw.githubusercontent.com/tacxtv/miratopia-launcher/refs/heads/config/launcher.json";
    let json: Value = reqwest::get(url)
        .await
        .map_err(|e| format!("Failed to download launcher.json: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse launcher.json: {}", e))?;

    let config = json.get("config").ok_or("No config found")?;
    let modpacks = config
        .get("modpacks")
        .and_then(|v| v.as_array())
        .ok_or("No modpacks array found")?;

    let profile = display_account(state, &profile_name)
        .await
        .map_err(|e| format!("Failed to get account: {}", e))?
        .ok_or_else(|| "Profile not found".to_string())?;
    let username = profile.username.to_lowercase();

    let mut allowed_names = Vec::new();
    for modpack in modpacks {
        let whitelisted = modpack
            .get("whitelisted")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let whitelist = modpack.get("whitelist").and_then(|v| v.as_array());
        let is_in_whitelist = whitelist.map_or(true, |arr| {
            arr.is_empty()
                || arr.iter().any(|u| {
                    u.as_str()
                        .map(|value| value.trim().to_lowercase() == username)
                        .unwrap_or(false)
                })
        });
        if whitelisted && is_in_whitelist || !whitelisted {
            if let Some(name) = modpack.get("name").and_then(|v| v.as_str()) {
                allowed_names.push(name.to_string());
            }
        }
    }

    let handles: Vec<_> = allowed_names
        .iter()
        .map(|name| {
            let name = name.clone();
            tokio::spawn(async move { fetch_modpack_info(&name).await })
        })
        .collect();

    let mut result = Vec::with_capacity(handles.len());
    for (handle, name) in handles.into_iter().zip(&allowed_names) {
        match handle.await {
            Ok(Ok(info)) => result.push(info),
            Ok(Err(e)) => tracing::warn!(modpack = %name, error = %e, "Skipping modpack"),
            Err(e) => tracing::warn!(modpack = %name, error = %e, "Skipping modpack (task failed)"),
        }
    }

    Ok(result)
}

#[tauri::command]
pub async fn start_modpack(
    app_handle: tauri::AppHandle,
    state: State<'_, VaultState>,
    event_bus: State<'_, EventBus>,
    modpack_name: String,
) -> Result<String, String> {
    let session = LAUNCHES.begin(&modpack_name)?;
    let launch_bus = EventBus::new(1000);
    let events = launch_bus.subscribe();
    let shared_bus = event_bus.inner().clone();
    let (stop_relay, relay_stopped) = tokio::sync::oneshot::channel();
    let relay = tokio::spawn(relay_launch_events(events, shared_bus, relay_stopped));

    let result = {
        let launch = run_modpack(&app_handle, state, &launch_bus, &modpack_name, &session.request);
        tokio::pin!(launch);
        tokio::select! {
            biased;
            _ = session.request.cancelled() => None,
            result = &mut launch => Some(result),
        }
    }; // La future est détruite ici : les téléchargements/processors sont annulés.

    let result = match result {
        Some(result) => result,
        None => session.request.stop_instance(&launch_bus).await
            .map(|()| "Lancement annulé".to_string()),
    };
    let _ = stop_relay.send(());
    if let Err(error) = relay.await {
        tracing::warn!(%error, "Le relais des événements de lancement a été interrompu");
    }
    let (status, phase) = match &result {
        Ok(message) => (LaunchStatus::Exited, message.clone()),
        Err(error) => {
            tracing::error!(instance = %modpack_name, %error, "Échec du lancement");
            (LaunchStatus::Failed, error.clone())
        }
    };
    let _ = app_handle.emit("lighty://launch-status", LaunchStatusPayload {
        status,
        phase,
        instance_name: modpack_name,
        pid: 0,
    });
    session.finish(result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

async fn run_modpack(
    app_handle: &tauri::AppHandle,
    state: State<'_, VaultState>,
    event_bus: &EventBus,
    modpack_name: &str,
    request: &LaunchRequest,
) -> Result<String, String> {
    let mut instance_events = event_bus.subscribe();
    let launcher_dir = AppState::get_project_dirs();

    let settings = get_modpack_settings(app_handle, modpack_name);
    tracing::info!(instance = %modpack_name, "Préparation du modpack");

    let profile = get_active_account(state.clone())
        .await
        .map_err(|e| format!("Failed to get active account: {}", e))?
        .ok_or_else(|| "No active profile".to_string())?;

    tracing::info!("Authentification du compte terminée");

    let modpack_url = format!(
        "https://raw.githubusercontent.com/tacxtv/miratopia-launcher/refs/heads/config/modpacks/{}/modpack.json",
        modpack_name,
    );
    let modpack = reqwest::get(&modpack_url)
        .await
        .map_err(|e| {
            let msg = format!("Failed to download modpack from {}: {}", modpack_url, e);
            tracing::error!(%msg);
            msg
        })?
        .json::<ModpackInfo>()
        .await
        .map_err(|e| {
            let msg = format!("Failed to parse modpack JSON from {}: {}", modpack_url, e);
            tracing::error!(%msg);
            msg
        })?;

    let loader_type = match modpack
        .modloader_info
        .get(0)
        .map(|m| m.loader_type.as_str())
    {
        Some("fabric") => Loader::Fabric,
        Some("forge") => Loader::Forge,
        Some("neoforge") => Loader::NeoForge,
        Some("quilt") => Loader::Quilt,
        _ => {
            return Err(format!(
                "Unknown loader type in modpack: {:?}",
                modpack
                    .modloader_info
                    .get(0)
                    .map(|m| m.loader_type.as_str())
            ))
        }
    };

    tracing::info!(instance = %modpack.id, "Démarrage du modpack");

    let normalized_loader_version = normalize_loader_version(
        &loader_type,
        modpack
            .modloader_info
            .get(0)
            .map(|m| m.version.as_str())
            .expect("Modloader version is required"),
        modpack.minecraft_info.version.as_str(),
    );

    let mut instance = VersionBuilder::new(
        &modpack.id,
        loader_type.clone(),
        normalized_loader_version.as_str(),
        modpack.minecraft_info.version.as_str(),
        launcher_dir,
    );

    let enabled_optional: std::collections::HashSet<String> = settings
        .optional_files
        .clone()
        .unwrap_or_default()
        .into_iter()
        .collect();

    // Les fichiers situés dans `mods/` doivent passer par `with_mods` car
    // l'étape 3c du launcher (`cleanup_unauthorized_files_step3c`) supprime
    // automatiquement tout fichier dans `mods/` qui n'est pas listé dans
    // `version_data.mods`. Les autres fichiers (shaderpacks, resourcepacks,
    // configs, etc.) passent par `with_files` puisque ces dossiers ne sont
    // pas concernés par le nettoyage.
    let mut mods = Vec::new();
    let mut files = Vec::new();
    for file in &modpack.files_info {
        if file.optional && !enabled_optional.contains(&file.path) {
            continue;
        }
        if file.hash.is_none() {
            tracing::warn!(
                "Missing hash for file '{}'; continuing without sha1 verification",
                file.path
            );
        }
        if let Some(stripped) = file.path.strip_prefix("mods/") {
            mods.push(Mods {
                name: file.path.clone(),
                path: Some(stripped.to_string()),
                url: Some(file.url.clone()),
                sha1: file.hash.clone(),
                size: file.size,
            });
        } else {
            files.push(Mods {
                name: file.path.clone(),
                path: Some(file.path.clone()),
                url: Some(file.url.clone()),
                sha1: file.hash.clone(),
                size: file.size,
            });
        }
    }

    if !mods.is_empty() {
        instance = instance.with_mods(mods);
    }
    if !files.is_empty() {
        instance = instance.with_files(files);
    }

    // Vide le cache de métadonnées du loader avant le lancement.
    //
    // `lighty-launcher` mémorise (TTL ~1h, statique partagé par tout le
    // processus, voir `ManifestRepository`) une `Version` dans laquelle
    // les `custom_mods` / `custom_files` du `VersionBuilder` sont déjà
    // baked-in. Si l'utilisateur (re)lance la même instance après avoir
    // modifié sa sélection de mods optionnels, `get_metadata` ressort
    // l'ancienne `Version` du cache et :
    //   - les mods fraîchement activés ne sont jamais téléchargés ;
    //   - l'allowlist de l'étape 3c (`cleanup_unauthorized_files_step3c`)
    //     est construite sur la base de cette ancienne liste, donc tout
    //     mod désactivé puis réactivé peut aussi disparaître du dossier.
    //
    // Tant que le cache n'est pas exposé par modpack, on le purge en
    // entier pour le loader courant. Le coût est négligeable : un seul
    // re-fetch des métadonnées (essentiellement local après l'install
    // initial), réalisé une fois par lancement.
    match loader_type {
        Loader::Fabric => {
            lighty_launcher::loaders::fabric::fabric::FABRIC
                .clear_cache()
                .await;
        }
        Loader::NeoForge => {
            lighty_launcher::loaders::neoforge::neoforge::NEOFORGE
                .clear_cache()
                .await;
        }
        _ => {}
    }

    request.set_instance(&instance)?;

    let java_distribution = settings
        .java_distribution
        .unwrap_or(JavaDistribution::Temurin);
    let max_memory = settings.max_memory.unwrap_or(4096);
    let min_memory = settings.min_memory.unwrap_or(2048);

    let launch_result = instance
        .launch(
            &profile,
            java_distribution.clone(),
        )
        .with_event_bus(event_bus)
        .with_jvm_options()
        .set("Xmx", max_memory.to_string() + "M")
        .set("Xms", min_memory.to_string() + "M")
        .done()
        .run()
        .await;

    match launch_result {
        Ok(_) => {}
        Err(first_error) => {
            let first_debug = format!("{:?}", first_error);
            if let Some(corrupted_path) = extract_sha1_mismatch_path(&first_debug) {
                tracing::warn!(
                    path = %corrupted_path,
                    "Detected SHA1 mismatch, deleting corrupted file and retrying launch once"
                );
                if let Err(remove_error) = std::fs::remove_file(&corrupted_path) {
                    tracing::warn!(
                        path = %corrupted_path,
                        error = %remove_error,
                        "Unable to remove corrupted file before retry"
                    );
                }

                instance
                    .launch(&profile, java_distribution)
                    .with_event_bus(event_bus)
                    .with_jvm_options()
                    .set("Xmx", max_memory.to_string() + "M")
                    .set("Xms", min_memory.to_string() + "M")
                    .done()
                    .run()
                    .await
                    .map_err(|retry_error| {
                        let msg = format!("Launch failed after SHA1 retry: {:?}", retry_error);
                        tracing::error!(%msg);
                        msg
                    })?;
            } else {
                let msg = format!("Launch failed: {:?}", first_error);
                tracing::error!(%msg);
                return Err(msg);
            }
        }
    }

    loop {
        match instance_events.next().await {
            Ok(Event::InstanceExited(event)) if event.instance_name == modpack_name => break,
            Ok(_) | Err(lighty_launcher::event::EventReceiveError::Lagged { .. }) => {},
            Err(error) => return Err(format!("Suivi du jeu interrompu : {error}")),
        }
    }
    Ok("Jeu terminé".to_string())
}

#[tauri::command]
pub async fn cancel_modpack(instance_id: String) -> Result<(), String> {
    LAUNCHES.cancel(&instance_id).await
}

#[tauri::command]
pub async fn stop_modpack(instance_id: String) -> Result<String, String> {
    LAUNCHES.cancel(&instance_id).await?;
    Ok("Instance arrêtée".to_string())
}
