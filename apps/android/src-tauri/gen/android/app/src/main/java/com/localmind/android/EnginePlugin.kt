package com.localmind.android

import android.app.Activity
import android.content.Intent
import android.provider.OpenableColumns
import android.util.Base64
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.zip.GZIPInputStream
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

@InvokeArg
class GenerationArgs {
    lateinit var prompt: String
    var threads: Int = 0
    var limit: Int = 0
}

@InvokeArg
class ShareArgs {
    lateinit var text: String
}

@TauriPlugin
class EnginePlugin(private val activity: Activity) : Plugin(activity) {
    private val executor = Executors.newSingleThreadExecutor()
    private val documentIo = Executors.newSingleThreadExecutor()
    private val pickingDocument = AtomicBoolean(false)
    private val busy = AtomicBoolean(false)
    private val cancelled = AtomicBoolean(false)
    private val output = ByteArrayOutputStream()
    @Volatile private var stage = "idle"

    private external fun runModel(path: String, prompt: ByteArray, threads: Int, limit: Int): Int

    private external fun setNativeCancelled(value: Boolean)

    // Called by llama.cpp on the executor thread.
    fun publish(piece: ByteArray) {
        synchronized(output) {
            output.write(piece)
        }
    }

    private fun text(): String = synchronized(output) {
        output.toByteArray().toString(Charsets.UTF_8)
    }

    @Command
    fun generate(invoke: Invoke) {
        val args = invoke.parseArgs(GenerationArgs::class.java)
        if (!busy.compareAndSet(false, true)) {
            invoke.reject("The local model is already running")
            return
        }
        cancelled.set(false)
        setNativeCancelled(false)
        synchronized(output) { output.reset() }
        stage = "preparing"
        executor.execute {
            val result = JSObject()
            var error: String? = null
            try {
                val model = prepareModel()
                if (model == null || cancelled.get()) {
                    result.put("stopped", true)
                    result.put("hit_limit", false)
                } else {
                    stage = "generating"
                    val end = runModel(
                        model.absolutePath, args.prompt.toByteArray(Charsets.UTF_8),
                        args.threads, args.limit
                    )
                    result.put("stopped", end == 1)
                    result.put("hit_limit", end == 2)
                }
                result.put("text", text())
            } catch (e: Exception) {
                error = e.message ?: "Local inference failed"
            } catch (e: LinkageError) {
                error = e.message ?: "Native inference library unavailable"
            } finally {
                stage = "idle"
                busy.set(false)
            }
            if (error == null) invoke.resolve(result) else invoke.reject(error)
        }
    }

    @Command
    fun progress(invoke: Invoke) {
        invoke.resolve(JSObject().apply {
            put("stage", stage)
            put("text", if (stage == "idle") "" else text())
        })
    }

    @Command
    fun stop(invoke: Invoke) {
        cancelled.set(true)
        setNativeCancelled(true)
        invoke.resolve(JSObject())
    }

    @Command
    fun pickDocument(invoke: Invoke) {
        if (!pickingDocument.compareAndSet(false, true)) {
            invoke.reject("A document picker is already open")
            return
        }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            putExtra(Intent.EXTRA_LOCAL_ONLY, true)
            type = "*/*"
        }
        activity.runOnUiThread {
            try {
                startActivityForResult(invoke, intent, "onPickedDocument")
            } catch (e: Exception) {
                pickingDocument.set(false)
                invoke.reject(e.message ?: "Unable to open the document picker")
            }
        }
    }

    @ActivityCallback
    fun onPickedDocument(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) {
            pickingDocument.set(false)
            invoke.resolve(JSObject().apply { put("cancelled", true) })
            return
        }
        documentIo.execute {
            try {
                check(uri.scheme == "content") { "Unsupported document source" }
                val resolver = activity.contentResolver
                val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
                    ?: error("Unable to read the selected file name")
                val bytes = ByteArrayOutputStream()
                resolver.openInputStream(uri)?.use { stream ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val count = stream.read(buffer)
                        if (count < 0) break
                        check(bytes.size() + count <= 5_000_000) { "Documents must be 5 MB or smaller" }
                        bytes.write(buffer, 0, count)
                    }
                } ?: error("Unable to open the selected document")
                invoke.resolve(JSObject().apply {
                    put("name", name)
                    put("data", Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP))
                })
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Unable to import the selected document")
            } finally {
                pickingDocument.set(false)
            }
        }
    }

    @Command
    fun share(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        activity.runOnUiThread {
            try {
                val intent = Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, args.text)
                }
                activity.startActivity(Intent.createChooser(intent, "Share conversation"))
                invoke.resolve(JSObject())
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Unable to open Android sharing")
            }
        }
    }

    private fun prepareModel(): File? {
        val dir = File(activity.noBackupFilesDir, "models")
        if (!dir.isDirectory && !dir.mkdirs()) error("Unable to create model directory")
        // This cache is reproducible from the signed APK, including after an upgrade.
        File(dir, "Qwen3-0.6B-Q4_K_M.gguf").delete()
        File(dir, "Qwen3-0.6B-Q4_K_M.gguf.partial").delete()
        val target = File(dir, MODEL)
        if (target.length() == MODEL_BYTES) return target

        val staging = File(dir, "$MODEL.partial")
        staging.delete()
        if (dir.usableSpace < MODEL_BYTES + 32 * 1024 * 1024) {
            error("About 357 MB of free storage is needed to prepare the model")
        }
        val digest = MessageDigest.getInstance("SHA-256")
        try {
            GZIPInputStream(activity.assets.open("models/$MODEL.ggz"), 64 * 1024).use { source ->
                FileOutputStream(staging).use { targetStream ->
                    val buffer = ByteArray(256 * 1024)
                    while (!cancelled.get()) {
                        val count = source.read(buffer)
                        if (count < 0) break
                        digest.update(buffer, 0, count)
                        targetStream.write(buffer, 0, count)
                    }
                    targetStream.fd.sync()
                }
            }
            if (cancelled.get()) return null
            val hash = digest.digest().joinToString("") { "%02x".format(it.toInt() and 0xff) }
            check(staging.length() == MODEL_BYTES && hash == MODEL_SHA256) {
                "Bundled model integrity check failed"
            }
            check(staging.renameTo(target)) { "Unable to install the bundled model" }
            return target
        } finally {
            staging.delete()
        }
    }

    companion object {
        private const val MODEL = "Qwen3-0.6B-Q3_K_S.gguf"
        private const val MODEL_BYTES = 323075776L
        private const val MODEL_SHA256 = "1d61e10a443e3e335a979eecde30bab6c2489a1e876632e22e0695178d368b67"
        init {
            System.loadLibrary("localmind_engine")
        }
    }
}
