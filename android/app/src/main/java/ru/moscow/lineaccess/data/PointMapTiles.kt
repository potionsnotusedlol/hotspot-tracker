package ru.moscow.lineaccess.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.math.PI
import kotlin.math.asinh
import kotlin.math.floor
import kotlin.math.tan
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Cache
import okhttp3.OkHttpClient
import okhttp3.Request

internal data class MapTile(val x: Int, val y: Int, val markerX: Float, val markerY: Float)

internal const val POINT_MAP_ZOOM = 16

internal fun pointMapTile(latitude: Double, longitude: Double): MapTile? {
    if (!latitude.isFinite() || !longitude.isFinite() ||
        latitude !in -85.05112878..85.05112878 || longitude !in -180.0..180.0) return null
    val count = 1 shl POINT_MAP_ZOOM
    val limit = count.toDouble() - 0.000001
    val x = ((longitude + 180) / 360 * count).coerceIn(0.0, limit)
    val y = ((1 - asinh(tan(latitude * PI / 180)) / PI) / 2 * count).coerceIn(0.0, limit)
    val column = floor(x).toInt()
    val row = floor(y).toInt()
    return MapTile(column, row, (x - column).toFloat(), (y - row).toFloat())
}

@Singleton
class PointMapTiles @Inject constructor(@ApplicationContext context: Context) {
    private val http = OkHttpClient.Builder()
        .cache(Cache(File(context.cacheDir, "osm-map-tiles"), 16L * 1024 * 1024))
        .callTimeout(8, TimeUnit.SECONDS)
        .build()

    internal suspend fun load(tile: MapTile): Bitmap? = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url("https://tile.openstreetmap.org/$POINT_MAP_ZOOM/${tile.x}/${tile.y}.png")
            .header("User-Agent", "LineAccess-Android/0.1 (+https://github.com/potionsnotusedlol/hotspot-tracker)")
            .build()
        try {
            http.newCall(request).execute().use { response ->
                if (response.isSuccessful) response.body?.byteStream()?.let(BitmapFactory::decodeStream)
                else null
            }
        } catch (_: IOException) {
            null
        }
    }
}
