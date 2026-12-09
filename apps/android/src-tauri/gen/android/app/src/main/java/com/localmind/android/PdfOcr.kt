package com.localmind.android

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import app.tauri.annotation.InvokeArg
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import org.json.JSONArray
import java.io.File
import kotlin.math.roundToInt

@InvokeArg
class PdfArgs {
    lateinit var staged: String
    var readable: IntArray = intArrayOf()
}

internal fun readMissingPages(cache: File, args: PdfArgs): JSONArray {
    require(Regex("localmind-import-[a-zA-Z0-9-]+\\.part").matches(args.staged))
    val readable = args.readable.toHashSet()
    val pages = JSONArray()
    val source = File(cache, args.staged)
    var characters = 0
    ParcelFileDescriptor.open(source, ParcelFileDescriptor.MODE_READ_ONLY).use { descriptor ->
        PdfRenderer(descriptor).use { renderer ->
            require(renderer.pageCount <= 2000) { "PDF exceeds 2,000 pages" }
            TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS).use { recognizer ->
                for (i in 0 until renderer.pageCount) {
                    if (i in readable) {
                        pages.put("")
                        continue
                    }
                    val text = renderer.openPage(i).use { page ->
                        val scale = 1600.0 / maxOf(page.width, page.height, 1)
                        val bitmap = Bitmap.createBitmap(maxOf(1,(page.width * scale).roundToInt()),
                            maxOf(1,(page.height * scale).roundToInt()), Bitmap.Config.ARGB_8888)
                        try {
                            bitmap.eraseColor(Color.WHITE)
                            page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                            Tasks.await(recognizer.process(InputImage.fromBitmap(bitmap, 0))).text
                        } finally { bitmap.recycle() }
                    }
                    characters += text.length
                    require(characters <= 500_000) { "Recognized text exceeds the import limit" }
                    pages.put(text)
                }
            }
        }
    }
    return pages
}
