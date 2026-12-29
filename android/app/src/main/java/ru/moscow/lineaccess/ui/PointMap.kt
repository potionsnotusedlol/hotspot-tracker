package ru.moscow.lineaccess.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import java.util.Locale
import ru.moscow.lineaccess.R
import ru.moscow.lineaccess.api.model.AccessPointStatus
import ru.moscow.lineaccess.api.model.GeoPoint
import ru.moscow.lineaccess.data.MapTile
import ru.moscow.lineaccess.data.POINT_MAP_ZOOM
import ru.moscow.lineaccess.data.pointMapTile

@Composable
internal fun PointMap(location: GeoPoint, status: AccessPointStatus, loadMap: suspend (MapTile) -> Bitmap?) {
    val tile = remember(location) { pointMapTile(location.lat, location.lon) }
    val preview by produceState<MapPreview>(MapPreview.Loading, tile) {
        value = MapPreview.Loading
        val bitmap = tile?.let { loadMap(it) }
        value = bitmap?.let { MapPreview.Ready(it) } ?: MapPreview.Unavailable
    }
    val uriHandler = LocalUriHandler.current
    val colors = MaterialTheme.colorScheme
    val markerColor = when (status) {
        AccessPointStatus.ACTIVE -> Color(0xFFD32F2F)
        AccessPointStatus.UNKNOWN -> Color(0xFF1565C0)
        AccessPointStatus.INACTIVE -> Color.White
    }
    val coordinates = String.format(Locale.ROOT, "%.5f, %.5f", location.lat, location.lon)

    when (val image = preview) {
        MapPreview.Loading -> SectionLoading(R.string.point_map_loading)
        MapPreview.Unavailable -> Text(stringResource(R.string.point_map_unavailable),
            style = MaterialTheme.typography.bodyMedium)
        is MapPreview.Ready -> if (tile != null) {
            Box(
                Modifier.widthIn(max = 320.dp).fillMaxWidth().aspectRatio(1f)
                    .clip(RoundedCornerShape(12.dp)).background(colors.surfaceVariant)
            ) {
                Image(
                    bitmap = remember(image.bitmap) { image.bitmap.asImageBitmap() },
                    contentDescription = stringResource(R.string.point_map_description, coordinates),
                    modifier = Modifier.matchParentSize(),
                    contentScale = ContentScale.FillBounds
                )
                Canvas(Modifier.matchParentSize()) {
                    val marker = Offset(tile.markerX * size.width, tile.markerY * size.height)
                    drawCircle(Color(0xFF263238), 9.dp.toPx(), marker)
                    drawCircle(markerColor, 6.dp.toPx(), marker)
                }
            }
            TextButton(
                onClick = { uriHandler.openUri("https://www.openstreetmap.org/copyright") },
                modifier = Modifier.heightIn(min = 48.dp)
            ) {
                Text(stringResource(R.string.point_map_attribution), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
    Text(coordinates, style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
    if (location.lat.isFinite() && location.lon.isFinite() &&
        location.lat in -90.0..90.0 && location.lon in -180.0..180.0) {
        OutlinedButton(
            onClick = {
                uriHandler.openUri(
                    "https://www.openstreetmap.org/?mlat=${location.lat}&mlon=${location.lon}" +
                        "#map=$POINT_MAP_ZOOM/${location.lat}/${location.lon}"
                )
            },
            modifier = Modifier.heightIn(min = 48.dp)
        ) { Text(stringResource(R.string.point_open_map)) }
    }
}

private sealed interface MapPreview {
    data object Loading : MapPreview
    data object Unavailable : MapPreview
    data class Ready(val bitmap: Bitmap) : MapPreview
}
