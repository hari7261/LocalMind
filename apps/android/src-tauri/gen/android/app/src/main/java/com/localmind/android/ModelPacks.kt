package com.localmind.android

import android.app.Activity
import android.app.ActivityManager
import android.os.Build
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.URL
import java.security.MessageDigest
import javax.net.ssl.HttpsURLConnection

internal class ModelPacks(private val activity: Activity) {
    private val root = File(activity.noBackupFilesDir, "model-packs").apply { mkdirs() }
    private val prefs = activity.getSharedPreferences("model-packs", Activity.MODE_PRIVATE)
    private val packs by lazy {
        val data = activity.assets.open("models/catalog.json").bufferedReader().use { it.readText() }
        val list = JSONObject(data).getJSONArray("packs")
        (0 until list.length()).map { list.getJSONObject(it) }.associateBy { it.getString("id") }
    }

    fun activeId(): String = prefs.getString("active", "") ?: ""
    fun selected(): File? = packs[activeId()]?.let { file(it).takeIf(File::isFile) }
    fun select(id: String) {
        check(prefs.edit().putString("active", id).commit()) { "Unable to save model selection" }
    }

    private fun file(pack: JSONObject) = File(root, pack.getString("sha256") + ".gguf")

    private fun requirement(pack: JSONObject): String {
        // SmolLM2 uses the supported ChatML text format. Additional families require
        // independent template, runtime and device qualification.
        if (pack.getString("id") != "smollm2-360m-instruct") return "Awaiting engine qualification"
        if (Build.SUPPORTED_64_BIT_ABIS.isEmpty()) return "Requires a 64-bit device"
        val bytes = pack.getLong("bytes")
        val info = ActivityManager.MemoryInfo()
        activity.getSystemService(ActivityManager::class.java).getMemoryInfo(info)
        if (info.lowMemory || info.availMem - info.threshold < bytes + (384L shl 20)) return "Insufficient available memory"
        val remaining = bytes - File(root, pack.getString("sha256") + ".partial").length().coerceAtMost(bytes)
        if (!file(pack).isFile && root.usableSpace < remaining + (64L shl 20)) return "Insufficient free storage"
        return ""
    }

    fun inventory() = JSONArray().apply {
        for ((id, pack) in packs) put(JSONObject().apply {
            put("id", id)
            put("name", pack.getString("name"))
            put("bytes", pack.getLong("bytes"))
            put("license", pack.getString("license"))
            put("reason", requirement(pack))
            put("installed", file(pack).isFile)
            put("active", activeId() == id)
        })
    }

    fun install(id: String): File {
        val pack = packs[id] ?: error("Unknown model")
        val reason = requirement(pack)
        check(reason.isEmpty()) { reason }
        val target = file(pack)
        if (target.isFile) return target
        val size = pack.getLong("bytes")
        val partial = File(root, pack.getString("sha256") + ".partial")
        if (partial.length() > size) check(partial.delete())
        if (partial.length() < size) {
            val start = partial.length()
            val connection = URL(pack.getString("url")).openConnection() as HttpsURLConnection
            try {
                connection.connectTimeout = 20_000
                connection.readTimeout = 40_000
                if (start > 0) connection.setRequestProperty("Range", "bytes=$start-")
                val code = connection.responseCode
                check(code == 200 || code == 206) { "Model download failed (HTTP $code)" }
                val append = code == 206
                if (append) check(connection.getHeaderField("Content-Range")?.startsWith("bytes $start-") == true)
                connection.inputStream.use { input ->
                    FileOutputStream(partial, append).use { out ->
                        var written = if (append) start else 0L
                        val buffer = ByteArray(128 * 1024)
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            written += count
                            check(written <= size) { "Invalid model download" }
                            out.write(buffer, 0, count)
                        }
                        out.fd.sync()
                    }
                }
            } finally {
                connection.disconnect()
            }
        }
        check(partial.length() == size) { "Download interrupted. Retry to resume." }
        val digest = MessageDigest.getInstance("SHA-256")
        partial.inputStream().buffered().use { stream ->
            val buf = ByteArray(128 * 1024)
            while (true) {
                val count = stream.read(buf)
                if (count < 0) break
                digest.update(buf, 0, count)
            }
        }
        if (digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) } != pack.getString("sha256")) {
            partial.delete()
            error("Model checksum mismatch")
        }
        check(partial.renameTo(target)) { "Unable to install model" }
        return target
    }

    fun remove(id: String) {
        val pack = packs[id] ?: error("Unknown model")
        if (id == activeId()) select("")
        for (entry in listOf(file(pack), File(root, pack.getString("sha256") + ".partial"))) {
            check(!entry.exists() || entry.delete()) { "Unable to remove model" }
        }
    }
}
