use jni::{errors::ThrowRuntimeExAndDefault, jni_mangle, objects::JObject, EnvUnowned};
use serde::Deserialize;
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    Manager, Wry,
};

pub struct AndroidStorage(PluginHandle<Wry>);

#[jni_mangle("com.draftnote.desktop.StoragePlugin")]
pub fn initialize_tls<'caller>(
    mut env: EnvUnowned<'caller>,
    _plugin: JObject<'caller>,
    context: JObject<'caller>,
) {
    env.with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[derive(Deserialize)]
pub struct StorageStatus {
    pub granted: bool,
    pub root: Option<String>,
}

impl AndroidStorage {
    pub async fn status(&self) -> Result<StorageStatus, String> {
        self.0
            .run_mobile_plugin_async("checkAccess", ())
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn request(&self) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async::<serde_json::Value>("requestAccess", ())
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

pub fn init() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("android-storage")
        .setup(|app, api| {
            app.manage(AndroidStorage(api.register_android_plugin(
                "com.draftnote.desktop",
                "StoragePlugin",
            )?));
            Ok(())
        })
        .build()
}
