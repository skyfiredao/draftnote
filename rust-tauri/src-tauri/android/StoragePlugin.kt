package com.draftnote.desktop

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@TauriPlugin
class StoragePlugin(private val activity: Activity) : Plugin(activity) {
    init {
        initializeTls(activity.applicationContext)
    }

    private external fun initializeTls(context: Context)

    @Command
    fun checkAccess(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            invoke.reject("Android 11 or newer is required for direct shared-storage access")
            return
        }
        val result = JSObject()
        val granted = Environment.isExternalStorageManager()
        result.put("granted", granted)
        if (granted) {
            val documents = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS)
            result.put("root", File(documents, "Draftnote").absolutePath)
        }
        invoke.resolve(result)
    }

    @Command
    fun requestAccess(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            invoke.reject("Android 11 or newer is required for direct shared-storage access")
            return
        }
        val intent = Intent(
            Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
            Uri.parse("package:${activity.packageName}")
        )
        activity.startActivity(intent)
        invoke.resolve(JSObject())
    }
}
