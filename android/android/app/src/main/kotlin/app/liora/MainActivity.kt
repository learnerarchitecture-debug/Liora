package app.liora

import android.Manifest
import android.content.ClipData
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.provider.Settings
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
import java.util.concurrent.Executors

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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        acquireMulticastLock()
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
                    else -> result.notImplemented()
                }
            }
    }

    /** Installed package version, used by the on-demand GitHub update check. */
    private fun getVersionInfo(): Map<String, Any> {
        return try {
            val info = packageManager.getPackageInfo(packageName, 0)
            val versionName = info.versionName ?: "0.1.0"
            val versionCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
            mapOf("versionName" to versionName, "versionCode" to versionCode.toInt())
        } catch (_: Throwable) {
            mapOf("versionName" to "0.1.0", "versionCode" to 1)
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
            try {
                val safeName = sanitizeFileName(requested).ifEmpty { "file_$i" }
                val target = uniqueFile(outDir, safeName)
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
                failed.put(requested.ifEmpty { uriStr })
            }
        }
        return JSONObject().put("files", files).put("failed", failed).toString()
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

                val categoryDir = sanitizeSegment(item.optString("category_dir", "")).ifEmpty { "Other" }
                val parentDirs = sanitizeParentDirs(item.optString("relative_path", ""))
                val subDir = buildString {
                    append("Liora/")
                    append(categoryDir)
                    if (parentDirs.isNotEmpty()) {
                        append("/")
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
    }
}
