package dev.eden.cheats_manager

import android.os.Bundle
import android.graphics.Color
import android.view.View
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.lang.ref.WeakReference

class MainActivity : TauriActivity() {
    private val edenSafStorage = EdenSafStorage(this)
    private val gameLibraryStorage = GameLibraryStorage(this)
    private val packageDocumentStorage = PackageDocumentStorage(this)
    private val appUpdateInstaller = AppUpdateInstaller(this)

    companion object {
        @Volatile
        private var instance: WeakReference<MainActivity>? = null

        @JvmStatic
        fun getAppUpdateDownloadPath(): String {
            val activity = instance?.get() ?: return "ERROR: Main activity unavailable"
            return activity.appUpdateInstaller.getDownloadPath()
        }

        @JvmStatic
        fun installAppUpdate(expectedVersion: String): String {
            val activity = instance?.get() ?: return "ERROR: Main activity unavailable"
            return activity.appUpdateInstaller.install(expectedVersion)
        }

        /** Throws when the activity is gone, so Rust reports a launch error instead of waiting. */
        @JvmStatic
        fun selectCheatInstallFolder() {
            val activity = instance?.get()
                ?: throw IllegalStateException("Main activity unavailable")
            activity.edenSafStorage.selectFolder()
        }

        @JvmStatic
        fun getEdenLoadAccessStatus(): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.edenSafStorage.getAccessStatus()
        }

        @JvmStatic
        fun safListDirectory(relativePath: String, destinationId: String?): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.edenSafStorage.listDirectory(relativePath, destinationId)
        }

        @JvmStatic
        fun openInstalledCheatReadFd(relativePath: String, destinationId: String): Int =
            instance?.get()?.edenSafStorage?.openCheatReadFd(relativePath, destinationId)
                ?: PackageDocumentStorage.FD_ERROR_UNAVAILABLE

        @JvmStatic
        fun safWriteTextFile(relativePath: String, content: String, destinationId: String, replace: Boolean): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.edenSafStorage.writeTextFile(relativePath, content, destinationId, replace)
        }

        @JvmStatic
        fun safDeleteFile(relativePath: String, destinationId: String): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.edenSafStorage.deleteFile(relativePath, destinationId)
        }

        @JvmStatic
        fun selectGameLibraryDirectory() {
            instance?.get()?.gameLibraryStorage?.selectDirectory()
        }

        @JvmStatic
        fun getGameLibraryStatus(): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.gameLibraryStorage.getStatus()
        }

        @JvmStatic
        fun listGameLibraryPackages(): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.gameLibraryStorage.listPackages()
        }

        @JvmStatic
        fun openGameLibraryPackageReadFd(relativePath: String): Int {
            val activity = instance?.get()
                ?: return PackageDocumentStorage.FD_ERROR_UNAVAILABLE
            return activity.gameLibraryStorage.openPackageReadFd(relativePath)
        }

        @JvmStatic
        fun selectProdKeysDocument() {
            instance?.get()?.packageDocumentStorage?.selectProdKeys()
        }

        @JvmStatic
        fun selectGamePackageDocument() {
            instance?.get()?.packageDocumentStorage?.selectGamePackage()
        }

        @JvmStatic
        fun getPackageDiscoveryStatus(): String {
            val activity = instance?.get()
                ?: return "ERROR: Main activity unavailable"
            return activity.packageDocumentStorage.getStatus()
        }

        @JvmStatic
        fun openProdKeysReadFd(): Int {
            val activity = instance?.get()
                ?: return PackageDocumentStorage.FD_ERROR_UNAVAILABLE
            return activity.packageDocumentStorage.openProdKeysReadFd()
        }

        @JvmStatic
        fun openGamePackageReadFd(): Int {
            val activity = instance?.get()
                ?: return PackageDocumentStorage.FD_ERROR_UNAVAILABLE
            return activity.packageDocumentStorage.openGamePackageReadFd()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        // Older WebViews do not expose system-bar insets through CSS env().
        // Own them here so the web viewport and native dialogs stay unobscured.
        val content = findViewById<View>(android.R.id.content)
        // Neutral baseline chrome; white system icons remain legible in either app theme.
        content.setBackgroundColor(Color.rgb(20, 18, 24))
        ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
            val safe = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or
                    WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
            )
            view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(content)
        instance = WeakReference(this)
    }

    override fun onDestroy() {
        super.onDestroy()
        instance = null
    }
}
