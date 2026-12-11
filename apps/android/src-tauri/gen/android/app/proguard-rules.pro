# Rust and JNI look up the plugin class and methods by name. Tauri uses reflection
# for annotated command methods and Jackson uses the request type field names.
-keep class com.localmind.android.EnginePlugin { *; }
-keep class com.localmind.android.GenerationArgs { *; }
-keep class com.localmind.android.ShareArgs { *; }
-keep class com.localmind.android.PackArgs { *; }
-keep class com.localmind.android.PdfArgs { *; }
