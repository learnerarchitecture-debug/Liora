package app.liora

import android.Manifest
import android.content.ClipData
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.WindowManager
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Hosts the Flutter UI and the `app.liora/media` MethodChannel used to publish
 * received files into the public Downloads folder.
 *
 * Channel contract
 * ----------------
 * Method : `importFiles`
 * Args   : a JSON **string** encoding an array of objects:
 *          `{ "final_path": "...", "name": "report.pdf", "relative_path": "docs/report.pdf",
 *             "category_dir": "Documents", "mime": "application/pdf" }`
 * Result : a JSON **string** (on success):
 *          `{ "imported": <int>, "failed": [<name>, ...], "saved": [{"name": "...", "location": "Download/Liora/..."}] }`
 * Errors : `INVALID_ARGS` (argument was not a String), `IMPORT_FAILED` (unexpected failure).
 *
 * Destination layout (public Downloads):
 *   API 29+ : MediaStore.Downloads, RELATIVE_PATH = Download/Liora/<category_dir>/<parent dirs of relative_path>/
 *   API <29 : Environment.getExternalStoragePublicDirectory(DIRECTORY_DOWNLOADS)/Liora/<category_dir>/<parent dirs>/
 *             (requires WRITE_EXTERNAL_STORAGE, declared with maxSdkVersion="28")
 *
 * Name collisions inside the same folder are resolved with " (1)", " (2)", ... before writing.
 * The copy runs on a background executor in 64 KiB chunks and never loads a whole file into memory.
 */
class MainActivity : FlutterActivity() {
    private val importExecutor = Executors.newSingleThreadExecutor()
    private val cacheExecutor = Executors.newSingleThreadExecutor()

    /**
     * Many Wi-Fi stacks drop broadcast/multicast datagrams (including the
     * port-43872 Liora discovery beacons) unless the app holds a MulticastLock.
     * It is acquired while the activity is in the foreground and released in
     * onPause/onDestroy so discovery stops when the app is backgrounded.
     */
    private var multicastLock: WifiManager.MulticastLock? = null

    /**
     * Files shared into Liora from other apps via the Android Share Sheet
     * (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`). Drained by `takeSharedFiles`,
     * which caches them into the private outbox for the sender flow.
     */
    private val pendingShares = CopyOnWriteArrayList<Uri>()

    /**
     * Pending callback for `pickMultipleDirectories` (the multi-folder SAF
     * picker). Held only while the system folder picker is open; resolved in
     * [onActivityResult].
     */
    private var multiDirResult: MethodChannel.Result? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        acquireMulticastLock()
        collectSharedIntent(intent)
        collectLaunchAction(intent)
        // The sender selection lives only in memory, so anything left in the
        // outbox at process start is orphaned (possibly tens of GB after a
        // large send). Sweep it once on the cache executor before any new
        // picks/shared files are copied in, freeing the space automatically.
        if (outboxSwept.compareAndSet(false, true)) {
            cacheExecutor.execute { sweepOutbox() }
        }
    }

    /** Delete every child of the private outbox directory (best effort). */
    private fun sweepOutbox() {
        try {
            val outbox = File(applicationContext.cacheDir, "liora_outbox")
            val children = outbox.listFiles() ?: return
            for (child in children) deleteRecursively(child)
        } catch (_: Throwable) {
        }
    }

    private fun deleteRecursively(target: File) {
        try {
            if (target.isDirectory) {
                target.listFiles()?.forEach { deleteRecursively(it) }
            }
            target.delete()
        } catch (_: Throwable) {
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        collectSharedIntent(intent)
        collectLaunchAction(intent)
    }

    /**
     * Remember a shortcut / tile deep-link action (`liora_action` extra) so the
     * Flutter side can consume it once and open the matching screen. Only known
     * actions are stored; anything else is ignored, so a malformed intent simply
     * opens the app normally.
     */
    private fun collectLaunchAction(intent: Intent?) {
        val action = intent?.getStringExtra(EXTRA_LIORA_ACTION) ?: return
        if (action in KNOWN_LIORA_ACTIONS) {
            pendingLaunchAction = action
        }
    }

    /** Remember content URIs from an incoming share intent (deduplicated). */
    private fun collectSharedIntent(intent: Intent?) {
        if (intent == null) return
        val action = intent.action
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return
        val found = ArrayList<Uri>()
        try {
            @Suppress("DEPRECATION")
            if (action == Intent.ACTION_SEND) {
                @Suppress("DEPRECATION")
                (intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))?.let { found.add(it) }
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { found.addAll(it) }
            }
        } catch (_: Throwable) {
        }
        try {
            val clip = intent.clipData
            if (clip != null) {
                for (i in 0 until clip.itemCount) {
                    clip.getItemAt(i)?.uri?.let { found.add(it) }
                }
            }
        } catch (_: Throwable) {
        }
        for (uri in found) {
            val scheme = uri.scheme?.lowercase()
            if (scheme != "content" && scheme != "file") continue
            if (!pendingShares.contains(uri)) pendingShares.add(uri)
        }
    }

    /** Best-effort display name for a shared URI (never loads file content). */
    private fun sharedDisplayName(uri: Uri): String {
        if (uri.scheme == "file") {
            return uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() } ?: "shared_file"
        }
        try {
            applicationContext.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME),
                null,
                null,
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        val name = cursor.getString(idx)
                        if (!name.isNullOrBlank()) return name
                    }
                }
            }
        } catch (_: Throwable) {
        }
        val last = uri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':')
        return if (last.isNullOrBlank()) "shared_file" else last
    }

    /**
     * Copy any pending shared files into the private outbox and return the
     * same JSON shape as `cacheFiles`: `{ "files": [...], "failed": [...] }`.
     */
    private fun takeSharedFiles(): String {
        if (pendingShares.isEmpty()) {
            return JSONObject().put("files", JSONArray()).put("failed", JSONArray()).toString()
        }
        val taken = ArrayList<Uri>(pendingShares)
        pendingShares.clear()
        val items = JSONArray()
        for (uri in taken) {
            items.put(
                JSONObject()
                    .put("uri", uri.toString())
                    .put("name", sharedDisplayName(uri))
            )
        }
        return cacheFiles(items.toString())
    }

    override fun onResume() {
        super.onResume()
        acquireMulticastLock()
    }

    override fun onPause() {
        releaseMulticastLock()
        super.onPause()
    }

    private fun acquireMulticastLock() {
        try {
            if (multicastLock == null) {
                val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
                multicastLock = wifi?.createMulticastLock("liora-discovery")?.apply {
                    setReferenceCounted(false)
                }
            }
            val lock = multicastLock
            if (lock != null && !lock.isHeld) lock.acquire()
        } catch (_: Throwable) {
            // Discovery still tries plain UDP when the lock is unavailable.
        }
    }

    private fun releaseMulticastLock() {
        try {
            val lock = multicastLock
            if (lock != null && lock.isHeld) lock.release()
        } catch (_: Throwable) {
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, MEDIA_CHANNEL)
            .setMethodCallHandler { call, result ->
                val payload = call.arguments as? String
                when (call.method) {
                    "importFiles" ->
                        if (payload == null) {
                            result.error("INVALID_ARGS", "importFiles expects a JSON string", null)
                        } else {
                            dispatch(result, importExecutor, "IMPORT_FAILED") { importFiles(payload) }
                        }
                    "cacheFiles" ->
                        if (payload == null) {
                            result.error("INVALID_ARGS", "cacheFiles expects a JSON string", null)
                        } else {
                            dispatch(result, cacheExecutor, "CACHE_FAILED") { cacheFiles(payload) }
                        }
                    "cacheDirectory" ->
                        if (payload == null) {
                            result.error("INVALID_ARGS", "cacheDirectory expects a JSON string", null)
                        } else {
                            dispatch(result, cacheExecutor, "CACHE_FAILED") { cacheDirectory(payload) }
                        }
                    // Multi-folder SAF picker (ACTION_OPEN_DOCUMENT_TREE with
                    // EXTRA_ALLOW_MULTIPLE). Returns the selected tree URIs.
                    "pickMultipleDirectories" -> pickMultipleDirectories(result)
                    "takeSharedFiles" ->
                        dispatch(result, cacheExecutor, "SHARE_FAILED") { takeSharedFiles() }
                    "deleteCachedPaths" ->
                        if (payload == null) {
                            result.error("INVALID_ARGS", "deleteCachedPaths expects a JSON string", null)
                        } else {
                            dispatch(result, cacheExecutor, "DELETE_FAILED") { deleteCachedPaths(payload) }
                        }
                    else -> result.notImplemented()
                }
            }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, PLATFORM_CHANNEL)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "getVersion" -> result.success(getVersionInfo())
                    "openUrl" -> {
                        val url = call.argument<String>("url")
                        result.success(if (url.isNullOrBlank()) false else openUrl(url))
                    }
                    "installApk" -> {
                        val path = call.argument<String>("path")
                        if (path.isNullOrBlank()) {
                            result.error("INVALID_ARGS", "installApk expects a file path", null)
                        } else {
                            result.success(installApk(path))
                        }
                    }
                    "setSecureScreen" -> {
                        val enabled = call.argument<Boolean>("enabled") ?: false
                        runOnUiThread {
                            try {
                                if (enabled) {
                                    window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                                } else {
                                    window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                                }
                                result.success(true)
                            } catch (_: Throwable) {
                                result.success(false)
                            }
                        }
                    }
                    "updateTransferNotification" -> {
                        val active = call.argument<Boolean>("active") ?: false
                        val title = call.argument<String>("title") ?: "Liora transfer"
                        val text = call.argument<String>("text") ?: ""
                        val progress = call.argument<Int>("progress") ?: -1
                        val requestPermission = call.argument<Boolean>("requestPermission") ?: false
                        runOnUiThread {
                            result.success(
                                updateTransferNotification(
                                    active,
                                    title,
                                    text,
                                    progress,
                                    requestPermission,
                                )
                            )
                        }
                    }
                    // Opt-in "write received files straight to Downloads" mode
                    // (All Files Access). Only Android 11+; reported, never forced.
                    "getDirectDownloadInfo" -> result.success(getDirectDownloadInfo())
                    "requestAllFilesAccess" -> {
                        runOnUiThread { result.success(requestAllFilesAccess()) }
                    }
                    // Return the pending shortcut/tile deep-link action once,
                    // then clear it. Null when nothing is pending (normal launch).
                    "consumeLaunchAction" -> {
                        val action = pendingLaunchAction
                        pendingLaunchAction = null
                        result.success(action)
                    }
                    else -> result.notImplemented()
                }
            }
    }

    /**
     * Opens the system folder picker with multi-select enabled and returns the
     * chosen tree URIs as a `List<String>` (empty when the user cancels). Read
     * permission is persisted per tree so later copies do not re-prompt.
     */
    private fun pickMultipleDirectories(result: MethodChannel.Result) {
        if (multiDirResult != null) {
            result.error("BUSY", "A folder picker is already open.", null)
            return
        }
        multiDirResult = result
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        try {
            startActivityForResult(intent, REQ_PICK_MULTI_DIR)
        } catch (_: Throwable) {
            multiDirResult = null
            result.error("PICK_FAILED", "Could not open the folder picker.", null)
        }
    }

    @Deprecated("Legacy activity-result path for the multi-folder picker only.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == REQ_PICK_MULTI_DIR) {
            val callback = multiDirResult
            multiDirResult = null
            if (callback == null) {
                super.onActivityResult(requestCode, resultCode, data)
                return
            }
            if (resultCode != RESULT_OK || data == null) {
                callback.success(emptyList<String>())
                return
            }
            val uris = mutableListOf<String>()
            val clip = data.clipData
            if (clip != null) {
                for (i in 0 until clip.itemCount) {
                    uris.add(clip.getItemAt(i).uri.toString())
                }
            } else {
                data.data?.let { uris.add(it.toString()) }
            }
            // Persist read access so copying the trees later never re-prompts.
            for (u in uris) {
                try {
                    contentResolver.takePersistableUriPermission(
                        Uri.parse(u),
                        Intent.FLAG_GRANT_READ_URI_PERMISSION,
                    )
                } catch (_: Throwable) {
                    // Best-effort; the grant still works for this session.
                }
            }
            callback.success(uris)
            return
        }
        super.onActivityResult(requestCode, resultCode, data)
    }

    /** Installed package version, used by the on-demand GitHub update check. */
    private fun getVersionInfo(): Map<String, Any> {
        return try {
            val info = packageManager.getPackageInfo(packageName, 0)
            val versionName = info.versionName ?: "1.4.0"
            val versionCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
            mapOf("versionName" to versionName, "versionCode" to versionCode.toInt())
        } catch (_: Throwable) {
            mapOf("versionName" to "1.4.0", "versionCode" to 15)
        }
    }

    /**
     * Capability info for the opt-in "write received files straight to Downloads"
     * mode. `available` is true on Android 11+ (API 30), where All Files Access
     * exists; `granted` reflects whether the user has enabled it; `root` is the
     * public `Download/Liora` directory the engine should use as its receive root
     * so files land in Downloads with no staging copy.
     */
    private fun getDirectDownloadInfo(): Map<String, Any?> {
        val available = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
        val granted = if (available) isAllFilesAccessGranted() else false
        val root: String? = if (available) {
            try {
                val downloads =
                    Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
                File(downloads, "Liora").absolutePath
            } catch (_: Throwable) {
                null
            }
        } else {
            null
        }
        return mapOf<String, Any?>(
            "available" to available,
            "granted" to granted,
            "root" to root,
        )
    }

    @android.annotation.TargetApi(Build.VERSION_CODES.R)
    private fun isAllFilesAccessGranted(): Boolean = Environment.isExternalStorageManager()

    /** Open the system "All files access" page for this app. True if launched. */
    private fun requestAllFilesAccess(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return false
        return try {
            startActivity(
                Intent(
                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                    Uri.parse("package:$packageName"),
                )
            )
            true
        } catch (_: Throwable) {
            try {
                startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                true
            } catch (_: Throwable) {
                false
            }
        }
    }

    /** SHA-256 hex digest of a signing certificate's DER bytes. */
    private fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        val sb = StringBuilder(digest.size * 2)
        for (b in digest) sb.append(String.format("%02x", b))
        return sb.toString()
    }

    /**
     * Certificate SHA-256 digests that signed a [PackageInfo].
     * For the installed package [includeHistory] uses the signing certificate
     * history (current + rotated ancestors); for an APK archive we require the
     * certificate(s) that actually signed the file.
     */
    private fun signerDigests(info: PackageInfo, includeHistory: Boolean): Set<String> {
        val out = HashSet<String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val signing = info.signingInfo ?: return out
            val certs: Array<android.content.pm.Signature> = if (includeHistory && !signing.hasMultipleSigners()) {
                signing.signingCertificateHistory
            } else {
                signing.apkContentsSigners
            }
            if (certs != null) {
                for (cert in certs) out.add(sha256Hex(cert.toByteArray()))
            }
        } else {
            @Suppress("DEPRECATION")
            val sigs = info.signatures
            if (sigs != null) {
                for (sig in sigs) out.add(sha256Hex(sig.toByteArray()))
            }
        }
        return out
    }

    /**
     * Fail-closed signature compatibility check before handing an APK to the
     * package installer: Android refuses signature-mismatch updates only after
     * the installer opens, with a generic failure. Comparing the archive's
     * signer cert(s) with the installed app's certificate history lets us
     * explain the one-time uninstall up front.
     */
    private fun apkSignatureCompatible(file: File): Boolean {
        return try {
            val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                PackageManager.GET_SIGNING_CERTIFICATES
            } else {
                @Suppress("DEPRECATION")
                PackageManager.GET_SIGNATURES
            }
            val installedInfo = packageManager.getPackageInfo(packageName, flags)
            @Suppress("DEPRECATION")
            val archiveInfo = packageManager.getPackageArchiveInfo(file.absolutePath, flags)
                ?: return false
            val installed = signerDigests(installedInfo, includeHistory = true)
            val archive = signerDigests(archiveInfo, includeHistory = false)
            installed.isNotEmpty() && archive.isNotEmpty() && archive.all { it in installed }
        } catch (_: Throwable) {
            false
        }
    }

    /** Open an https/http link (GitHub release page) in the system browser. */
    private fun openUrl(url: String): Boolean {
        return try {
            val uri = Uri.parse(url)
            val scheme = uri.scheme?.lowercase()
            if (scheme != "https" && scheme != "http") return false
            val intent = Intent(Intent.ACTION_VIEW, uri).apply {
                addCategory(Intent.CATEGORY_BROWSABLE)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(intent)
            true
        } catch (_: Throwable) {
            false
        }
    }

    /**
     * Hand a downloaded APK to Android's package installer. Only files inside
     * cacheDir/updates are accepted, and they are exposed read-only through a
     * FileProvider content URI (never a file:// URI).
     */
    private fun installApk(path: String): String {
        return try {
            val updatesDir = File(cacheDir, "updates").canonicalFile
            val file = File(path).canonicalFile
            if (!file.isFile || !file.path.startsWith(updatesDir.path + File.separator)) {
                return "error: update file is missing"
            }
            if (!apkSignatureCompatible(file)) {
                return "signature_mismatch"
            }
            if (!packageManager.canRequestPackageInstalls()) {
                val intent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:$packageName"),
                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                startActivity(intent)
                return "permission_required"
            }
            val uri = FileProvider.getUriForFile(
                applicationContext,
                "$packageName.fileprovider",
                file,
            )
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                clipData = ClipData.newRawUri("apk", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(intent)
            "started"
        } catch (t: Throwable) {
            "error: ${t.message ?: "couldn't open the installer"}"
        }
    }

    /**
     * Start/update or stop [TransferService] for an in-flight session. Asks
     * for the Android 13+ notification permission once when a session starts;
     * the transfer works even if the user declines.
     */
    private fun updateTransferNotification(
        active: Boolean,
        title: String,
        text: String,
        progress: Int,
        requestPermission: Boolean,
    ): Boolean {
        return try {
            if (!active) {
                stopService(Intent(this, TransferService::class.java))
                return true
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && requestPermission &&
                checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4021)
            }
            val intent = Intent(this, TransferService::class.java).apply {
                putExtra(TransferService.EXTRA_TITLE, title)
                putExtra(TransferService.EXTRA_TEXT, text)
                putExtra(TransferService.EXTRA_PROGRESS, progress)
            }
            ContextCompat.startForegroundService(this, intent)
            true
        } catch (_: Throwable) {
            false
        }
    }

    private fun dispatch(
        result: MethodChannel.Result,
        executor: java.util.concurrent.Executor,
        errorCode: String,
        block: () -> String,
    ) {
        executor.execute {
            try {
                val response = block()
                runOnUiThread { result.success(response) }
            } catch (t: Throwable) {
                runOnUiThread { result.error(errorCode, t.message ?: "Operation failed", null) }
            }
        }
    }

    /**
     * Copy picked files (SAF `content://` URIs or plain paths) into a private
     * outbox so the Rust engine — which reads real filesystem paths — can send
     * them. Streams in 64 KiB chunks; never loads a whole file into memory.
     *
     * Args   : JSON string array of `{ "uri": "...", "name": "photo.jpg" }`.
     * Result : JSON string `{ "files": [{"path","name","size"}...], "failed": [name...] }`.
     */
    private fun cacheFiles(payload: String): String {
        val items = JSONArray(payload)
        val outDir = File(applicationContext.cacheDir, "liora_outbox").apply { mkdirs() }
        val resolver = applicationContext.contentResolver
        val files = JSONArray()
        val failed = JSONArray()
        for (i in 0 until items.length()) {
            val item = items.optJSONObject(i) ?: continue
            val uriStr = item.optString("uri", "").trim()
            val requested = item.optString("name", "").trim()
            if (uriStr.isEmpty()) {
                if (requested.isNotEmpty()) failed.put(requested)
                continue
            }
            val safeName = sanitizeFileName(requested).ifEmpty { "file_$i" }
            val target = uniqueFile(outDir, safeName)
            try {
                val input: InputStream = if (uriStr.startsWith("content://") || uriStr.startsWith("file://")) {
                    resolver.openInputStream(Uri.parse(uriStr))
                        ?: throw IllegalStateException("Cannot open $uriStr")
                } else {
                    FileInputStream(uriStr)
                }
                input.use { ins ->
                    FileOutputStream(target).use { outs -> copyStream(ins, outs) }
                }
                files.put(
                    JSONObject()
                        .put("path", target.absolutePath)
                        .put("name", target.name)
                        .put("size", target.length())
                )
            } catch (t: Throwable) {
                // Do not leave a truncated copy behind in the outbox.
                deleteRecursively(target)
                failed.put(requested.ifEmpty { uriStr })
            }
        }
        return JSONObject().put("files", files).put("failed", failed).toString()
    }

    /** Best-effort display name of a SAF directory tree. */
    private fun treeDisplayName(resolver: ContentResolver, treeUri: Uri): String {
        try {
            val docId = DocumentsContract.getTreeDocumentId(treeUri)
            val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
            resolver.query(
                docUri,
                arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
                null,
                null,
                null,
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val name = cursor.getString(0)
                    if (!name.isNullOrBlank()) return name
                }
            }
        } catch (_: Throwable) {
        }
        val last = treeUri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':')
        return if (last.isNullOrBlank()) "folder" else last
    }

    /**
     * Copies a SAF directory tree (from `FilePicker.pickDirectory()`) into the
     * app-private outbox, preserving the folder structure, and returns the
     * root directory path so the Rust engine can walk it like a local folder.
     *
     * Payload: `{"uri": "content://...", "name": "Optional folder name"}`.
     * Result: same JSON shape as `cacheFiles`, with the root directory entry
     * carrying `"dir": true` and the total size of its files.
     */
    private fun cacheDirectory(payload: String): String {
        val json = JSONObject(payload)
        val uriStr = json.optString("uri", "").trim()
        val requested = json.optString("name", "").trim()
        val files = JSONArray()
        val failed = JSONArray()
        if (uriStr.isEmpty()) {
            failed.put(requested.ifEmpty { "folder" })
            return JSONObject().put("files", files).put("failed", failed).toString()
        }
        val resolver = applicationContext.contentResolver
        val outRoot = File(applicationContext.cacheDir, "liora_outbox").apply { mkdirs() }
        var target: File? = null
        try {
            val treeUri = Uri.parse(uriStr)
            val rootName = sanitizeFileName(requested.ifEmpty { treeDisplayName(resolver, treeUri) })
                .ifEmpty { "folder" }
            val dir = uniqueDir(outRoot, rootName)
            if (!dir.mkdirs()) throw IllegalStateException("Cannot create $dir")
            target = dir
            val docId = DocumentsContract.getTreeDocumentId(treeUri)
            val stats = longArrayOf(0L, 0L) // entries, bytes
            copyTree(resolver, treeUri, docId, dir, 0, stats)
            files.put(
                JSONObject()
                    .put("path", dir.absolutePath)
                    .put("name", dir.name)
                    .put("size", stats[1])
                    .put("dir", true)
            )
        } catch (t: Throwable) {
            // Remove a partial folder copy so it cannot leak cache space.
            target?.let { deleteRecursively(it) }
            failed.put(requested.ifEmpty { uriStr })
        }
        return JSONObject().put("files", files).put("failed", failed).toString()
    }

    /**
     * Recursively copies the children of SAF document [parentId] into
     * [targetDir]. Skips individual unreadable files; caps depth/entry count so
     * a malformed provider cannot make the app spin forever.
     */
    private fun copyTree(
        resolver: ContentResolver,
        treeUri: Uri,
        parentId: String,
        targetDir: File,
        depth: Int,
        stats: LongArray,
    ) {
        if (depth > 32) throw IllegalStateException("Folder is nested too deeply")
        if (stats[0] > MAX_FOLDER_ENTRIES) throw IllegalStateException("Folder has too many items")
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        val children = ArrayList<Triple<String, String, String>>()
        resolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            while (cursor.moveToNext()) {
                val id = cursor.getString(0) ?: continue
                val name = cursor.getString(1) ?: "item"
                val mime = cursor.getString(2) ?: ""
                children.add(Triple(id, name, mime))
            }
        }
        for ((id, name, mime) in children) {
            stats[0]++
            if (stats[0] > MAX_FOLDER_ENTRIES) throw IllegalStateException("Folder has too many items")
            if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                val sub = uniqueDir(targetDir, sanitizeFileName(name).ifEmpty { "folder" })
                if (sub.mkdirs()) copyTree(resolver, treeUri, id, sub, depth + 1, stats)
                continue
            }
            val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id)
            val safeName = sanitizeFileName(name).ifEmpty { "file_${stats[0]}" }
            val out = uniqueFile(targetDir, safeName)
            try {
                val input = resolver.openInputStream(docUri) ?: continue
                input.use { ins ->
                    FileOutputStream(out).use { outs -> copyStream(ins, outs) }
                }
                stats[1] += out.length()
            } catch (_: Throwable) {
                // Skip a single unreadable file; remove any partial copy.
                deleteRecursively(out)
            }
        }
    }

    /**
     * Best-effort deletion of outbox copies the sender removed from the
     * selection. Only paths that resolve inside `cacheDir/liora_outbox` are
     * deleted; anything else is ignored (fail-closed).
     */
    private fun deleteCachedPaths(payload: String): String {
        try {
            val outbox = File(applicationContext.cacheDir, "liora_outbox").canonicalFile
            val prefix = outbox.path + File.separator
            val paths = JSONArray(payload)
            var deleted = 0
            for (i in 0 until paths.length()) {
                val raw = paths.optString(i, "").trim()
                if (raw.isEmpty()) continue
                try {
                    val target = File(raw).canonicalFile
                    if (!target.path.startsWith(prefix)) continue
                    deleteRecursively(target)
                    deleted++
                } catch (_: Throwable) {
                }
            }
            return JSONObject().put("deleted", deleted).toString()
        } catch (_: Throwable) {
            return JSONObject().put("deleted", 0).toString()
        }
    }

    /** First non-colliding directory in [dir] for [name] ("name", "name (1)", ...). */
    private fun uniqueDir(dir: File, name: String): File {
        val first = File(dir, name)
        if (!first.exists()) return first
        var index = 1
        while (true) {
            val candidate = File(dir, "$name ($index)")
            if (!candidate.exists()) return candidate
            index++
        }
    }

    /** First non-colliding file in [dir] for [name] ("name", "name (1)", ...). */
    private fun uniqueFile(dir: File, name: String): File {
        if (!File(dir, name).exists()) return File(dir, name)
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        var index = 1
        while (true) {
            val candidate = File(dir, "$stem ($index)$ext")
            if (!candidate.exists()) return candidate
            index++
        }
    }

    override fun onDestroy() {
        releaseMulticastLock()
        importExecutor.shutdown()
        cacheExecutor.shutdown()
        super.onDestroy()
    }

    private fun importFiles(payload: String): String {
        val items = JSONArray(payload)
        val failed = JSONArray()
        val saved = JSONArray()
        var imported = 0

        // Existing display names (lower-cased) per target relative directory.
        val namesByDir = HashMap<String, MutableSet<String>>()

        for (i in 0 until items.length()) {
            val item = items.optJSONObject(i) ?: continue
            val rawName = item.optString("name", "").trim()
            val finalPath = item.optString("final_path", "").trim()
            val fallbackName = if (finalPath.isNotEmpty()) File(finalPath).name else "file"
            val logName = rawName.ifEmpty { fallbackName }
            try {
                val source = File(finalPath)
                if (finalPath.isEmpty() || !source.isFile || !source.canRead()) {
                    failed.put(logName)
                    continue
                }
                val requestedName = sanitizeFileName(rawName.ifEmpty { fallbackName }).ifEmpty { "file" }

                val asShared = item.optBoolean("as_shared", false)
                val parentDirs = sanitizeParentDirs(item.optString("relative_path", ""))
                val subDir = buildString {
                    append("Liora/")
                    if (!asShared) {
                        val categoryDir =
                            sanitizeSegment(item.optString("category_dir", "")).ifEmpty { "Other" }
                        append(categoryDir)
                        if (parentDirs.isNotEmpty()) {
                            append("/")
                            append(parentDirs)
                        }
                    } else if (parentDirs.isNotEmpty()) {
                        // as_shared: keep the sender's folder structure verbatim
                        // under Download/Liora with no category folder. The
                        // relative path is already sanitized engine-side, and
                        // sanitizeParentDirs re-validates it here.
                        append(parentDirs)
                    }
                }
                val mime = item.optString("mime", "").ifBlank { "application/octet-stream" }

                val savedName = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    saveViaMediaStore(source, requestedName, subDir, mime, namesByDir)
                } else {
                    saveLegacy(source, requestedName, subDir, mime, namesByDir)
                }
                imported++
                saved.put(
                    JSONObject()
                        .put("name", savedName)
                        .put("location", "${Environment.DIRECTORY_DOWNLOADS}/$subDir/$savedName")
                )
                // Reclaim the staging copy: the file now lives in public
                // Downloads, so the app-private inbox copy is redundant. Without
                // this a large receive keeps two full copies on disk. Only paths
                // inside app-private storage are ever deleted (defensive guard).
                deleteStagingCopy(source)
            } catch (t: Throwable) {
                failed.put(logName)
            }
        }

        return JSONObject()
            .put("imported", imported)
            .put("failed", failed)
            .put("saved", saved)
            .toString()
    }

    /**
     * Delete a received file's app-private staging copy after it has been
     * successfully published to public Downloads, so a large receive does not
     * keep two full copies on disk. Defensive: only a path that resolves inside
     * this app's private data directory is removed, so a mis-routed `final_path`
     * can never delete user data. Best effort — a failure never fails the import.
     */
    private fun deleteStagingCopy(file: File) {
        try {
            val dataDir = applicationContext.filesDir.parentFile ?: return
            val dataPath = dataDir.canonicalPath
            val target = file.canonicalFile
            val targetPath = target.path
            if (targetPath == dataPath || targetPath.startsWith("$dataPath${File.separator}")) {
                target.delete()
            }
        } catch (_: Throwable) {
        }
    }

    @android.annotation.TargetApi(Build.VERSION_CODES.Q)
    private fun saveViaMediaStore(
        source: File,
        requestedName: String,
        subDir: String,
        mime: String,
        namesByDir: MutableMap<String, MutableSet<String>>,
    ): String {
        val resolver = applicationContext.contentResolver
        // MediaStore stores RELATIVE_PATH with a trailing slash.
        val relativePath = "${Environment.DIRECTORY_DOWNLOADS}/$subDir/"
        val existing = namesByDir.getOrPut(relativePath) {
            val names = HashSet<String>()
            try {
                resolver.query(
                    MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                    arrayOf(MediaStore.Downloads.DISPLAY_NAME),
                    "${MediaStore.Downloads.RELATIVE_PATH} = ?",
                    arrayOf(relativePath),
                    null,
                )?.use { cursor ->
                    val idx = cursor.getColumnIndex(MediaStore.Downloads.DISPLAY_NAME)
                    if (idx >= 0) {
                        while (cursor.moveToNext()) {
                            cursor.getString(idx)?.let { names.add(it.lowercase()) }
                        }
                    }
                }
            } catch (_: Throwable) {
                // Querying existing names is best-effort; local dedupe still applies.
            }
            names
        }

        val displayName = uniqueName(requestedName, existing)
        existing.add(displayName.lowercase())

        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, displayName)
            put(MediaStore.Downloads.MIME_TYPE, mime)
            put(MediaStore.Downloads.RELATIVE_PATH, relativePath)
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI
        val uri: Uri = resolver.insert(collection, values)
            ?: throw IllegalStateException("MediaStore insert returned null")
        try {
            val output = resolver.openOutputStream(uri)
                ?: throw IllegalStateException("Cannot open MediaStore output stream")
            output.use { out ->
                FileInputStream(source).use { input -> copyStream(input, out) }
            }
            val done = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
            resolver.update(uri, done, null, null)
            return displayName
        } catch (t: Throwable) {
            existing.remove(displayName.lowercase())
            try {
                resolver.delete(uri, null, null)
            } catch (_: Throwable) {
            }
            throw t
        }
    }

    @Suppress("DEPRECATION")
    private fun saveLegacy(
        source: File,
        requestedName: String,
        subDir: String,
        mime: String,
        namesByDir: MutableMap<String, MutableSet<String>>,
    ): String {
        if (checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED) {
            throw SecurityException("Storage permission not granted")
        }
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val dir = File(downloads, subDir)
        if (!dir.exists() && !dir.mkdirs()) {
            throw IllegalStateException("Cannot create ${dir.absolutePath}")
        }
        val existing = namesByDir.getOrPut(dir.absolutePath) {
            dir.listFiles()?.mapTo(HashSet()) { it.name.lowercase() } ?: HashSet()
        }
        val displayName = uniqueName(requestedName, existing)
        existing.add(displayName.lowercase())
        val target = File(dir, displayName)
        try {
            FileOutputStream(target).use { out ->
                FileInputStream(source).use { input -> copyStream(input, out) }
            }
        } catch (t: Throwable) {
            existing.remove(displayName.lowercase())
            try {
                target.delete()
            } catch (_: Throwable) {
            }
            throw t
        }
        try {
            MediaScannerConnection.scanFile(
                applicationContext,
                arrayOf(target.absolutePath),
                arrayOf(mime),
                null,
            )
        } catch (_: Throwable) {
        }
        return displayName
    }

    private fun copyStream(input: InputStream, output: OutputStream) {
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val read = input.read(buffer)
            if (read <= 0) break
            output.write(buffer, 0, read)
        }
        output.flush()
    }

    private fun uniqueName(requestedName: String, existingLower: Set<String>): String {
        if (requestedName.lowercase() !in existingLower) return requestedName
        val dot = requestedName.lastIndexOf('.')
        val stem = if (dot > 0) requestedName.substring(0, dot) else requestedName
        val ext = if (dot > 0) requestedName.substring(dot) else ""
        var index = 1
        while (true) {
            val candidate = "$stem ($index)$ext"
            if (candidate.lowercase() !in existingLower) return candidate
            index++
        }
    }

    /** Keeps the user-visible name (including Unicode) but removes path separators and control characters. */
    private fun sanitizeFileName(name: String): String {
        val cleaned = name
            .replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_")
            .trim()
            .trimEnd('.')
            .take(180)
            .trim()
        return if (cleaned == "." || cleaned == "..") "" else cleaned
    }

    private fun sanitizeSegment(segment: String): String {
        val cleaned = sanitizeFileName(segment).trimStart('.')
        return if (cleaned.length > 64) cleaned.take(64).trim() else cleaned
    }

    /** Parent directories of `relativePath` (everything except the file name), each sanitized. */
    private fun sanitizeParentDirs(relativePath: String): String {
        val parts = relativePath.split('/', '\\')
        if (parts.size <= 1) return ""
        val dirs = parts.dropLast(1)
            .map { sanitizeSegment(it) }
            .filter { it.isNotEmpty() && it != "." && it != ".." }
            .take(12)
        return dirs.joinToString("/")
    }

    companion object {
        private const val MEDIA_CHANNEL = "app.liora/media"
        private const val PLATFORM_CHANNEL = "app.liora/platform"
        private const val MAX_FOLDER_ENTRIES = 50_000L

        /** Activity-result code for the multi-folder SAF picker. */
        private const val REQ_PICK_MULTI_DIR = 4108
        private val outboxSwept = AtomicBoolean(false)

        /** Intent extra carrying a shortcut / tile deep-link action. */
        const val EXTRA_LIORA_ACTION = "liora_action"

        /** Deep-link actions the Flutter side understands; others are ignored. */
        val KNOWN_LIORA_ACTIONS = setOf("send", "receive", "radar", "trusted")

        /** Pending deep-link action, consumed once by Flutter then cleared. */
        @JvmStatic
        var pendingLaunchAction: String? = null
    }
}
