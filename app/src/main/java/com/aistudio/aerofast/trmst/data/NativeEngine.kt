package com.aistudio.aerofast.trmst.data

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * The calculation engine is the Rust library libaerofast_engine.so (engine-rs/). Every engine function the app
 * calls is sent here by name with its arguments as JSON, and the answer comes back as JSON in the same shape as
 * the Kotlin types. A failure inside the engine comes back as [EngineException], never as a crash.
 */
class EngineException(message: String) : RuntimeException(message)

object NativeEngine {
    init {
        try {
            System.loadLibrary("aerofast_engine")
        } catch (e: UnsatisfiedLinkError) {
            // A JVM test sandbox (Robolectric) can load this class in a second class loader, and Java lets each
            // native library file be loaded by one class loader only: load a private copy instead. On a phone the
            // app has a single class loader and this never runs.
            if (e.message?.contains("another class", ignoreCase = true) != true) throw e
            val name = System.mapLibraryName("aerofast_engine")
            val original = System.getProperty("java.library.path").orEmpty().split(java.io.File.pathSeparator)
                .map { java.io.File(it, name) }.firstOrNull { it.exists() } ?: throw e
            val copy = java.io.File.createTempFile("aerofast_engine", name).apply { deleteOnExit() }
            original.copyTo(copy, overwrite = true)
            System.load(copy.absolutePath)
        }
    }

    @JvmStatic
    external fun call(method: String, args: String): String

    val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = true
        allowSpecialFloatingPointValues = true
    }

    inline fun <reified T> a(value: T): JsonElement = json.encodeToJsonElement(value)

    inline fun <reified T> run(method: String, vararg args: JsonElement): T {
        val reply = json.parseToJsonElement(call(method, JsonArray(args.toList()).toString())).jsonObject
        reply["err"]?.let { throw EngineException(it.jsonPrimitive.content) }
        return json.decodeFromJsonElement(reply.getValue("ok"))
    }
}
