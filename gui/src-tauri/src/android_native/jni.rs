#[cfg(target_os = "android")]
use serde::Deserialize;

// JNI_OnLoad is called by the JVM when it loads libgui_lib.so (triggered by
// `System.loadLibrary("gui_lib")` in Rust.kt, before any Tauri command runs).
// We capture two things here because non-UI Tokio threads have a different
// class loader and cannot use find_class() to find app-level classes.
#[cfg(target_os = "android")]
static JVM_PTR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

// GlobalRef to MainActivity class — captured while we're on the UI thread
// where the correct class loader is active. Reused on Tokio threads.
#[cfg(target_os = "android")]
static MAIN_CLASS: std::sync::OnceLock<::jni::objects::GlobalRef> = std::sync::OnceLock::new();

/// Verify every static method that Rust calls on MainActivity by name still
/// exists after R8/ProGuard minification. Logs to logcat via eprintln! (the
/// Tauri logger is not yet initialised at JNI_OnLoad time). If any method is
/// missing the release APK will silently mis-behave; this makes it loud.
#[cfg(target_os = "android")]
fn probe_jni_methods(env: &mut ::jni::JNIEnv, cls: &::jni::objects::JClass) {
    const METHODS: &[(&str, &str)] = &[
        ("getAppUpdateDownloadPath", "()Ljava/lang/String;"),
        ("installAppUpdate", "(Ljava/lang/String;)Ljava/lang/String;"),
        ("selectCheatInstallFolder", "()V"),
        ("getEdenLoadAccessStatus", "()Ljava/lang/String;"),
        (
            "safListDirectory",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        ),
        (
            "openInstalledCheatReadFd",
            "(Ljava/lang/String;Ljava/lang/String;)I",
        ),
        (
            "safWriteTextFile",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;",
        ),
        (
            "safDeleteFile",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        ),
        ("selectProdKeysDocument", "()V"),
        ("selectGamePackageDocument", "()V"),
        ("getPackageDiscoveryStatus", "()Ljava/lang/String;"),
        ("openProdKeysReadFd", "()I"),
        ("openGamePackageReadFd", "()I"),
        ("selectGameLibraryDirectory", "()V"),
        ("getGameLibraryStatus", "()Ljava/lang/String;"),
        ("listGameLibraryPackages", "()Ljava/lang/String;"),
        ("openGameLibraryPackageReadFd", "(Ljava/lang/String;)I"),
    ];
    let mut missing: Vec<&str> = Vec::new();
    for (name, sig) in METHODS {
        if env.get_static_method_id(cls, name, sig).is_err() {
            let _ = env.exception_clear();
            missing.push(name);
        }
    }
    if missing.is_empty() {
        eprintln!(
            "[ECM] JNI probe OK — all {} MainActivity methods found",
            METHODS.len()
        );
    } else {
        eprintln!(
            "[ECM] JNI PROBE FAILED — {}/{} methods missing (R8 renamed them): {:?}",
            missing.len(),
            METHODS.len(),
            missing
        );
        eprintln!("[ECM] Fix: -keepclassmembers class dev.eden.cheats_manager.MainActivity {{ public static *; }} in proguard-rules.pro");
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn JNI_OnLoad(
    vm: *mut ::jni::sys::JavaVM,
    _reserved: *mut std::ffi::c_void,
) -> ::jni::sys::jint {
    let _ = JVM_PTR.set(vm as usize);
    // get_env() works here because JNI_OnLoad is called on an already-attached
    // Java thread; find_class works because the app class loader is active.
    'capture: {
        let Ok(vm_ref) = (unsafe { ::jni::JavaVM::from_raw(vm) }) else {
            break 'capture;
        };
        let Ok(mut env) = vm_ref.get_env() else {
            break 'capture;
        };
        let Ok(cls) = env.find_class("dev/eden/cheats_manager/MainActivity") else {
            break 'capture;
        };
        probe_jni_methods(&mut env, &cls);
        let Ok(global) = env.new_global_ref(cls) else {
            break 'capture;
        };
        let _ = MAIN_CLASS.set(global);
    }
    ::jni::sys::JNI_VERSION_1_6
}

/// Attach to the JVM, resolve the cached MainActivity class, and run `f`.
/// Keeps lifetimes correct by scoping env/jcls inside the call.
#[cfg(target_os = "android")]
fn with_main_class<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce(&mut ::jni::JNIEnv, &::jni::objects::JClass) -> Result<T, String>,
{
    use ::jni::{objects::JClass, JavaVM};
    let ptr = JVM_PTR
        .get()
        .copied()
        .ok_or_else(|| "JVM not captured (JNI_OnLoad not called)".to_string())?
        as *mut ::jni::sys::JavaVM;
    let vm = unsafe { JavaVM::from_raw(ptr) }.map_err(|e| format!("JVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| format!("JNI attach: {e}"))?;
    let cls_global = MAIN_CLASS
        .get()
        .ok_or_else(|| "MainActivity class not captured".to_string())?;
    let jcls = unsafe { JClass::from_raw(cls_global.as_raw()) };
    f(&mut env, &jcls)
}

// ── SAF storage bridge ────────────────────────────────────────────────────────

#[cfg(target_os = "android")]
#[derive(Debug, Deserialize)]
pub(super) struct SafEntry {
    pub(super) name: String,
    pub(super) directory: bool,
}

#[cfg(target_os = "android")]
pub(super) fn jni_noarg_void_call(method: &str) -> Result<(), String> {
    with_main_class(|env, jcls| {
        env.call_static_method(jcls, method, "()V", &[])
            .map_err(|e| format!("JNI {method}: {e}"))?;
        Ok(())
    })
}

#[cfg(target_os = "android")]
pub(super) fn jni_noarg_int_call(method: &str) -> Result<i32, String> {
    with_main_class(|env, jcls| {
        env.call_static_method(jcls, method, "()I", &[])
            .map_err(|e| format!("JNI {method}: {e}"))?
            .i()
            .map_err(|e| format!("JNI integer: {e}"))
    })
}

#[cfg(target_os = "android")]
pub(super) fn jni_string_int_call(method: &str, value: &str) -> Result<i32, String> {
    use ::jni::objects::{JObject, JValue};
    with_main_class(|env, jcls| {
        let value = env
            .new_string(value)
            .map_err(|e| format!("JNI string: {e}"))?;
        env.call_static_method(
            jcls,
            method,
            "(Ljava/lang/String;)I",
            &[JValue::Object(&JObject::from(value))],
        )
        .map_err(|e| format!("JNI {method}: {e}"))?
        .i()
        .map_err(|e| format!("JNI integer: {e}"))
    })
}

#[cfg(target_os = "android")]
pub(super) fn jni_noarg_string_call(method: &str) -> Result<String, String> {
    use ::jni::objects::JString;
    with_main_class(|env, jcls| {
        let result = env
            .call_static_method(jcls, method, "()Ljava/lang/String;", &[])
            .map_err(|e| format!("JNI {method}: {e}"))?;
        let object = result.l().map_err(|e| format!("JNI object: {e}"))?;
        if object.is_null() {
            return Err(format!("{method} returned null"));
        }
        env.get_string(&JString::from(object))
            .map(|value| value.into())
            .map_err(|e| format!("JNI string: {e}"))
    })
}

#[cfg(target_os = "android")]
pub(super) fn jni_string_call(method: &str, value: &str) -> Result<String, String> {
    use ::jni::objects::{JObject, JString, JValue};
    with_main_class(|env, jcls| {
        let path = env
            .new_string(value)
            .map_err(|e| format!("JNI string: {e}"))?;
        let result = env
            .call_static_method(
                jcls,
                method,
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&JObject::from(path))],
            )
            .map_err(|e| format!("JNI {method}: {e}"))?;
        let object = result.l().map_err(|e| format!("JNI object: {e}"))?;
        if object.is_null() {
            return Err(format!("{method} returned null"));
        }
        env.get_string(&JString::from(object))
            .map(|value| value.into())
            .map_err(|e| format!("JNI string: {e}"))
    })
}

#[cfg(target_os = "android")]
fn jni_saf_path_call(
    method: &str,
    relative_path: &str,
    destination_id: Option<&str>,
    write: Option<(&str, bool)>,
) -> Result<String, String> {
    use ::jni::objects::{JObject, JString, JValue};
    with_main_class(|env, jcls| {
        let path = env.new_string(relative_path).map_err(|e| e.to_string())?;
        let destination = match destination_id {
            Some(id) => JObject::from(env.new_string(id).map_err(|e| e.to_string())?),
            None => JObject::null(),
        };
        let result = if let Some((content, replace)) = write {
            let content = env.new_string(content).map_err(|e| e.to_string())?;
            env.call_static_method(
                jcls,
                method,
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;",
                &[
                    (&path).into(),
                    (&content).into(),
                    JValue::Object(&destination),
                    JValue::Bool(replace.into()),
                ],
            )
        } else {
            env.call_static_method(
                jcls,
                method,
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[(&path).into(), JValue::Object(&destination)],
            )
        }
        .map_err(|e| format!("JNI {method}: {e}"))?;
        let object = result.l().map_err(|e| format!("JNI object: {e}"))?;
        if object.is_null() {
            return Err(format!("{method} returned null"));
        }
        env.get_string(&JString::from(object))
            .map(|value| value.into())
            .map_err(|e| format!("JNI string: {e}"))
    })
}

#[cfg(target_os = "android")]
pub(super) fn parse_saf_response(response: String) -> Result<String, String> {
    if let Some(error) = response.strip_prefix("ERROR:") {
        Err(error.trim().to_string())
    } else {
        Ok(response)
    }
}

#[cfg(target_os = "android")]
pub(crate) fn open_installed_cheat(
    relative_path: &str,
    destination_id: &str,
) -> Result<std::fs::File, String> {
    let fd = with_main_class(|env, cls| {
        let path = env.new_string(relative_path).map_err(|e| e.to_string())?;
        let destination = env.new_string(destination_id).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "openInstalledCheatReadFd",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[(&path).into(), (&destination).into()],
        )
        .and_then(|value| value.i())
        .map_err(|e| e.to_string())
    })?;
    super::package_discovery::file_from_jni_result(fd, relative_path)
}

#[cfg(target_os = "android")]
pub(super) fn jni_saf_list_directory(
    relative_path: &str,
    destination_id: Option<&str>,
) -> Result<Vec<SafEntry>, String> {
    let response = parse_saf_response(jni_saf_path_call(
        "safListDirectory",
        relative_path,
        destination_id,
        None,
    )?)?;
    serde_json::from_str(&response).map_err(|e| format!("Invalid SAF directory response: {e}"))
}

#[cfg(target_os = "android")]
fn saf_result(response: String) -> Result<(), String> {
    let response = parse_saf_response(response)?;
    if response == "OK" {
        Ok(())
    } else {
        Err(format!("Unexpected SAF response: {response}"))
    }
}

#[cfg(target_os = "android")]
pub(super) fn jni_saf_write_text_file(
    relative_path: &str,
    content: &str,
    destination_id: &str,
    replace: bool,
) -> Result<(), String> {
    saf_result(jni_saf_path_call(
        "safWriteTextFile",
        relative_path,
        Some(destination_id),
        Some((content, replace)),
    )?)
}

#[cfg(target_os = "android")]
pub(super) fn jni_saf_delete_file(relative_path: &str, destination_id: &str) -> Result<(), String> {
    saf_result(jni_saf_path_call(
        "safDeleteFile",
        relative_path,
        Some(destination_id),
        None,
    )?)
}

/// Ask MainActivity to open the cheat install folder picker. JNI resolves the
/// method name at runtime. A Java exception (no activity) is cleared and
/// returned as an error so the UI does not wait for a picker that never opened.
#[cfg(target_os = "android")]
pub(super) fn select_cheat_install_folder_from_activity() -> Result<(), String> {
    with_main_class(|env, jcls| {
        if env
            .call_static_method(jcls, "selectCheatInstallFolder", "()V", &[])
            .is_err()
        {
            let _ = env.exception_clear();
            return Err("The folder picker could not open. Return to EDC and try again.".into());
        }
        Ok(())
    })
}
