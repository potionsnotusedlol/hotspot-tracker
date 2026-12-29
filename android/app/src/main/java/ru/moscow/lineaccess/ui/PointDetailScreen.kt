package ru.moscow.lineaccess.ui

import android.graphics.Bitmap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import ru.moscow.lineaccess.R
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.api.model.AccessPointStatus
import ru.moscow.lineaccess.api.model.LoadLevel
import ru.moscow.lineaccess.api.model.TransportType
import ru.moscow.lineaccess.data.CatalogError
import ru.moscow.lineaccess.data.DetailResult
import ru.moscow.lineaccess.data.MapTile
import ru.moscow.lineaccess.api.model.NearestStop

@Composable
internal fun PointDetailScreen(
    state: PointDetailState,
    onBack: () -> Unit,
    onRetry: () -> Unit,
    loadMap: suspend (MapTile) -> Bitmap?
) {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    Box(
        Modifier.fillMaxSize().background(colors.background).safeDrawingPadding(),
        contentAlignment = Alignment.TopCenter
    ) {
        Column(
            Modifier.widthIn(max = 680.dp).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            TextButton(onClick = onBack, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(R.string.point_back))
            }
            when (val point = state.point) {
                null -> {
                    Text(stringResource(R.string.point_title), Modifier.semantics { heading() },
                        style = type.headlineLarge, color = colors.onBackground)
                    SectionLoading(R.string.point_loading)
                }
                is DetailResult.Error -> Text(
                    stringResource(errorMessage(point.failure.reason)),
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite }, color = colors.onBackground
                )
                is DetailResult.Data -> {
                    Text(point.value.name, Modifier.semantics { heading() },
                        style = type.headlineLarge, color = colors.onBackground)
                    PointFacts(point.value)
                    PointPanel(R.string.point_location) {
                        PointMap(point.value.location, point.value.status, loadMap)
                    }
                    PointPanel(R.string.point_stops) { Stops(state.stops) }
                    PointPanel(R.string.point_hourly) {
                        Text(stringResource(R.string.point_estimate_note), style = type.bodyMedium,
                            color = colors.onSurfaceVariant)
                        when (val load = state.load) {
                            null -> SectionLoading(R.string.point_profile_loading)
                            is DetailResult.Error -> SectionError(load)
                            is DetailResult.Data -> {
                                HourlyProfile(R.string.point_weekday, load.value.weekday)
                                HorizontalDivider()
                                HourlyProfile(R.string.point_weekend, load.value.weekend)
                            }
                        }
                    }
                }
            }
            if (state.canRetry) {
                Button(onClick = onRetry, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.retry))
                }
            }
        }
    }
}

@Composable
private fun PointPanel(title: Int, content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(20.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        color = MaterialTheme.colorScheme.surface
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(title), Modifier.semantics { heading() },
                style = MaterialTheme.typography.titleLarge)
            content()
        }
    }
}

@Composable
private fun PointFacts(point: AccessPoint) = PointPanel(R.string.point_facts) {
    Fact(R.string.point_address, point.address)
    Fact(R.string.point_adm_area, point.admArea?.shortName ?: stringResource(R.string.point_area_unknown))
    Fact(R.string.point_district, point.district?.name ?: stringResource(R.string.point_area_unknown))
    val status = when (point.status) {
        AccessPointStatus.ACTIVE -> R.string.point_active
        AccessPointStatus.INACTIVE -> R.string.point_inactive
        AccessPointStatus.UNKNOWN -> R.string.point_unknown
    }
    Fact(R.string.point_status, stringResource(status))
    point.nearestStop?.let {
        val types = it.types.map { type -> stringResource(transportLabel(type)) }.joinToString()
        Fact(R.string.point_transport, types)
        Fact(R.string.point_stop_distance, stringResource(R.string.point_meters, it.distanceM))
    }
    point.peakLoad?.let {
        val estimate = stringResource(R.string.point_people, formatEstimate(it))
        val level = when (point.loadLevel) {
            LoadLevel.LOW -> R.string.point_load_low
            LoadLevel.MEDIUM -> R.string.point_load_medium
            LoadLevel.HIGH -> R.string.point_load_high
            null -> null
        }
        Fact(R.string.point_load, if (level != null) "$estimate · ${stringResource(level)}" else estimate)
    }
}

@Composable
private fun Fact(label: Int, value: String) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(stringResource(label), style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun Stops(result: DetailResult<List<NearestStop>>?) {
    when (result) {
        null -> SectionLoading(R.string.point_stops_loading)
        is DetailResult.Error -> SectionError(result)
        is DetailResult.Data -> {
            if (result.value.isEmpty()) Text(stringResource(R.string.point_stops_empty))
            val groups = result.value.flatMap { stop -> stop.types.map { type -> type to stop } }
                .groupBy({ it.first }, { it.second })
            groups.forEach { (type, stops) ->
                Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    Text(stringResource(transportLabel(type)), style = MaterialTheme.typography.titleMedium)
                    stops.sortedBy { it.distanceM }.forEach { stop ->
                        Text(stringResource(R.string.point_stop_item, stop.name, stop.distanceM),
                            style = MaterialTheme.typography.bodyMedium)
                    }
                }
            }
        }
    }
}

private fun transportLabel(type: TransportType): Int = when (type) {
    TransportType.BUS -> R.string.point_bus
    TransportType.TRAM -> R.string.point_tram
    TransportType.ELECTRIC_BUS -> R.string.point_electric_bus
    TransportType.MCC -> R.string.point_mcc
    TransportType.MCD -> R.string.point_mcd
    TransportType.METRO -> R.string.point_metro
}

@Composable
internal fun SectionLoading(label: Int) {
    Column(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LinearProgressIndicator(Modifier.fillMaxWidth())
        Text(stringResource(label), style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
internal fun SectionError(result: DetailResult.Error) {
    val message = when (result.failure.reason) {
        CatalogError.NOT_FOUND -> R.string.point_section_missing
        CatalogError.SIGN_IN_REQUIRED -> R.string.point_section_sign_in
        else -> errorMessage(result.failure.reason)
    }
    Text(stringResource(message), style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant)
}
